# What the trials on a simulated phone have in common: reading its pages the way a screen reader does, and tapping.
# For `source`, after setting `seen`, the folder that gets the last page.

export MSYS_NO_PATHCONV=1 # On Windows, Git's shell would change the paths of the phone.
app=dev.nodedesk.app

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

sees_not() {
  local end=$((SECONDS + 20))
  until look && ! place "$1" > /dev/null; do
    [ $SECONDS -lt $end ] || fail "\"$1\" is still on the page"
  done
}

tap() {
  sees "$1"
  adb shell input tap $(place "$1")
}

# Pulls the page up until this is on it, and not at the very bottom, where Android's own bar is.
finds() {
  local wide high at
  read -r wide high <<< "$(adb shell wm size | tr -d '\r' | sed -n 's/^Physical size: \([0-9]*\)x\([0-9]*\)$/\1 \2/p')"
  for _ in 1 2 3 4 5 6 7 8; do
    look && at=$(place "$1") && [ "${at#* }" -lt $((high * 94 / 100)) ] && return
    adb shell input swipe 20 $((high * 7 / 10)) 20 $((high * 4 / 10)) 500
    sleep 1
  done
  fail "\"$1\" is not on the page"
}

start() {
  adb shell am start -W -n $app/.MainActivity > /dev/null
  sleep 1
  pid=$(adb shell pidof $app | tr -d '\r')
  [ -n "$pid" ] || { pid=none; alive; }
}

key() { adb shell input keyevent "$@"; }

# A trial removes everything that NodeDesk keeps on the phone, so nobody's own phone may be used.
simulated() {
  adb shell 'getprop ro.boot.qemu; getprop ro.kernel.qemu' | grep -q 1 || fail "this is not a simulated phone"
  # A busy phone says that its own programs do not answer, and that covers the app. `alive` looks for the same about
  # the app in the log.
  adb shell settings put global hide_error_dialogs 1
  adb shell am broadcast -a android.intent.action.CLOSE_SYSTEM_DIALOGS > /dev/null
}
