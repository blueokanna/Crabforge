#!/usr/bin/env bash
set -euo pipefail

platform="$1"
version=3.47.9
case "$platform" in
  linux) archive="flutter_linux_${version}-stable.tar.xz"; digest=25ed8c3c29d51a7353f2a944310b478af8214920639524b19c50a19e6c044c5a ;;
  macos) archive="flutter_macos_arm64_${version}-stable.zip"; digest=6545b85938745dc5070e9faf2adf70233c1811009d87fe6d27bfcda5a04b7698 ;;
  *) exit 2 ;;
esac

cd "$RUNNER_TEMP"
curl --fail --silent --show-error --location --retry 3 --output "$archive" \
  "https://storage.googleapis.com/flutter_infra_release/releases/stable/$platform/$archive"
printf '%s  %s\n' "$digest" "$archive" | shasum -a 256 -c
case "$platform" in
  linux) tar -xf "$archive" ;;
  macos) ditto -x -k "$archive" . ;;
esac
rm -- "$archive"
printf '%s\n' "$RUNNER_TEMP/flutter/bin" >> "$GITHUB_PATH"
