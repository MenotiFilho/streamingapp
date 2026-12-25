#!/usr/bin/env bash
# Build the Host's crates that the Android app uses, for both architectures it
# supports (ADR-0058 §4). Runs inside the image of docker/android.Dockerfile,
# with the repository at /app.
set -euo pipefail

# Android 7.1, the oldest the app supports.
api=25
# The app's own crates join this list as they arrive.
crates=(host-core host-addon host-sqlite host-wire host-secret host-torrent host-shell)

: "${ANDROID_NDK_HOME:?run this in the image of docker/android.Dockerfile}"
bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"

packages=()
for crate in "${crates[@]}"; do
  packages+=(-p "$crate")
done

for target in armv7-linux-androideabi aarch64-linux-android; do
  # The NDK names the 32-bit compiler `armv7a`, where Rust says `armv7`.
  clang="$bin/${target/armv7-/armv7a-}${api}-clang"
  under="${target//-/_}"
  upper="${under^^}"
  echo "==> $target"
  env "CC_$under=$clang" "AR_$under=$bin/llvm-ar" \
    "CARGO_TARGET_${upper}_LINKER=$clang" \
    "CARGO_TARGET_${upper}_RUSTFLAGS=-Dwarnings" \
    cargo build --locked --target "$target" "${packages[@]}"
done
