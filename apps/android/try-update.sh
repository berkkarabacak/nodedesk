#!/usr/bin/env bash
# Updates NodeDesk on a simulated phone from version to version the way a person would, with a key that is thrown
# away, a list of its own, and the pretended Google. It fails if something goes wrong that must not, if the app
# crashes, or if somebody is not signed in any more afterwards.
#
#   bash try-update.sh [folder]
#
# The folder gets the three copies of the app that it builds, the last page and the log of the phone. COPIES=there
# takes the copies that are in it already. ANDROID_SERIAL chooses one of several phones. Needs npm ci in
# apps/desktop, for signing. Takes about ten minutes, and longer if the engine has to be built.
set -euo pipefail
cd "$(dirname "$0")"
seen=${1:-app/build/reports/update}
mkdir -p "$seen"
seen=$(cd "$seen" && pwd)
. ./phone.sh

google=8821
news=8822
first=9.9.8 second=9.9.9 third=9.9.10
web=$seen/web
mkdir -p "$web"
rm -f "$web"/*
started=()

keep() {
  look || true
  adb exec-out screencap -p > "$seen/screen.png" || true
  adb logcat -d > "$seen/log.txt" || true
  adb shell 'svc wifi enable; svc data enable' || true
  [ ${#started[@]} = 0 ] || kill "${started[@]}" 2> /dev/null || true
}

# On Windows, programs that are not from Git need the path of Windows.
pc() { if command -v cygpath > /dev/null; then cygpath -m "$1"; else echo "$1"; fi; }

export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=test
tauri() { (cd ../desktop && npx --no-install tauri signer "$@"); }
if [ "${COPIES:-}" != there ]; then
  tauri generate --ci --force -p test -w "$(pc "$seen/key")" > /dev/null
  for version in $first $second $third; do
    echo "Building the copy $version"
    ./gradlew assembleRelease -q -Pgoogle=http://10.0.2.2:$google -Pnews=http://10.0.2.2:$news/latest.json \
      "-PnewsKey=$(tr -d '\r\n' < "$seen/key.pub")" -Pnewer=$version
    cp app/build/outputs/apk/release/app-release.apk "$seen/NodeDesk-$version.apk"
    TAURI_SIGNING_PRIVATE_KEY=$(cat "$seen/key") tauri sign "$(pc "$seen/NodeDesk-$version.apk")" > /dev/null
  done
  # Nobody should install one of them by mistake.
  rm app/build/outputs/apk/release/app-release.apk
fi

# Offers this version. The list is replaced last, as when publishing.
offers() {
  cp "$seen/NodeDesk-$1.apk" "$web/"
  node -e 'const fs = require("node:fs"), [version, file, url, out] = process.argv.slice(1)
    fs.writeFileSync(out, JSON.stringify({ version, pub_date: "2026-01-01T00:00:00Z", platforms: { android: {
      url, signature: fs.readFileSync(file + ".sig", "utf8").trim(), size: fs.statSync(file).size, sdk: 28, code: 1 } } }))' \
    "$1" "$(pc "$seen/NodeDesk-$1.apk")" "http://10.0.2.2:$news/NodeDesk-$1.apk" "$(pc "$web/latest.json")"
}

installed() { adb shell dumpsys package $app | tr -d '\r' | sed -n 's/^ *versionName=//p' | head -1; }
# Answers what Android and Google ask until this version is there. Google may want to look at an app that it does not
# know. These copies are nobody's business, so it gets none.
is_installed() {
  local end=$((SECONDS + 120)) name last at
  until [ "$(installed)" = "$1" ]; do
    [ $SECONDS -lt $end ] || fail "version $(installed) is there and not $1"
    look || true
    # The last line of a text, and nothing else can be tapped there.
    last=$(grep -m1 -F 'Install without scanning"' "$seen/page.txt" | sed -E 's/.* bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \3 \4/' || true)
    if [ -n "$last" ]; then
      echo "   Google wants to scan it."
      adb shell input tap $(awk '{ print int(($1 + $2) / 2), $3 - 60 }' <<< "$last")
    else
      for name in "More details" Update UPDATE Install INSTALL; do
        if at=$(place "$name"); then
          adb shell input tap $at
          break
        fi
      done
    fi
    sleep 1
  done
}

# Android's own pages have other names on other phones.
taps_one_of() {
  local end=$((SECONDS + 60)) name
  while [ $SECONDS -lt $end ]; do
    look || true
    for name in "$@"; do
      if place "$name" > /dev/null; then
        adb shell input tap $(place "$name")
        return
      fi
    done
  done
  fail "none of these is on the page: $*"
}

# The first page has only a dot for a newer version.
opens_news() {
  tap "Settings. There is a new version."
  tap "New versions"
}

requests() { grep -c -F -e "$1" "$seen/web.txt" || true; }

simulated
trap keep EXIT
if [ -z "${GOOGLE:-}" ]; then
  (cd ../../crates/account && cargo build --locked --quiet --example google)
  GOOGLE=../../crates/account/target/debug/examples/google
fi
"$GOOGLE" $google > "$seen/google.txt" & started+=($!)
node try-update.mjs $news "$(pc "$web")" > "$seen/web.txt" & started+=($!)

step "Install version $first and sign in"
offers $first
adb uninstall $app > /dev/null 2>&1 || true
adb install "$(pc "$seen/NodeDesk-$first.apk")" > /dev/null
adb logcat -G 16M
adb logcat -b crash,main,system -c
adb shell settings put system accelerometer_rotation 0
key KEYCODE_WAKEUP
adb shell wm dismiss-keyguard
start
tap "Sign in with Google"
sees "No PC yet."

step "There is nothing newer, and then there is"
tap "Settings"
finds "New versions"
tap "New versions"
sees "You have the newest version."
offers $second
tap "Look now"
sees "NodeDesk $second, $(node -p "Math.round($(stat -c %s "$seen/NodeDesk-$second.apk") / 1e6)") MB"
[ "$(requests .apk)" = 0 ] || fail "something was loaded without a yes"
key KEYCODE_BACK
key KEYCODE_BACK
opens_news
finds "Update"

step "Android's permission comes first"
echo 500000 > "$web/slow"
tap "Update"
sees "Let NodeDesk update itself"
[ "$(requests .apk)" = 0 ] || fail "something was loaded before the permission"
tap "Open the page"
taps_one_of "Allow from this source" "Allow from this source " "NodeDesk"
sleep 2
key KEYCODE_BACK
sleep 1
# Android 11 ends the app when it gets the permission.
[ -n "$(adb shell pidof $app)" ] || { echo "   Android has ended the app."; start; opens_news; finds "Update"; tap "Update"; }
sees "Loading the new version"

step "Without internet it waits, and then it goes on at the same byte"
sleep 2
adb shell 'svc wifi disable; svc data disable'
sees "No internet at the moment. It goes on by itself."
adb shell 'svc wifi enable; svc data enable'
end=$((SECONDS + 90))
until grep -q -E "^NodeDesk-$second.apk from [1-9]" "$seen/web.txt"; do
  [ $SECONDS -lt $end ] || fail "loading does not go on where it stopped"
  sleep 1
done

step "A version that is taken back while it loads is not offered any more"
echo '{"version":"0.0.0","platforms":{}}' > "$web/latest.json"
adb shell 'svc wifi disable; svc data disable'
sees "No internet at the moment. It goes on by itself."
adb shell 'svc wifi enable; svc data enable'
sees "This version is not offered any more."
key KEYCODE_BACK
key KEYCODE_BACK
sees "Settings" # without a dot
[ "$(installed)" = $first ] || fail "it was installed all the same"

step "A file with one other byte is deleted and not installed"
rm "$web/slow"
offers $second
# Behind everything that is on the phone already.
printf 'x' | dd of="$web/NodeDesk-$second.apk" bs=1 seek=$(($(stat -c %s "$web/NodeDesk-$second.apk") - 1000)) conv=notrunc 2> /dev/null
adb shell am force-stop $app
start
opens_news
finds "Update"
tap "Update"
sees "The file was damaged on the way, so NodeDesk deleted it."
[ "$(installed)" = $first ] || fail "it was installed all the same"

step "Try again, answer Android, and version $second is there. Nobody has to sign in again"
offers $second
tap "Try again"
is_installed $second
sleep 2
start
sees "No PC yet."
sees_not "NodeDesk is up to date"
alive

step "The next version needs one touch, if Android does not want to ask again"
offers $third
adb shell am force-stop $app
start
opens_news
finds "Update"
tap "Update"
is_installed $third
sleep 2
start
sees "No PC yet."
tap "Settings"
tap "New versions"
finds "This is version $third."
alive

echo "Everything worked."
