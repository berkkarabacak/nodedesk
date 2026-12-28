#!/usr/bin/env bash
# Says what a finished phone app is, read from the file itself and not from the source text.
# Needs ANDROID_HOME, Java and jq.
#
# Usage: app-facts.sh <file.apk>
set -euo pipefail
tools=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -n 1)
badging=$("$tools/aapt2" dump badging "$1" | tr -d '\r')
of() { sed -n "s/^package: .*\\b$1='\\([^']*\\)'.*/\\1/p" <<< "$badging"; }
sdk=$(sed -n "s/^\\(min\\)\\{0,1\\}[sS]dkVersion:'\\([0-9]*\\)'.*/\\2/p" <<< "$badging")
# The words before it change from one version of the tool to the next.
certificate=$(java -jar "$tools/lib/apksigner.jar" verify --print-certs "$1" | tr -d '\r' | sed -n 's/^.*Signer.* certificate SHA-1 digest: \([0-9a-f]*\)$/\1/p' | sort -u)
jq -n --arg package "$(of name)" --arg version "$(of versionName)" --argjson code "$(of versionCode)" --argjson sdk "$sdk" \
  --argjson size "$(wc -c < "$1")" --arg certificate "$certificate" \
  '{package: $package, version: $version, code: $code, sdk: $sdk, size: $size, certificate: $certificate}'
