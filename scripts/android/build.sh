#!/usr/bin/env bash
# Build the Host for the Android app, for the architectures it supports
# (ADR-0058 §4), and put each `libhost_android.so`, and the Torrent engine beside
# it (ADR-0058 §5), where the app packs them from.
# Runs inside the image of docker/android.Dockerfile, with the repository at
# /app.
#
#   TARGETS  the Rust targets, apart from each other by spaces
#            (i686-linux-android is for the emulator, whose Android TV
#            is 32-bit; the image does not hold it, so `rustup target add` first)
#   PROFILE  debug or release
set -euo pipefail

# Android 7.1, the oldest the app supports.
api=25
# The app's own crates join this list as they arrive.
crates=(host-core host-addon host-sqlite host-wire host-secret host-torrent host-shell host-android)
read -ra targets <<<"${TARGETS:-armv7-linux-androideabi aarch64-linux-android}"
profile="${PROFILE:-debug}"

case "$profile" in
  debug) flags=() ;;
  release) flags=(--release) ;;
  *)
    echo "PROFILE is debug or release, not $profile" >&2
    exit 1
    ;;
esac

: "${ANDROID_NDK_HOME:?run this in the image of docker/android.Dockerfile}"
bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
jni=android/app/src/main/jniLibs

packages=()
for crate in "${crates[@]}"; do
  packages+=(-p "$crate")
done

for target in "${targets[@]}"; do
  case "$target" in
    armv7-linux-androideabi) abi=armeabi-v7a goarch=arm ;;
    aarch64-linux-android) abi=arm64-v8a goarch=arm64 ;;
    i686-linux-android) abi=x86 goarch=386 ;;
    *)
      echo "no Android ABI for the target $target" >&2
      exit 1
      ;;
  esac
  # The NDK names the 32-bit compiler `armv7a`, where Rust says `armv7`.
  clang="$bin/${target/armv7-/armv7a-}${api}-clang"
  under="${target//-/_}"
  upper="${under^^}"
  echo "==> $target ($profile)"
  # Pages of 16 KiB, which newer devices load libraries in.
  env "CC_$under=$clang" "AR_$under=$bin/llvm-ar" \
    "CARGO_TARGET_${upper}_LINKER=$clang" \
    "CARGO_TARGET_${upper}_RUSTFLAGS=-Dwarnings -Clink-arg=-Wl,-z,max-page-size=16384" \
    cargo build --locked "${flags[@]}" --target "$target" "${packages[@]}"

  mkdir -p "$jni/$abi"
  "$bin/llvm-strip" --strip-unneeded -o "$jni/$abi/libhost_android.so" \
    "${CARGO_TARGET_DIR:-target}/$target/$profile/libhost_android.so"

  # The Torrent engine: a program, named as a library so that the installer
  # extracts it. cgo through the NDK, which Go needs to link 32-bit Android and,
  # on every architecture, for names to resolve: Android has no /etc/resolv.conf,
  # so only the system's resolver knows the DNS servers. The two tags keep cgo to
  # that, leaving uTP and piece completion as pure Go, as on the desktop
  # (`licenses.sh` lists the modules under the same tags). `-checklinkname=0`
  # is what `wlynxg/anet` asks for on Android: it reaches into `net` to list the
  # interfaces where SELinux refuses Go's own way, and Go refuses to link that.
  echo "==> $target Torrent engine"
  env GOOS=android "GOARCH=$goarch" GOARM=7 CGO_ENABLED=1 "CC=$clang" \
    go -C crates/host-torrent/engine build -trimpath -tags purego_utp,nosqlite \
    -ldflags '-checklinkname=0 -s -w -extldflags=-Wl,-z,max-page-size=16384' \
    -o "$PWD/$jni/$abi/libstreamingapp_torrent.so" .
done
