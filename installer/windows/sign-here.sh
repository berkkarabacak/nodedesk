#!/usr/bin/env bash
# Signs the setup file in installer/windows/dist on the owner's PC and writes latest.json beside it, see docs/releases.md.
# With a folder that has NodeDesk-Android.apk and APP.json, it signs the phone app too and writes latest-phone.json.
# The key is in NodeDesk-update-key in the folder of the person, never in Git.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
key="$HOME/NodeDesk-update-key"
TAURI_SIGNING_PRIVATE_KEY=$(cat "$key/nodedesk-update.key")
TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$(cat "$key/password.txt")
export TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD
bash "$here/sign-update.sh" "$here/dist" "$@"
