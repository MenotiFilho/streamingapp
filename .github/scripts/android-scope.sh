#!/usr/bin/env bash
# Read changed paths, one per line, and succeed when any of them is something the
# Android build uses. `scripts/ci.sh` and the workflow both ask here.
#
# It names what Android does not use, so that a crate nobody listed yet is built
# for Android rather than skipped.
while IFS= read -r file; do
  case "$file" in
    "" | *.md | docs/*) ;;
    # The desktop shell, its Player and picture, and the tool that reads Addons.
    src-tauri/* | crates/host-mpv/* | crates/host-wayland/* | crates/host-live/*) ;;
    # The Remote's sources; its built page, which the Host compiles in, lives
    # under crates/host-wire/. The window's are the app's too (ADR-0058 §1).
    src/remote/* | vite.remote.config.ts | remote.html) ;;
    # The check of the ADR index.
    .github/scripts/adr-index.sh | .github/scripts/adr-index.test.sh) ;;
    # The other systems' packaging.
    packaging/* | scripts/linux/* | scripts/windows/* | scripts/cd.sh | scripts/release-lib.sh) ;;
    docker/windows.Dockerfile | docker/flatpak.Dockerfile) ;;
    *) exit 0 ;;
  esac
done
exit 1
