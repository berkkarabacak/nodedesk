#!/usr/bin/env bash
# Uses the debug app on a simulated phone the way a person would, with the pretended PC of README.md. After every
# step it looks at the pages and at what the PC would get. It fails if something is missing or if the app is gone.
#
#   ./gradlew assembleDebug
#   bash try.sh [folder]
#
# The folder gets the last page, a picture of it and the log of the phone. ANDROID_SERIAL chooses one of several
# phones. APK names another file than the one that Gradle has just built.
set -euo pipefail
cd "$(dirname "$0")"
export MSYS_NO_PATHCONV=1 # On Windows, Git's shell would change the paths of the phone.

app=dev.nodedesk.app
keyboard=$app/.PretendKeyboard
apk=${APK:-app/build/outputs/apk/debug/app-debug.apk}
seen=${1:-app/build/reports/phone}
file=nodedesk-try.txt # goes to the pretended PC
mkdir -p "$seen"

fail() {
  echo "FAILED: $*"
  exit 1
}

# What happens next. The phone's log gets it too, so that what the PC would get can be told apart.
steps=0
step() {
  steps=$((steps + 1))
  echo "$steps. $*"
  adb shell log -t Step "$steps"
}

keep() {
  look || true
  adb exec-out screencap -p > "$seen/screen.png" || true
  adb logcat -d > "$seen/log.txt" || true
  adb shell settings put system accelerometer_rotation 1 || true
  adb shell ime disable $keyboard > /dev/null || true
  adb shell rm -f "/sdcard/Download/$file" || true
}

# The names of the pages and the buttons, as a screen reader gets them.
look() { adb shell "uiautomator dump /sdcard/page.xml > /dev/null 2>&1 && cat /sdcard/page.xml" | tr '<' '\n' > "$seen/page.txt"; }

# The middle of what has this name.
place() {
  local at
  at=$(grep -m1 -F -e " text=\"$1\"" -e " content-desc=\"$1\"" "$seen/page.txt") || return 1
  sed -E 's/.* bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \2 \3 \4/' <<< "$at" | awk '{ print int(($1 + $3) / 2), int(($2 + $4) / 2) }'
}

# The app is the one that was started, and did not end or hang in between.
pid=
alive() {
  local bad
  bad=$(adb logcat -b crash,main,system -d | grep -E "Process: $app|>>> $app <<<|ANR in $app" || true)
  [ -z "$bad" ] || fail "the app crashed. FATAL EXCEPTION or signal 11 in log.txt says more: $bad"
  [ "$(adb shell pidof $app | tr -d '\r')" = "$pid" ] || fail "the app is gone"
}

# Waits until something with this name is on the page.
sees() {
  local end=$((SECONDS + 40))
  until look && place "$1" > /dev/null; do
    alive
    [ $SECONDS -lt $end ] || fail "\"$1\" is not on the page"
  done
}

# A screen reader does not find it. The other checks also get what is there but hidden from screen readers.
hidden() {
  local names
  names=$(adb shell "uiautomator dump --compressed /sdcard/page.xml > /dev/null 2>&1 && cat /sdcard/page.xml")
  [ -n "$names" ] || fail "nobody can say what a screen reader finds"
  ! grep -q -F -e " text=\"$1\"" -e " content-desc=\"$1\"" <<< "$names" || fail "a screen reader finds \"$1\" behind the card"
}

sees_not() {
  local end=$((SECONDS + 20))
  until look && ! place "$1" > /dev/null; do
    [ $SECONDS -lt $end ] || fail "\"$1\" is still on the page"
  done
}

# The PC hears the phone. The dot has this name for a screen reader, and nothing is written there.
dot='content-desc="Microphone on"'
words='text="Microphone on"'
sees_dot() {
  local end=$((SECONDS + 40))
  until look && grep -q -F "$dot" "$seen/page.txt"; do
    alive
    [ $SECONDS -lt $end ] || fail "the dot of the microphone is not on the page"
  done
}

# The first finger rests on $1 $2, the second one taps on $3 $4 meanwhile. The phone must stand upright.
two_fingers() {
  local wide high
  read -r wide high <<< "$(adb shell wm size | tr -d '\r' | sed -n 's/^Physical size: \([0-9]*\)x\([0-9]*\)$/\1 \2/p')"
  touch() { adb emu event send "EV_ABS:ABS_MT_SLOT:$1" "$2" "${@:3}" EV_SYN:0:0 > /dev/null; }
  at() { echo "EV_ABS:ABS_MT_POSITION_X:$(($1 * 32767 / wide)) EV_ABS:ABS_MT_POSITION_Y:$(($2 * 32767 / high)) EV_ABS:ABS_MT_PRESSURE:512"; }
  touch 0 EV_ABS:ABS_MT_TRACKING_ID:1 EV_KEY:BTN_TOUCH:1 $(at "$1" "$2")
  sleep 1
  # Down and up in one order. With two, a busy computer lets so much time pass that the tap becomes holding.
  touch 1 EV_ABS:ABS_MT_TRACKING_ID:2 $(at "$3" "$4") EV_SYN:0:0 EV_ABS:ABS_MT_SLOT:1 EV_ABS:ABS_MT_TRACKING_ID:-1
  sleep 1
  touch 0 EV_ABS:ABS_MT_TRACKING_ID:-1 EV_KEY:BTN_TOUCH:0
}

# A real mouse moves ten times, turns its wheel and leaves again.
mouse() {
  local n
  {
    echo '{"id":1,"command":"register","name":"Mouse","vid":6353,"pid":4661,"bus":"usb","configuration":[{"type":100,"data":[1,2]},{"type":101,"data":[272,273,274]},{"type":102,"data":[0,1,8]}]}'
    echo '{"id":1,"command":"delay","duration":5000}'
    for n in 1 2 3 4 5 6 7 8 9 10; do
      echo '{"id":1,"command":"inject","events":[2,0,2,2,1,2,0,0,0]}{"id":1,"command":"delay","duration":100}'
    done
    echo '{"id":1,"command":"inject","events":[2,8,1,0,0,0]}{"id":1,"command":"delay","duration":1000}'
  } | adb shell uinput - > /dev/null
}

tap() {
  sees "$1"
  adb shell input tap $(place "$1")
}

# How often the PC would have got this since the last step.
count() { adb logcat -d -v raw -s Step Pretend | tr -d '\r' | awk -v step=$steps '$0 == step { on = 1 } on' | grep -c -F -e "$1" || true; }

hears() {
  local end=$((SECONDS + 20))
  until [ "$(count "$1")" -gt 0 ]; do
    alive
    [ $SECONDS -lt $end ] || fail "the PC did not get $1"
  done
}

# The keys that the PC would have got since the last step, for example "+17 +67 -67 -17" for Ctrl and C.
pressed() {
  adb logcat -d -v raw -s Step Pretend | tr -d '\r' | awk -v step=$steps '$0 == step { on = 1 } on' |
    sed -n -E 's/.*"k":"key","vk":([0-9]+),"down":true.*/+\1/p; s/.*"k":"key","vk":([0-9]+),"down":false.*/-\1/p' | paste -s -d ' ' -
}

gets_keys() {
  local end=$((SECONDS + 20))
  until [ "$(pressed)" = "$1" ]; do
    alive
    [ $SECONDS -lt $end ] || fail "the PC got the keys \"$(pressed)\" and not \"$1\""
  done
}

# Pulls the page up until this is on it, and not at the very bottom, where Android's own bar is.
finds() {
  local wide high at
  read -r wide high <<< "$(adb shell wm size | tr -d '\r' | sed -n 's/^Physical size: \([0-9]*\)x\([0-9]*\)$/\1 \2/p')"
  for _ in 1 2 3 4 5 6 7 8; do
    look && at=$(place "$1") && [ "${at#* }" -lt $((high * 9 / 10)) ] && return
    adb shell input swipe 20 $((high * 7 / 10)) 20 $((high * 4 / 10)) 500
    sleep 1
  done
  fail "\"$1\" is not on the page"
}

settings() {
  # The menu closes by itself, and on a slow machine that can be before the tap.
  for _ in 1 2 3 4 5 6; do
    look
    if place "Fingers" > /dev/null; then return; fi
    if place "Settings" > /dev/null; then adb shell input tap $(place "Settings"); else tap "Open the toolbar"; fi
  done
  sees "Fingers"
}

# Android's own page for choosing files. It opens where somebody was last, so the file may be somewhere else.
chooses() {
  local end=$((SECONDS + 60))
  until look && place "$1" > /dev/null; do
    alive
    [ $SECONDS -lt $end ] || fail "Android does not show the file $1"
    if place "Show roots" > /dev/null; then
      adb shell input tap $(place "Show roots")
      sleep 2
      look && place "Downloads" > /dev/null && adb shell input tap $(place "Downloads")
    fi
    sleep 2
  done
  adb shell input tap $(place "$1")
}

start() {
  adb shell am start -W -n $app/.MainActivity > /dev/null
  sleep 1
  pid=$(adb shell pidof $app | tr -d '\r')
  [ -n "$pid" ] || { pid=none; alive; }
}

order() { adb shell "am broadcast -n $app/.Orders --es $1 '$2'" > /dev/null; }
# Some phones only listen to the order, others only to the setting.
turn() {
  local end=$((SECONDS + 20)) now
  adb shell "settings put system user_rotation $1; cmd window user-rotation lock $1" > /dev/null 2>&1 || true
  until
    now=$(adb shell dumpsys window displays | tr -d '\r' | sed -n 's/.* cur=\([0-9]*\)x\([0-9]*\) .*/\1 \2/p' | head -1)
    [ -n "$now" ] && [ "$([ "${now% *}" -gt "${now#* }" ] && echo 1 || echo 0)" = "$1" ]
  do
    [ $SECONDS -lt $end ] || fail "the phone did not turn"
    sleep 1
  done
  # A slow phone goes on for seconds. Until then Android covers the page with a picture of it and drops every touch.
  end=$((SECONDS + 40))
  while [[ "$(adb shell dumpsys SurfaceFlinger --list)" == *RotationLayer* ]]; do
    [ $SECONDS -lt $end ] || fail "the phone did not finish turning"
    sleep 1
  done
}
key() { adb shell input keyevent "$@"; }

# It removes everything that NodeDesk keeps on the phone, so nobody's own phone may be used.
adb shell 'getprop ro.boot.qemu; getprop ro.kernel.qemu' | grep -q 1 || fail "this is not a simulated phone"
trap keep EXIT

step "Install the app"
adb install -r -g "$apk" > /dev/null
adb shell pm clear $app > /dev/null
adb shell pm grant $app android.permission.RECORD_AUDIO
adb logcat -G 16M
adb logcat -b crash,main,system -c
adb shell settings put system accelerometer_rotation 0
adb shell settings put secure immersive_mode_confirmations confirmed # Android's own help for pages without its bars
adb shell settings put secure stylus_handwriting_enabled 0 # The keyboard of a new phone would explain writing by hand
turn 0
key KEYCODE_WAKEUP
adb shell wm dismiss-keyguard

step "The real engine starts, and nobody is signed in"
start
sees "Sign in with Google"
alive

step "The saved PCs are there at once, before any of them has answered"
adb shell am force-stop $app
adb shell "run-as $app sh -c 'mkdir -p files; echo remembered > files/pretend'"
start
for pc in Office Laptop "Living room" Workshop; do sees "$pc"; done

step "A tap in the moment in which the list appears opens the PC"
connect=$(place "Connect to Office") || fail "\"Connect to Office\" is not on the page"
adb shell am force-stop $app
# On the phone itself, because the way from here takes too long.
adb shell "am start -W -n $app/.MainActivity > /dev/null; input tap $connect"
pid=$(adb shell pidof $app | tr -d '\r')
hears 'connect '
adb shell am force-stop $app
start

step "The PCs answer"
order scene some
sees "Online"

step "Send a file to a PC that is not open, and turn the phone meanwhile"
printf 'Hello from the phone' > "$seen/$file"
adb push "$seen/$file" "/sdcard/Download/$file" > /dev/null
rm "$seen/$file"
adb shell content call --uri content://media --method scan_file --arg "/sdcard/Download/$file" > /dev/null
tap "Send files to Office"
sleep 2
turn 1
sleep 2
turn 0
sleep 2
chooses "$file"
hears 'giveFiles 1 1 20'
sees "Sent"
sees "$file to Office"
[ "$(count 'giveFiles')" = 1 ] || fail "the file was sent more than once"
[ "$(count 'connect ')" = 0 ] || fail "sending a file has opened the PC"
tap "Clear"
hears 'clearFiles'
sees_not "Sent"
adb shell rm -f "/sdcard/Download/$file"

step "Open a PC and close the help for the touchpad. Then the PC hears the phone, and a sign says so"
tap "Connect to Office"
hears '"t":"fields","on":true'
sees "Your phone as a touchpad"
[ "$(count 'microphone true')" = 0 ] || fail "the microphone was on before the help was closed"
tap "Got it"
hears 'microphone true'
sees_dot
sees "Screen of Office"
sees "Keyboard"
middle=$(place "Screen of Office")

step "A tap in the text field of the PC opens the keyboard"
adb shell input tap $middle
hears '"button":"left","down":true'
if adb shell am get-config | grep -q -e '-qwerty-'; then
  # Many simulated phones cannot hide that a PC has a keyboard, and with a real one the phone's stays closed.
  sleep 3
  sees_not "Hide keyboard"
  echo "   This phone has a real keyboard, so it stays closed. The button opens it."
  tap "Keyboard"
fi
sees "Hide keyboard"

step "Write, and press Enter three times"
adb shell input text hello
hears '"k":"text"'
key KEYCODE_ENTER KEYCODE_ENTER KEYCODE_ENTER
hears '"k":"key","vk":13,"down":false'
sleep 1
[ "$(count '"k":"key","vk":13,"down":true')" = 3 ] || fail "three times Enter did not arrive three times"
sees "Screen of Office"

step "Turn the phone while the keyboard is open, and back again"
turn 1
sleep 2
sees "Screen of Office"
turn 0
sleep 2
sees "Screen of Office"
alive

step "Back closes the keyboard and does not leave"
sees "Hide keyboard"
key KEYCODE_BACK
sees "Keyboard"
sees_not "Hide keyboard"
sees "Screen of Office"

step "Shift of the phone's keyboard writes a large letter, and the PC hears of it only around an arrow"
# Every phone has another keyboard, so the debug app brings one that writes what it is told.
adb shell ime enable $keyboard > /dev/null
adb shell ime set $keyboard > /dev/null
tap "Keyboard"
sees "Hide keyboard"
order type 'h i +SHIFT_LEFT -SHIFT_LEFT a l'
hears '"text":"l"'
[ "$(count '"text":"A"')" = 1 ] || fail "the letter after Shift is not large"
[ -z "$(pressed)" ] || fail "the PC got the keys \"$(pressed)\" for a large letter"
order type '+SHIFT_LEFT DPAD_LEFT -SHIFT_LEFT z'
hears '"text":"z"'
gets_keys "+160 +37 -37 -160"
tap "Hide keyboard"
sees_not "Hide keyboard"
adb shell ime disable $keyboard > /dev/null

step "Holding is one right-click"
adb shell input swipe $middle $middle 700
hears '"button":"right","down":false'
[ "$(count '"button":"right","down":true')" = 1 ] || fail "holding was not one right-click"

step "While one finger rests on a button, another one taps on the picture"
sees "Microphone"
two_fingers $(place "Microphone") $middle
hears '"button":"left","down":false'
hears 'microphone false' # The finger was lifted from its button, which is a tap on that.
tap "Microphone"
hears 'microphone true'

step "A real mouse moves the pointer and turns the wheel"
mouse
hears '"k":"wheel","dx":0,"dy":120'
# Whatever looks at the fingers before the picture does can take the mouse away from it. Then only the first one arrives.
[ "$(count '"k":"move"')" -ge 8 ] || fail "the pointer does not follow a mouse"

step "On its side, one tap opens the keyboard, one closes it, and one turns the microphone off or on"
turn 1
sleep 2
tap "Keyboard"
sees "Hide keyboard"
tap "Keyboard"
sees_not "Hide keyboard"
tap "Microphone"
hears 'microphone false'
sees_not "Microphone on"
tap "Microphone"
hears 'microphone true'
sees_dot

step "The second of two quick taps presses nothing else, although everything has moved"
sees "Keyboard"
before=$(place "Keyboard")
adb shell "input tap $before; input tap $before"
sees "Hide keyboard"
sleep 2
sees "Hide keyboard"
[ "$(count microphone)" = 0 ] || fail "the second tap pressed the microphone"
[ "$(count '"down":true')" = 0 ] || fail "the second tap was a click on the PC"
tap "Keyboard"
sees_not "Hide keyboard"

step "Dragging the shortcuts to the other side presses none of them"
sees "Microphone"
before=$(place "Microphone")
adb shell input swipe $before 200 ${before#* } 400
sleep 2
sees "Microphone"
[ "$(place "Microphone")" != "$before" ] || fail "the shortcuts did not move"
[ "$(count microphone)" = 0 ] || fail "dragging pressed the microphone"
sees_not "Hide keyboard"
turn 0
sleep 2
sees "Microphone"
alive

step "Open the settings while connected, and go back"
settings
turn 1
sleep 2
sees "Fingers"
turn 0
sleep 2
key KEYCODE_BACK
sees "Screen of Office"

step "Make the shortcut Ctrl + Alt + F13 and use it"
settings
finds "Toolbar and shortcuts"
tap "Toolbar and shortcuts"
finds "New shortcut"
tap "New shortcut"
finds "F13"
tap "F13"
tap "Ctrl"
tap "Alt"
sees "Ctrl + Alt + F13"
finds "Save"
tap "Save"
sees "Buttons of the bar"
key KEYCODE_BACK
sees_not "Buttons of the bar"
key KEYCODE_BACK
sees_not "Toolbar and shortcuts"
[ -z "$(pressed)" ] || fail "making a shortcut pressed keys on the PC"
tap "Ctrl + Alt + F13"
gets_keys "+17 +18 +124 -124 -18 -17"

step "Go to the background and back"
key KEYCODE_HOME
hears 'microphone false'
hears '{"t":"pause","on":true}'
[ "$(count 'microphone true')" = 0 ] || fail "the PC hears the phone while nobody sees the page"
sleep 2
alive
adb shell am start -W -n $app/.MainActivity > /dev/null
hears '{"t":"pause","on":false}'
hears 'microphone true'
sees_dot
! grep -q -F "$words" "$seen/page.txt" || fail "the sign of the microphone has its words again"
sees "Screen of Office"
sees_not "Hide keyboard"

step "The connection breaks and comes back"
order event '{"e":"link","state":"reconnecting"}'
sleep 2
sees "Screen of Office"
order event '{"e":"link","state":"connected"}'
order event '{"e":"message","message":{"t":"welcome","version":1,"name":"Office","displays":[],"display":1,"files":true,"microphone":true}}'
hears 'microphone true'
sees "Screen of Office"

step "Back asks once, and then the list is there again"
for try in 1 2 3; do
  key KEYCODE_BACK
  look && place "Go back once more to leave." > /dev/null && break
  [ $try -lt 3 ] || fail "Back does not say that it leaves"
  sleep 4 # A slow machine was too late to see it, and Back asks again.
done
sees "Screen of Office"
sees_not "Go back once more to leave."
sees "Screen of Office"
key KEYCODE_BACK KEYCODE_BACK
sees "Your PCs"
sees "Office"
alive

step "Without the permission of Android a question comes first, and after Not now it never comes again"
adb shell pm revoke $app android.permission.RECORD_AUDIO
adb shell am force-stop $app
start
tap "Connect to Office"
sees "Not now"
hidden "Screen of Office"
hidden "Keyboard"
tap "Not now"
sees "Screen of Office"
sees_not "Not now"
order event '{"e":"link","state":"ended","why":"off"}'
tap "Try again"
sees "Screen of Office"
sleep 3
sees_not "Not now"
[ "$(count 'microphone true')" = 0 ] || fail "the PC hears the phone without the permission"
alive

echo "Everything worked."
