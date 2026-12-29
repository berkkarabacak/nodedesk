#!/usr/bin/env bash
# Signs a setup file and writes latest.json, from which every installed NodeDesk
# learns about the new version. With the phone app, it writes latest-phone.json too,
# which has both, see docs/releases.md. Needs jq, npm ci in apps/desktop, and minisign or Rust.
# TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD are the key.
#
# Usage: sign-update.sh <folder with NodeDesk-Setup-x64.exe and VERSION.txt>
#                       [folder with NodeDesk-Android.apk and APP.json] [public key, only for the test]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
dist=$(cd "$1" && pwd)
app=${2:+$(cd "$2" && pwd)}
public=${3:-$root/apps/desktop/src-tauri/update.pub}
[[ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]] || { echo '::error::The key for updates is missing, see docs/releases.md' >&2; exit 1; }
version=$(tr -d '[:space:]' < "$dist/VERSION.txt")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
base64 -d < "$public" > "$work/key.pub"

# The signature covers the name with the version, so an old file can never pass as a new one.
sign() {
  cp "$1" "$work/$2"
  (cd "$root/apps/desktop" && npx --no-install tauri signer sign "$work/$2" > /dev/null)
  # Every NodeDesk accepts only this key. Signed with another one, they would all stay without updates.
  base64 -d "$work/$2.sig" > "$work/minisig"
  if command -v minisign > /dev/null; then
    minisign -V -p "$work/key.pub" -x "$work/minisig" -m "$work/$2"
  else
    # The way NodeDesk itself looks at it.
    (cd "$root/crates/news" && NODEDESK_SIGNED="$(cygpath -m "$work/$2" 2> /dev/null || echo "$work/$2")" NODEDESK_SIGNED_KEY="$(cat "$public")" \
      cargo test --locked -- --ignored --exact tests::what_was_just_signed_is_accepted)
  fi
  grep -q $'\t'"file:$2\$" "$work/minisig"
}

# One entry without an address or a signature, and no PC can read the list any more.
check() {
  jq -e --arg version "$version" '
    def text: type == "string" and length > 0;
    def whole: type == "number" and . == floor and . > 0;
    .version == $version and (.pub_date | text)
    and (.platforms | has("windows-x86_64") and all(.[]; (.url | text) and (.signature | text)))
    and (.platforms.android | . == null or ((.size | whole) and (.code | whole) and (.sdk | whole)))
  ' "$1" > /dev/null || { echo "::error::$(basename "$1") is not a list that every NodeDesk can read" >&2; exit 1; }
}

# Before anything is signed, so that nothing half finished is left behind.
if [[ -n "$app" ]]; then
  jq -e 'def whole: type == "number" and . == floor and . > 0; (.size | whole) and (.code | whole) and (.sdk | whole)' "$app/APP.json" > /dev/null ||
    { echo '::error::APP.json does not say what the phone app is' >&2; exit 1; }
fi

files="https://github.com/berkkarabacak/nodedesk/releases/download/v$version"
sign "$dist/NodeDesk-Setup-x64.exe" "NodeDesk-$version.exe"
jq -n --arg version "$version" --rawfile signature "$work/NodeDesk-$version.exe.sig" \
  --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --arg url "$files/NodeDesk-Setup-x64.exe" \
  '{version: $version, pub_date: $date, platforms: {"windows-x86_64": {signature: ($signature | rtrimstr("\n")), url: $url}}}' \
  > "$dist/latest.json"
check "$dist/latest.json"

if [[ -n "$app" ]]; then
  sign "$app/NodeDesk-Android.apk" "NodeDesk-$version.apk"
  jq --slurpfile app "$app/APP.json" --rawfile signature "$work/NodeDesk-$version.apk.sig" --arg url "$files/NodeDesk-Android.apk" \
    '.platforms.android = {signature: ($signature | rtrimstr("\n")), url: $url} + ($app[0] | {size, code, sdk})' \
    "$dist/latest.json" > "$dist/latest-phone.json"
  check "$dist/latest-phone.json"
  jq -e '.platforms | has("android")' "$dist/latest-phone.json" > /dev/null
fi
