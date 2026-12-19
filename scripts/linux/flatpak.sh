#!/usr/bin/env bash
# Bundle the Host as a Flatpak: one file that installs on any distribution.
#
#   scripts/linux/flatpak.sh <stage> <version> <out.flatpak>
#
# <stage> holds the compiled programs, as `scripts/cd.sh` leaves them:
# `streamingapp`, `streamingapp-torrent` and `THIRD-PARTY.md`. Run from the tree
# they were built from. flatpak-builder runs in a container of its own, which is
# privileged because it makes sandboxes itself; the runtimes and the compiled
# player library are kept in named volumes between runs.
set -euo pipefail

stage="$(realpath "${1:?usage: flatpak.sh <stage> <version> <out.flatpak>}")"
version="${2:?usage: flatpak.sh <stage> <version> <out.flatpak>}"
out="$(realpath -m "${3:?usage: flatpak.sh <stage> <version> <out.flatpak>}")"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
image="streamingapp-flatpak"

docker build --quiet -t "$image" -f "$root/docker/flatpak.Dockerfile" "$root/docker"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp "$root/packaging/flatpak/dev.streamingapp.host.yml" "$work/"
mkdir "$work/stage"
cp "$stage/streamingapp" "$stage/streamingapp-torrent" "$stage/THIRD-PARTY.md" "$work/stage/"
cp "$root/packaging/flatpak/dev.streamingapp.host.desktop" \
  "$root/src-tauri/icons/128x128.png" "$root/src-tauri/icons/128x128@2x.png" "$work/stage/"
sed -e "s/@VERSION@/$version/" -e "s/@DATE@/$(date -u +%F)/" \
  "$root/packaging/flatpak/dev.streamingapp.host.metainfo.xml" \
  >"$work/stage/dev.streamingapp.host.metainfo.xml"
mkdir -p "$(dirname "$out")"

docker run --rm --init --privileged \
  -v streamingapp-flatpak:/var/lib/flatpak \
  -v streamingapp-flatpak-builder:/state \
  -v "$work:/work" -v "$(dirname "$out"):/out" -w /work \
  -e OWNER="$(id -u):$(id -g)" -e OUT="/out/$(basename "$out")" \
  "$image" bash -euo pipefail -c '
    trap "chown -R $OWNER /work; [ ! -e $OUT ] || chown $OWNER $OUT" EXIT
    flathub=https://dl.flathub.org/repo/flathub.flatpakrepo
    flatpak remote-add --if-not-exists flathub "$flathub"
    rm -rf /state/repo
    flatpak-builder --force-clean --disable-rofiles-fuse --install-deps-from=flathub \
      --default-branch=stable \
      --state-dir=/state/cache --repo=/state/repo /state/build dev.streamingapp.host.yml
    # The bundle says where its runtime is, so installing it is one command.
    flatpak build-bundle --runtime-repo="$flathub" /state/repo "$OUT" dev.streamingapp.host stable
  '
ls -l "$out"
