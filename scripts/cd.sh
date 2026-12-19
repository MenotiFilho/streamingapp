#!/usr/bin/env bash
# Build the Host's installers on this machine for a commit and publish them as a
# GitHub Release: the Windows NSIS installer and the Linux Flatpak bundle.
#
#   scripts/cd.sh                    build and publish origin/main
#   scripts/cd.sh <ref>              build and publish <ref>
#   scripts/cd.sh [ref] --dry-run    build the installers and checksums only,
#                                    into ./release-out
#
# Like `scripts/ci.sh`, this runs on the owner's machine rather than GitHub's
# runners, from a throwaway git worktree, with the toolchains in containers. The
# machine is either WSL or Linux:
#
# - The Flatpak is built the same way on both (`scripts/linux/flatpak.sh`).
# - On WSL the Windows installer is compiled by Windows itself: the tree is staged
#   into a clean temporary directory on the Windows filesystem, wiped on exit, and
#   `scripts/windows/build.ps1` bundles it. `libmpv`, `cargo-tauri` and Cargo's
#   `target/` are kept in `%LOCALAPPDATA%\streamingapp-cd-cache`.
# - On Linux it is cross-compiled in a container (`scripts/linux/windows.sh`), and
#   the release says so: nobody has opened it on Windows yet.
#
# Either way the installer carries `libmpv-2.dll` and the Torrent engine
# (`streamingapp-torrent.exe`) beside `streamingapp.exe`, and every file is
# uploaded with a `.sha256` beside it.
set -euo pipefail

ref="origin/main"
dry_run=false
for arg in "$@"; do
  case "$arg" in
    --dry-run)
      dry_run=true
      ;;
    -*)
      echo "usage: scripts/cd.sh [ref] [--dry-run]" >&2
      exit 1
      ;;
    *)
      ref="$arg"
      ;;
  esac
done

root="$(git rev-parse --show-toplevel)"
repo="$(gh repo view --json nameWithOwner --jq .nameWithOwner)"
image="streamingapp-dev:ci"
powershell="/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe"

on_wsl=false
if [[ -x "$powershell" ]]; then
  on_wsl=true
fi

# Fetch main and all tags over HTTPS with gh's credential so the commit count
# and release tag checks see the current remote state without needing an SSH key.
git -C "$root" -c credential.helper= -c 'credential.helper=!gh auth git-credential' \
  fetch --quiet --tags "https://github.com/$repo.git" \
  "+refs/heads/main:refs/remotes/origin/main"

target_sha="$(git -C "$root" rev-parse "${ref}^{commit}")"
base_version="$(git -C "$root" show "${target_sha}:src-tauri/tauri.conf.json" | sed -n 's/.*"version":[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
major_minor="${base_version%.*}"
commit_count="$(git -C "$root" rev-list --count "$target_sha")"
version="${major_minor}.${commit_count}"
tag="v${version}"

if [[ "$dry_run" == false ]]; then
  if existing_sha="$(gh api "repos/$repo/git/ref/tags/$tag" --jq .object.sha 2>/dev/null)"; then
    if [[ "$existing_sha" == "$target_sha" ]]; then
      echo "cd: release $tag ($target_sha) is already published."
      exit 0
    fi
    echo "cd: tag $tag already points to $existing_sha (expected $target_sha)." >&2
    exit 1
  fi
fi

if [[ "$on_wsl" == true ]]; then
  win_localappdata="$(
    cd /mnt/c && "$powershell" -NoProfile -NonInteractive \
      -Command '[Console]::Write($env:LOCALAPPDATA)' </dev/null | tr -d '\r'
  )"
  if [[ -z "$win_localappdata" ]]; then
    echo "cd: could not resolve Windows %LOCALAPPDATA%." >&2
    exit 1
  fi

  win_cache_win="${win_localappdata}\\streamingapp-cd-cache"
  win_cache_wsl="$(wslpath -u "$win_cache_win")"
  win_stage_win="${win_localappdata}\\Temp\\streamingapp-cd-${target_sha:0:12}-$$"
  win_stage_wsl="$(wslpath -u "$win_stage_win")"
fi

work="$(git -C "$root" rev-parse --git-common-dir)/cd-worktree"
work="$(cd "$(dirname "$work")" && pwd)/$(basename "$work")"
git -C "$root" worktree remove --force "$work" 2>/dev/null || rm -rf "$work"
git -C "$root" worktree prune
git -C "$root" worktree add --quiet --detach "$work" "$target_sha"

run() {
  GITHUB_WORKSPACE="$work" IMAGE="${run_image:-$image}" CI_PNPM_STORE=streamingapp-pnpm-store \
    "$root/.github/scripts/dev-run.sh" "$@"
}

cleanup() {
  if [[ -d "$work" ]]; then
    run sh -c "find /app -path /app/target -prune -o -path /app/node_modules -prune \
      -o -user 0 -exec chown $(id -u):$(id -g) {} +" >/dev/null 2>&1 || true
    git -C "$root" worktree remove --force "$work" 2>/dev/null || true
  fi
  if [[ -n "${win_stage_wsl:-}" && -d "$win_stage_wsl" ]]; then
    rm -rf "$win_stage_wsl" 2>/dev/null || true
  fi
}
trap cleanup EXIT

step() {
  local name="$1"
  shift
  echo "==> $name"
  "$@"
}

echo "cd: building $tag ($target_sha)"

step "Build the development image" \
  docker build --quiet -t "$image" -f "$work/docker/dev.Dockerfile" "$work"
step "Install the window's dependencies" \
  run pnpm install --frozen-lockfile --store-dir=/pnpm-store
step "Build the window" \
  run pnpm build

# The Torrent engine is Go, cross-compiled to Windows here, in the pinned image,
# and staged with its licence notice; Windows has no Go.
step "Build the Torrent engine" \
  run crates/host-torrent/build.sh

# What is published, gathered here: ignored by git, gone with the worktree, and
# never under `dist/`, which is compiled into the program.
release="$work/release-out"
mkdir -p "$release/stage"
installer="$release/streamingapp_${version}_x64-setup.exe"
bundle="$release/streamingapp_${version}_x86_64.flatpak"

windows_on_windows() {
  rm -rf "$win_stage_wsl"
  step "Stage the tree to a clean Windows directory ($win_stage_win)" \
    bash -c "cd \"$work\" && TORRENT_ENGINE_PREBUILT=1 ./scripts/windows/stage.sh \"$win_stage_wsl\""

  step "Build the Windows NSIS installer ($version)" \
    bash -c "cd /mnt/c && \"$powershell\" -NoProfile -NonInteractive -ExecutionPolicy Bypass \
      -File '${win_stage_win}\\scripts\\windows\\build.ps1' \
      -Tree '$win_stage_win' \
      -CacheDir '$win_cache_win' \
      -Bundle \
      -Version '$version' </dev/null"

  cp "$win_cache_wsl/target/release/bundle/nsis/$(basename "$installer")" "$installer"
}

windows_on_linux() {
  step "Build the Windows cross-compilation image" \
    docker build --quiet --build-arg "BASE=$image" -t streamingapp-windows:ci \
    -f "$work/docker/windows.Dockerfile" "$work/docker"
  run_image=streamingapp-windows:ci step "Cross-compile the Windows NSIS installer ($version)" \
    run scripts/linux/windows.sh "$version"
  # `target/` is a named volume, so the file is handed over from inside.
  run cp "target/x86_64-pc-windows-msvc/release/bundle/nsis/$(basename "$installer")" release-out/
}

if [[ "$on_wsl" == true ]]; then
  windows_on_windows
else
  windows_on_linux
fi

step "Build the Host for Linux ($version)" \
  run sh -c "TAURI_CONFIG='{\"version\":\"$version\"}' \
    cargo build --release -p streamingapp --features custom-protocol \
    && cp target/release/streamingapp target/torrent/streamingapp-torrent \
      crates/host-torrent/engine/THIRD-PARTY.md release-out/stage/"
step "Bundle the Flatpak ($version)" \
  "$work/scripts/linux/flatpak.sh" "$release/stage" "$version" "$bundle"

files=()
for file in "$installer" "$bundle"; do
  if [[ ! -s "$file" ]]; then
    echo "cd: $(basename "$file") was not built." >&2
    exit 1
  fi
  (cd "$release" && sha256sum "$(basename "$file")" >"$(basename "$file").sha256")
  echo "cd: $(cat "$file.sha256")"
  files+=("$file" "$file.sha256")
done

if [[ "$dry_run" == true ]]; then
  mkdir -p "$root/release-out"
  cp "${files[@]}" "$root/release-out/"
  echo "cd: --dry-run set; left in $root/release-out, no GitHub Release for $tag."
  exit 0
fi

notes="**Linux**, any distribution with [Flatpak](https://flatpak.org/setup/): download the \`.flatpak\` file and run \`flatpak install --user ./$(basename "$bundle")\`.

**Windows**: download and run \`$(basename "$installer")\`."
if [[ "$on_wsl" == false ]]; then
  notes+="

> [!NOTE]
> This Windows installer was cross-compiled on Linux and has not been tried on Windows yet."
fi

step "Publish GitHub Release $tag" \
  gh release create "$tag" \
    --repo "$repo" \
    --target "$target_sha" \
    --title "$tag" \
    --notes "$notes" \
    --generate-notes \
    --latest \
    "${files[@]}"

git -C "$root" -c credential.helper= -c 'credential.helper=!gh auth git-credential' \
  fetch --quiet --tags "https://github.com/$repo.git"

echo "cd: published $tag for $target_sha."
