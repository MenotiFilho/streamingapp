#!/usr/bin/env bash
# Build the Windows NSIS installer without Windows.
#
#   scripts/linux/windows.sh <version>
#
# Runs inside the image of `docker/windows.Dockerfile`, in a tree whose `dist/`
# and Torrent engine (`crates/host-torrent/build.sh`) are already built, and
# leaves the installer in
# `target/x86_64-pc-windows-msvc/release/bundle/nsis/`. It is the `-Bundle` half of
# `scripts/windows/build.ps1` with the same inputs: the MSVC target, the newest
# libmpv bundle of shinchiro/mpv-winbuild-cmake, and the same files beside the
# program. What it cannot do is open the result: see `scripts/windows/README.md`.
set -euo pipefail

version="${1:?usage: windows.sh <version>}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

libmpv="$root/target/windows-libmpv"
if [[ ! -f "$libmpv/mpv.lib" ]]; then
  echo "--- fetching the newest libmpv bundle"
  rm -rf "$libmpv"
  mkdir -p "$libmpv"
  read -r url digest < <(
    curl -fsSL https://api.github.com/repos/shinchiro/mpv-winbuild-cmake/releases/latest \
      | jq -r '[.assets[] | select(.name | startswith("mpv-dev-x86_64-v3-"))][0]
               | .browser_download_url + " " + (.digest | ltrimstr("sha256:"))'
  )
  curl -fsSL -o "$libmpv/mpv-dev.7z" "$url"
  echo "$digest  $libmpv/mpv-dev.7z" | sha256sum -c -
  7z e -y -o"$libmpv" "$libmpv/mpv-dev.7z" libmpv-2.dll -r >/dev/null
  rm "$libmpv/mpv-dev.7z"

  # The bundle's own import library is MinGW's; the MSVC linker wants its own,
  # made from what the DLL exports.
  {
    printf 'LIBRARY libmpv-2.dll\nEXPORTS\n'
    llvm-readobj --coff-exports "$libmpv/libmpv-2.dll" | sed -n 's/^ *Name: \(mpv_.*\)$/\1/p'
  } >"$libmpv/mpv.def"
  llvm-dlltool -m i386:x86-64 -d "$libmpv/mpv.def" -l "$libmpv/mpv.lib"
fi

override="$root/src-tauri/tauri.bundle.conf.json"
trap 'rm -f "$override"' EXIT
jq -n --arg version "$version" --arg root "$root" '{
  version: $version,
  build: { beforeBuildCommand: "" },
  bundle: { resources: {
    ($root + "/target/windows-libmpv/libmpv-2.dll"): "libmpv-2.dll",
    ($root + "/crates/host-torrent/out/streamingapp-torrent.exe"): "streamingapp-torrent.exe",
    ($root + "/crates/host-torrent/engine/THIRD-PARTY.md"): "THIRD-PARTY.md"
  } }
}' >"$override"

# Kept with the rest of the build, so a run after the first downloads nothing.
export XWIN_CACHE_DIR="$root/target/xwin"
export RUSTFLAGS="-L native=$libmpv"
pnpm tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc \
  --bundles nsis --config "$override"

ls -l target/x86_64-pc-windows-msvc/release/bundle/nsis/*_"${version}"_*-setup.exe
