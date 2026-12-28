#!/usr/bin/env bash
# What `android-scope.sh` says of the paths a pull request may touch.
set -u
rule="$(dirname "$0")/android-scope.sh"
failed=0

expect() {
  local wanted="$1" answer=no
  shift
  printf '%s\n' "$@" | bash "$rule" && answer=yes
  if [[ "$answer" != "$wanted" ]]; then
    echo "android-scope: wanted $wanted for $*, answered $answer" >&2
    failed=1
  fi
}

expect yes crates/host-core/src/lib.rs
expect yes crates/host-addon/Cargo.toml
expect yes crates/host-wire/remote/remote.html
expect yes crates/host-android/src/lib.rs
expect yes Cargo.toml
expect yes Cargo.lock
expect yes docker/android.Dockerfile
expect yes docker/media3-ffmpeg.sh
expect yes android/settings.gradle.kts
expect yes android/app/src/main/java/dev/streamingapp/tv/HostBridge.kt
expect yes scripts/android/build.sh
expect yes .github/scripts/android-scope.sh
expect yes scripts/ci.sh
expect yes src/window/App.tsx crates/host-secret/src/lib.rs
# The window's client is packed into the APK (ADR-0058 §1).
expect yes src/window/main.tsx
expect yes src/core/wire.ts
expect yes src/kit/base.css
expect yes public/fonts/figtree-latin-wght-normal.woff2
expect yes index.html
expect yes package.json
expect yes pnpm-lock.yaml
expect yes tsconfig.json
expect yes vite.config.ts

expect no README.md docs/agents/ci.md crates/host-torrent/engine/THIRD-PARTY.md
expect no src/remote/RemoteApp.tsx remote.html vite.remote.config.ts
expect no src-tauri/src/main.rs crates/host-mpv/src/lib.rs
expect no scripts/windows/build.ps1 docker/flatpak.Dockerfile
expect no scripts/release-lib.sh scripts/cd.sh
expect no .github/scripts/adr-index.sh .github/scripts/adr-index.test.sh

exit "$failed"
