#!/bin/bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
cd "$PROJECT_DIR/../.."
rust_out="$PROJECT_TEMP_DIR/crabforge-rust"
profile=debug
args=()
if [[ "$CONFIGURATION" != Debug ]]; then
  profile=release
  args+=(--release)
fi

libraries=()
for arch in $ARCHS; do
  case "$arch" in
    arm64) target=aarch64-apple-darwin ;;
    x86_64) target=x86_64-apple-darwin ;;
    *) echo "Unsupported macOS architecture: $arch" >&2; exit 1 ;;
  esac
  cargo build --locked --package crabforge-bridge --target "$target" \
    --target-dir "$rust_out" ${args[@]+"${args[@]}"}
  libraries+=("$rust_out/$target/$profile/libcrabforge_bridge.dylib")
done

install_dir="$TARGET_BUILD_DIR/$FRAMEWORKS_FOLDER_PATH"
mkdir -p "$install_dir"
lipo -create "${libraries[@]}" -output "$install_dir/libcrabforge_bridge.dylib"
if [[ "${CODE_SIGNING_ALLOWED:-NO}" == YES && -n "${EXPANDED_CODE_SIGN_IDENTITY:-}" ]]; then
  codesign --force --sign "$EXPANDED_CODE_SIGN_IDENTITY" "$install_dir/libcrabforge_bridge.dylib"
fi
