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
apk=${APK:-app/build/outputs/apk/debug/app-debug.apk}
seen=${1:-app/build/reports/phone}
file=nodedesk-try.txt # goes to the pretended PC
mkdir -p "$seen"
. ./phone.sh
keyboard=$app/.PretendKeyboard
pin=2468 # for a while, the phone has a lock

keep() {
  look || true
  adb exec-out screencap -p > "$seen/screen.png" || true
  adb logcat -d > "$seen/log.txt" || true
  adb shell settings put system accelerometer_rotation 1 || true
  adb shell ime disable $keyboard > /dev/null || true
  adb shell rm -f "/sdcard/Download/$file" || true
  adb shell locksettings clear --old $pin > /dev/null 2>&1 || true
}

# A screen reader does not find it. The other checks also get what is there but hidden from screen readers.
hidden() {
  local names
  names=$(adb shell "uiautomator dump --compressed /sdcard/page.xml > /dev/null 2>&1 && cat /sdcard/page.xml")
  [ -n "$names" ] || fail "nobody can say what a screen reader finds"
  ! grep -q -F -e " text=\"$1\"" -e " content-desc=\"$1\"" <<< "$names" || fail "a screen reader finds \"$1\" behind the card"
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

# How often the PC would have got this since the last step. With ^ in front, only at the beginning of a line.
count() { adb logcat -d -v raw -s Step Pretend | tr -d '\r' | awk -v step=$steps '$0 == step { on = 1 } on' | grep -c $([[ $1 == ^* ]] || echo -F) -e "$1" || true; }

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

settings() {
  # The menu closes by itself, and on a slow machine that can be before the tap.
  for _ in 1 2 3 4 5 6; do
    look
    if place "Toolbar and buttons" > /dev/null; then return; fi
    if place "Settings" > /dev/null; then adb shell input tap $(place "Settings"); else tap "Open the toolbar"; fi
  done
  sees "Toolbar and buttons"
}

# Something in the menu of the round button. It closes by itself, and on a slow machine that can be before the tap.
menu() {
  for _ in 1 2 3 4 5 6; do
    look
    if place "$1" > /dev/null; then
      adb shell input tap $(place "$1")
      return
    fi
    tap "Open the toolbar"
  done
  fail "\"$1\" is not in the menu"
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
  # Android 16 sometimes keeps that picture for a minute although it has finished turning and shows the page. So nothing
  # fails here: if the page is still covered, whatever comes next does not get its touches and says so.
  end=$((SECONDS + 15))
  while [[ "$(adb shell dumpsys SurfaceFlinger --list)" == *RotationLayer* ]]; do
    [ $SECONDS -lt $end ] || { echo "   Android still keeps the picture of the turn."; break; }
    sleep 1
  done
}

simulated
trap keep EXIT

step "Install the app"
adb install -r -g "$apk" > /dev/null
adb shell pm clear $app > /dev/null
adb shell pm grant $app android.permission.RECORD_AUDIO
adb shell appops set $app REQUEST_INSTALL_PACKAGES deny # Later this would end the app.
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
connect=$(place "Office") || fail "\"Office\" is not on the page"
adb shell am force-stop $app
# On the phone itself, because the way from here takes too long. For some milliseconds after the first picture, Android
# gives no touch to any app. After that none may be lost. Only the line right below "FocusedWindows:" counts, the ones
# after it already name an app that is still waiting for touches.
adb shell "am start -W -n $app/.MainActivity > /dev/null; until dumpsys input | grep -A1 '^ *FocusedWindows:' | grep -q $app || [ \$SECONDS -gt 60 ]; do :; done; input tap $connect"
pid=$(adb shell pidof $app | tr -d '\r')
hears '^connect '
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
tap "Options for Office"
tap "Send files"
sleep 2
turn 1
sleep 2
turn 0
sleep 2
chooses "$file"
hears 'giveFiles 1 1 20'
# Asked when files move for the first time. Before Android 13 nobody has to allow it.
[ "$(adb shell getprop ro.build.version.sdk | tr -d '\r')" -lt 33 ] || tap "Allow"
tap "Sent"
sees "$file to Office"
[ "$(count 'giveFiles')" = 1 ] || fail "the file was sent more than once"
[ "$(count '^connect ')" = 0 ] || fail "sending a file has opened the PC"
tap "Clear"
hears 'clearFiles'
sees "Connect to Office" # A page with nothing to show closes by itself.
sees_not "Sent"

step "Another app shares the file, and one tap sends it"
address=$(adb shell content query --uri content://media/external/file --projection _id:_display_name | tr -d '\r' | sed -n "s/.*_id=\([0-9]*\), _display_name=$file\$/\1/p" | tail -n 1)
[ -n "$address" ] || fail "the phone does not know the file"
address=content://media/external/file/$address
# With the address in both places, Android lets NodeDesk read it, as it does when a person shares something.
adb shell am start -W -a android.intent.action.SEND -t text/plain -d $address --eu android.intent.extra.STREAM $address --grant-read-uri-permission -n $app/.MainActivity > /dev/null
sees "Send to"
sees_not "Settings"
tap "Office"
hears 'giveFiles 1 1 20'
[ "$(count 'giveFiles')" = 1 ] || fail "the file was sent more than once"
sees "Connect to Office" # The page closes by itself.
adb shell rm -f "/sdcard/Download/$file"

step "A PC sends a file to this phone"
order scene comes
tap "Sent and received"
sees "Boarding pass.pdf from Office"
sees "Open Downloads"
tap "Clear"
sees_not "Sent and received"
order scene some
sees "Online"

step "Open a PC and close the help for the touchpad. Then the PC hears the phone, and a sign says so"
tap "Connect to Office"
hears '"t":"fields","on":true'
# A screen that nobody sees there shall have the shape of this phone.
hears '"unseen":true'
# The Wi-Fi of the phone stays awake meanwhile.
adb shell dumpsys wifi | grep -q "nodedesk:picture" || fail "the Wi-Fi may sleep"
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
sees "Toolbar and buttons"
turn 0
sleep 2
key KEYCODE_BACK
sees "Screen of Office"

step "Make the shortcut Ctrl + Alt + F13 and use it"
settings
finds "Toolbar and buttons"
tap "Toolbar and buttons"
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
sees_not "Toolbar and buttons"
[ -z "$(pressed)" ] || fail "making a shortcut pressed keys on the PC"
tap "Ctrl + Alt + F13"
gets_keys "+17 +18 +124 -124 -18 -17"

step "A picture that is copied on the PC gets to the phone, and from there back to the PC, where it is pasted"
order copy '640 480'
# The words are gone after three seconds, and asking from here takes a slow phone as long. So it looks by itself, in the
# moment in which the picture is there.
adb shell "for n in \$(seq 40); do logcat -d -v raw -s Step Pretend | sed -n '/^$steps\$/,\$p' | grep -q 'a picture on the phone: true' && break; sleep 0.2; done
  uiautomator dump /sdcard/page.xml > /dev/null 2>&1; cat /sdcard/page.xml" | tr '<' '\n' > "$seen/page.txt"
place "Copied on the PC. You can paste it on this phone." > /dev/null || fail "nobody says that a picture was copied on the PC"
hears 'a picture on the phone: true'
menu "Paste"
hears 'copied 640 x 480'
gets_keys "+17 +86 -86 -17"

step "Nothing goes over while the shared clipboard is turned off"
settings
finds "Keyboard and clipboard"
tap "Keyboard and clipboard"
finds "Share the clipboard"
tap "Share the clipboard"
hears 'share false'
key KEYCODE_BACK
sees_not "Share the clipboard"
key KEYCODE_BACK
sees "Screen of Office"
order copy '32 32'
hears 'a picture on the phone: false'
menu "Paste"
sees "The shared clipboard is turned off on this phone. You can turn it on under Settings."
[ "$(count 'copied ')" = 0 ] || fail "the picture went to the PC"
[ -z "$(pressed)" ] || fail "the PC got the keys \"$(pressed)\""
settings
finds "Keyboard and clipboard"
tap "Keyboard and clipboard"
finds "Share the clipboard"
tap "Share the clipboard"
hears 'share true'
key KEYCODE_BACK
sees_not "Share the clipboard"
key KEYCODE_BACK
sees "Screen of Office"

step "Speak, and it is typed on the PC, which does not hear the phone meanwhile"
tap "Speak to type"
hears 'microphone false'
sees "Tap where the text should go on Office, then speak."
order speak 'Good…'
sees "Good"
[ "$(count '"k":"text"')" = 0 ] || fail "it was typed before it was certain"
order speak 'Good morning.'
hears '"k":"text","text":"Good morning. "'
sees "Tap where the text should go on Office, then speak."
order speak 'How are you?'
hears '"k":"text","text":"How are you? "'
tap "Enter"
hears '"k":"key","vk":13,"down":true'
tap "Stop"
sees_not "Tap where the text should go on Office, then speak."
hears 'microphone true'

step "The sound check hears both ends, and says so if nothing arrives"
menu "Sound check"
hears '"t":"check","on":true'
sees "Office hears you."
sees "Cable (Pretended)"
order arrives no
sees "Office does not hear you, although your phone does. Turn the microphone off and on again, or use Speak to type."
finds "Play a test sound"
tap "Play a test sound"
hears '"t":"chime"'
order arrives yes
sees "Office hears you."
tap "Close"
hears '"t":"check","on":false'
sees_not "Office hears you."

step "A PC without a virtual microphone turns the speech into text itself, and gets a microphone with one tap"
welcome='"t":"welcome","displays":[{"id":1,"name":"Built-in screen","width":2880,"height":1800,"primary":true}],"display":1,"files":true,"door":true,"copied":true,"dark":true,"check":true,"fit":true'
order event '{"e":"message","message":{'"$welcome"',"cable":true,"speech":["en"]}}'
# The picture itself offers it once.
sees "This PC cannot hear your phone yet."
tap "Set it up"
hears '"t":"cable"'
sees "Setting up the microphone. If Windows asks on Office, somebody there has to choose Yes."
sees_not "Setting up the microphone. If Windows asks on Office, somebody there has to choose Yes."
sees "Office hears you."
tap "Close"
order event '{"e":"message","message":{'"$welcome"',"cable":true,"speech":["en"]}}'
tap "Speak to type"
hears 'dictate 1 en'
hears 'dictate hears'
order speak 'Good…'
sees "Good"
order speak 'Good evening.'
hears '"k":"text","text":"Good evening. "'
tap "Stop"
hears 'dictate said'
sees_not "Tap where the text should go on Office, then speak."
# The PC cannot do it after all. The phone goes on without a word.
tap "Speak to type"
hears 'dictate 1 en'
order speak '!'
hears 'ears '
order speak 'Good night.'
hears '"k":"text","text":"Good night. "'
tap "Stop"
hears 'ears finish'
sees_not "Tap where the text should go on Office, then speak."
menu "Sound check"
sees "Programs on Office cannot hear you yet. NodeDesk can set that up now."
sees "Set up the microphone"
tap "Close"
order event '{"e":"message","message":{'"$welcome"',"microphone":true}}'

step "The screens of the PC are black until somebody presses a key there"
menu "Black screen there"
hears '"t":"dark","on":true'
sees "The screen of the PC is black now. Any key pressed there shows it again."
order event '{"e":"message","message":{"t":"dark","on":false}}'
sees "The screen of the PC can be seen there again. Somebody pressed a key, or Windows shows its lock screen."

step "The screen of the PC takes the shape of the phone"
for _ in 1 2 3; do
  menu "Fit to this phone"
  look
  if place "1080 × 1920" > /dev/null || place "The screen of the PC stays as it is" > /dev/null; then break; fi
done
tap "The screen of the PC takes a shape and a size of text that suit your phone while you are connected"
hears '"t":"fit","on":true,"width":'
sees "1080 × 1920"
tap "1080 × 1920"
hears '"size":[1080,1920]'
tap "150 %"
hears '"scale":150'
tap "The screen of the PC stays as it is"
hears '"t":"fit","on":false'
sees_not "1080 × 1920"
key KEYCODE_BACK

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

step "Open a second PC beside the first one, and swipe on the name to go back"
sideways() { # from the middle of the button with this name
  sees "$1"
  local at; at=$(place "$1")
  adb shell input swipe ${at% *} ${at#* } $((${at% *} $2)) ${at#* } 250
}
tap "Office, open PCs"
sees "Open another PC"
hidden "Open the toolbar"
tap "Open another PC"
tap "Laptop"
hears 'front 2'
sees "Screen of Laptop"
hears 'microphone true'
[ "$(count 'disconnect 1')" = 0 ] || fail "the first PC was closed"
sideways "Laptop, open PCs: 2" -300
hears 'front 1'
sees "Screen of Office"
sees_dot
sideways "Office, open PCs: 2" +300
sees "Screen of Laptop"
alive

step "The cards of the open PCs stay when the phone is turned, and a tap goes to one of them"
tap "Laptop, open PCs: 2"
sees "You are here"
turn 1
sleep 2
sees "You are here"
tap "Office"
hears 'front 1'
sees "Screen of Office"
turn 0
sleep 2

step "Holding goes to the PC that the person has chosen for it"
settings
finds "Shortcuts"
tap "Shortcuts"
sees "Change between PCs"
finds "Go to Laptop"
tap "Go to Laptop"
sees "No gesture"
tap "Press and hold"
key KEYCODE_BACK
sees "Change between PCs"
key KEYCODE_BACK
key KEYCODE_BACK
sees "Screen of Office"
adb shell input swipe $middle $middle 700
hears 'front 2'
sees "Screen of Laptop"
settings
tap "Shortcuts"
finds "Go to Laptop"
tap "Go to Laptop"
tap "No gesture"
key KEYCODE_BACK
key KEYCODE_BACK
key KEYCODE_BACK
sees "Screen of Laptop"
sideways "Laptop, open PCs: 2" -300
hears 'front 1'
sees "Screen of Office"
alive

step "What is typed gets to the PC in front only, and the cross closes the other one"
adb shell ime enable $keyboard > /dev/null
adb shell ime set $keyboard > /dev/null
sleep 1
menu "Keyboard"
sees "Hide keyboard"
order type "h i"
hears '"text":"h"'
[ "$(count 'to 2 {"t":"input"')" = 0 ] || fail "the other PC got what was typed"
key KEYCODE_BACK
sees_not "Hide keyboard"
tap "Office, open PCs: 2"
tap "End the connection to Laptop"
hears 'disconnect 2'
sees_not "End the connection to Laptop"
key KEYCODE_BACK
sees "Office, open PCs"
sees "Screen of Office"
alive

step "Back asks once, and then the list is there again. The PC stays open until somebody ends it"
for try in 1 2 3; do
  key KEYCODE_BACK
  look && place "Go back once more to see your PCs." > /dev/null && break
  [ $try -lt 3 ] || fail "Back does not say that it leaves"
  sleep 4 # A slow machine was too late to see it, and Back asks again.
done
sees "Screen of Office"
sees_not "Go back once more to see your PCs."
sees "Screen of Office"
key KEYCODE_BACK KEYCODE_BACK
sees "Go to Office"
[ "$(count 'disconnect')" = 0 ] || fail "Back has closed the PC"
tap "Options for Office"
tap "End connection"
hears 'disconnect 1'
sees_not "Go to Office"
alive

step "A dot tells about a new version, and nothing is loaded before the person says so"
order newer half
tap "Settings"
finds "New versions"
tap "New versions"
sees "You have the newest version."
tap "Look now"
sees "There is a new version"
key KEYCODE_BACK
sees_not "There is a new version"
key KEYCODE_BACK
sees "Settings. There is a new version."
sees_not "There is a new version"
tap "Settings. There is a new version."
sees "Version 2.9.0 is available"
tap "New versions"
finds "Update"
tap "Update"
sees "Let NodeDesk update itself"
tap "Not now"
sees_not "Let NodeDesk update itself"
[ "$(count 'fetchNews')" = 0 ] || fail "something was loaded without a yes"
key KEYCODE_BACK
sees "Version 2.9.0 is available"
key KEYCODE_BACK
sees "Connect to Office"
# Many Androids end the app when it gets the permission. Then people open it again, and it has to be there again.
adb shell "run-as $app sh -c 'echo some half > files/pretend'"
adb shell appops set $app REQUEST_INSTALL_PACKAGES allow
sleep 2
start
tap "Settings. There is a new version."
tap "New versions"
finds "Update"
tap "Update"
hears 'fetchNews'
sees "Loading the new version"
key KEYCODE_BACK
key KEYCODE_BACK

step "Loading a new version stops for a PC and goes on after it"
finds "Connect to Office"
tap "Connect to Office"
hears 'stopNews false'
sees "Screen of Office"
order event '{"e":"link","state":"ended","why":"off"}'
hears 'fetchNews'
tap "Back to your PCs"
tap "Settings. There is a new version."
tap "New versions"
finds "Cancel"
tap "Cancel"
hears 'stopNews true'
key KEYCODE_BACK
key KEYCODE_BACK
sees "Settings. There is a new version."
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

step "The phone asks for its own lock before it opens a PC, and only the right PIN counts"
opens() {
  sleep 2
  adb shell input text "$1"
  key KEYCODE_ENTER
}
order event '{"e":"link","state":"ended","why":"off"}'
tap "Back to your PCs"
sees "Connect to Office"
adb shell locksettings set-pin $pin > /dev/null
key KEYCODE_HOME
start
tap "Settings. There is a new version."
finds "This phone"
tap "This phone"
finds "Unlock before connecting"
tap "Unlock before connecting"
sees_not "Unlock before connecting"
opens $pin
sees "Unlock before connecting"
key KEYCODE_BACK
sees_not "Unlock before connecting"
key KEYCODE_BACK
tap "Connect to Office"
sees_not "Connect to Office"
opens 1111
sleep 2
key KEYCODE_BACK KEYCODE_BACK
sees "Connect to Office"
[ "$(count '^connect ')" = 0 ] || fail "a PC was opened with the wrong PIN"
tap "Connect to Office"
sees_not "Connect to Office"
opens $pin
hears '^connect '
sees "Screen of Office"
alive

step "A report can be sent, and the pages can be light"
order event '{"e":"link","state":"ended","why":"off"}'
tap "Back to your PCs"
tap "Settings. There is a new version."
finds "About NodeDesk"
tap "About NodeDesk"
finds "Send a report"
tap "Send a report"
sees "NodeDesk-report.txt"
report=$(adb shell run-as dev.nodedesk.app cat cache/report/NodeDesk-report.txt)
grep -q "^NodeDesk [0-9.]*, .*, Android " <<< "$report" || fail "the report does not say what it is about"
grep -q "I/NodeDesk" <<< "$report" || fail "the report has nothing of what NodeDesk did"
! grep -qi "example.com\|Office" <<< "$report" || fail "the report has names in it"
key KEYCODE_BACK
sees "Send a report"
key KEYCODE_BACK
finds "This phone"
tap "This phone"
tap "Light"
sees "Like the phone"
hears 'keepSettings {"phone.shade":"Light"}'
alive

step "Another phone has made a shortcut, and this one stops taking part"
order settings '{"mine":"[{\"id\":7,\"name\":\"Mail\",\"keys\":[17,124]}]","phone.shade":"Dark"}'
key KEYCODE_BACK
finds "Shortcuts"
tap "Shortcuts"
sees "Change between PCs"
finds "My shortcuts"
tap "My shortcuts"
sees "Mail"
key KEYCODE_BACK
sees "My shortcuts"
key KEYCODE_BACK
finds "Account and phones"
tap "Account and phones"
finds "Same settings on all devices"
tap "Same settings on all devices"
hears 'shareSettings false'
tap "Same settings on all devices"
hears 'shareSettings true'
[ "$(count 'keepSettings {"phone.shade"')" = 0 ] || fail "it said again what it had just heard"
alive

echo "Everything worked."
