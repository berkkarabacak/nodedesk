#!/usr/bin/env bash
# Signs a built setup file and writes latest.json, which installed copies of
# NodeDesk read to update themselves. Needs minisign, jq and npm ci in
# apps/desktop. The private key comes from TAURI_SIGNING_PRIVATE_KEY and
# TAURI_SIGNING_PRIVATE_KEY_PASSWORD.
#
# Usage: sign-update.sh <folder with NodeDesk-Setup-x64.exe and VERSION.txt>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
dist=$(cd "$1" && pwd)
public=$(tr -d '[:space:]' < "$root/apps/desktop/src-tauri/update.pub")
[[ -n "$public" ]] || { echo 'update.pub is empty. See docs/releases.md.' >&2; exit 1; }
[[ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]] || { echo 'The private update key is missing. See docs/releases.md.' >&2; exit 1; }
version=$(tr -d '[:space:]' < "$dist/VERSION.txt")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The signature covers this file name, which ties the file to its version.
cp "$dist/NodeDesk-Setup-x64.exe" "$work/NodeDesk-$version.exe"
(cd "$root/apps/desktop" && npx --no-install tauri signer sign "$work/NodeDesk-$version.exe" > /dev/null)

# Installed copies accept only this key. Publishing anything else would leave
# them without updates.
base64 -d <<< "$public" > "$work/key.pub"
base64 -d "$work/NodeDesk-$version.exe.sig" > "$work/setup.minisig"
minisign -V -p "$work/key.pub" -x "$work/setup.minisig" -m "$work/NodeDesk-$version.exe"
grep -q $'\t'"file:NodeDesk-$version.exe\$" "$work/setup.minisig"

jq -n --arg version "$version" --arg signature "$(cat "$work/NodeDesk-$version.exe.sig")" \
  --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg url "https://github.com/berkkarabacak/nodedesk/releases/download/v$version/NodeDesk-Setup-x64.exe" \
  '{version: $version, pub_date: $date, platforms: {"windows-x86_64": {signature: $signature, url: $url}}}' \
  > "$dist/latest.json"
