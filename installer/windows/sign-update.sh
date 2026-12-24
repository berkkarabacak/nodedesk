#!/usr/bin/env bash
# Signs a setup file and writes latest.json, from which every installed NodeDesk
# learns about the new version. Needs minisign, jq and npm ci in apps/desktop.
# TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD are the key.
#
# Usage: sign-update.sh <folder with NodeDesk-Setup-x64.exe and VERSION.txt>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
dist=$(cd "$1" && pwd)
[[ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]] || { echo '::error::The key for updates is missing, see docs/releases.md' >&2; exit 1; }
version=$(tr -d '[:space:]' < "$dist/VERSION.txt")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The signature covers this name, so an old setup file can never pass as a new one.
cp "$dist/NodeDesk-Setup-x64.exe" "$work/NodeDesk-$version.exe"
(cd "$root/apps/desktop" && npx --no-install tauri signer sign "$work/NodeDesk-$version.exe" > /dev/null)

# Every NodeDesk accepts only this key. Signed with another one, they would all stay without updates.
base64 -d < "$root/apps/desktop/src-tauri/update.pub" > "$work/key.pub"
base64 -d "$work/NodeDesk-$version.exe.sig" > "$work/setup.minisig"
minisign -V -p "$work/key.pub" -x "$work/setup.minisig" -m "$work/NodeDesk-$version.exe"
grep -q $'\t'"file:NodeDesk-$version.exe\$" "$work/setup.minisig"

jq -n --arg version "$version" --arg signature "$(cat "$work/NodeDesk-$version.exe.sig")" \
  --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg url "https://github.com/berkkarabacak/nodedesk/releases/download/v$version/NodeDesk-Setup-x64.exe" \
  '{version: $version, pub_date: $date, platforms: {"windows-x86_64": {signature: $signature, url: $url}}}' \
  > "$dist/latest.json"
