#!/usr/bin/env bash
# Tries sign-update.sh with a key made for this moment and files that are not real.
# Needs minisign, jq and npm ci in apps/desktop.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail() { echo "FAILED: $*" >&2; exit 1; }
signs() { bash "$root/installer/windows/sign-update.sh" "$work/pc" "$@" > "$work/said.txt" 2>&1; }
refuses() {
  ! signs "${@:2}" || fail "$1 was signed"
  echo "refused: $1"
}

(cd "$root/apps/desktop" && npx --no-install tauri signer generate --ci -p test -w "$work/key" > /dev/null)
export TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD=test
TAURI_SIGNING_PRIVATE_KEY=$(cat "$work/key")
mkdir "$work/pc" "$work/phone"
echo 9.9.9-preview.1 > "$work/pc/VERSION.txt"
echo setup > "$work/pc/NodeDesk-Setup-x64.exe"
echo app > "$work/phone/NodeDesk-Android.apk"
facts='{"package": "dev.nodedesk.app", "version": "9.9.9-preview.1", "code": 99, "sdk": 28, "size": 4, "certificate": "00"}'
echo "$facts" > "$work/phone/APP.json"

signs "" "$work/key.pub" || { cat "$work/said.txt"; fail "the setup file alone was not signed"; }
[[ ! -e "$work/pc/latest-phone.json" ]] || fail "there is a list with a phone app that nobody gave"

signs "$work/phone" "$work/key.pub" || { cat "$work/said.txt"; fail "both files were not signed"; }
jq -e '.platforms | keys == ["windows-x86_64"]' "$work/pc/latest.json" > /dev/null || fail "latest.json must hold the setup file only"
jq -e '.version == "9.9.9-preview.1" and .platforms.android.size == 4 and .platforms.android.code == 99 and .platforms.android.sdk == 28
  and (.platforms.android.url | endswith("/v9.9.9-preview.1/NodeDesk-Android.apk"))' "$work/pc/latest-phone.json" > /dev/null || fail "the phone app is not right in latest-phone.json"
[[ "$(jq -S 'del(.platforms.android)' "$work/pc/latest-phone.json")" == "$(jq -S . "$work/pc/latest.json")" ]] || fail "the two lists differ for the PCs"
for entry in windows-x86_64:exe android:apk; do
  jq -r ".platforms[\"${entry%:*}\"].signature" "$work/pc/latest-phone.json" | tr -d '\r' | base64 -d | grep -q "file:NodeDesk-9.9.9-preview.1.${entry#*:}\$" || fail "the signature of ${entry%:*} names another file"
done
echo "signed: both files, each with its name and version"

refuses "a file with another key than the one that every NodeDesk knows" "$work/phone"
for wrong in 'del(.size)' '.code = "99"' '.sdk = 28.5' '.size = 0'; do
  jq "$wrong" <<< "$facts" > "$work/phone/APP.json"
  refuses "a phone app with $wrong" "$work/phone" "$work/key.pub"
done
rm "$work/phone/APP.json"
refuses "a phone app that nobody has looked into" "$work/phone" "$work/key.pub"
unset TAURI_SIGNING_PRIVATE_KEY
refuses "a file without a key" "" "$work/key.pub"
echo "All good."
