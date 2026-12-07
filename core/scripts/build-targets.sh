#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
TARGET="${1:-all}"

if [[ "$TARGET" == "android" || "$TARGET" == "all" ]]; then
  for t in aarch64-linux-android armv7-linux-androideabi x86_64-linux-android; do
    rustup target add "$t"
    cargo build --release -p remote-ffi --target "$t"
  done
fi

if [[ "$TARGET" == "ios" || "$TARGET" == "all" ]]; then
  for t in aarch64-apple-ios aarch64-apple-ios-sim; do
    rustup target add "$t"
    cargo build --release -p remote-ffi --target "$t"
  done
  cargo run -p remote-ffi --bin uniffi-bindgen -- generate \
    --library target/aarch64-apple-ios/release/libremote_ffi.a \
    --language swift \
    --out-dir ../ios/Sources/RemoteCore/Generated
fi
