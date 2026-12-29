# CI and landing a ticket

Ticket work lands through a pull request, and `verify` runs **on the owner's
machine**, not on GitHub's runners. `scripts/ci.sh` runs the same suites
`AGENTS.md` asks for, inside the same `docker/dev.Dockerfile` image the
development container uses. On every pull request, first,
`.github/scripts/adr-index.sh` checks `docs/adr/README.md`: every ADR listed
once, in one of three states, and named by the ADR it changed. It runs on the
host, from the checkout `scripts/ci.sh` is run in, not from the pull request.
With code:

1. `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm build`,
   `pnpm build:remote`, `pnpm test`
   and, before them, `.github/scripts/release-lib.test.sh`, what a release
   decides, and `adr-index.test.sh`, what the index check refuses
2. the committed Remote artifact is current, and stays out of `dist/`
3. `cargo fmt --check`
4. `cargo clippy --all-targets -- -D warnings`
5. `cargo test --workspace --no-fail-fast`
6. `go vet ./...` and `go test ./...` in `crates/host-torrent/engine` — the
   Torrent engine is a Go module of its own, with Go pinned in the image

## Android

A pull request that touches what the Android app uses also builds the Host for
`armeabi-v7a` and `arm64-v8a` at API 25, with `scripts/android/build.sh` in the
image of `docker/android.Dockerfile`. The script also builds the Torrent engine
for each, into `android/app/src/main/jniLibs/<abi>/libstreamingapp_torrent.so`,
with cgo through the NDK (ADR-0058 §5); Go's caches are the `streamingapp-go`
volume the development image uses. `.github/scripts/android-scope.sh` decides,
by naming what Android does *not* use (documents, the desktop shell and its
Player, the Remote's sources, the ADR index check, the other systems'
packaging), so a new crate is
built for Android until someone lists it; `android-scope.test.sh` holds the rule.
The window's sources are the app's too: its built client is packed into the APK.

Once `android/` is there, the same image then runs
`gradle -p android testDebugUnitTest assembleDebug`. Gradle takes the window's
client from `dist/`, which `pnpm build` made earlier in the same worktree (the
Android image has no Node), and builds no APK without it. Gradle's home and Android's
(the debug signing key) are the volumes `streamingapp-gradle` and
`streamingapp-android-home`, so a second run downloads no dependency.

The image holds the SDK, the NDK, Gradle, Media3's FFmpeg audio decoders
(`docker/media3-ffmpeg.sh`, ADR-0057 §1) and Go (the development image's
version, moved together with it), about 1 GB of downloads the first time.
Gradle adds about 150 MB to it (under 20 s to build) and the decoders 3 MB (about
75 s, at four compile jobs). Its layers are kept like the development image's, so
later runs download nothing until the Dockerfile changes. Building it accepts the
Android SDK's licence.

## What it checks out

It checks the pull request's head out into a throwaway worktree, so nothing
uncommitted in your checkout reaches the result, and posts the outcome as a
commit status named `verify` on the head commit.

It needs only `gh` to be logged in: the script fetches the base and the head
over HTTPS with `gh`'s credential, not through `origin`'s SSH URL, so it works
without an SSH key or agent. It writes the same `origin/*` refs a plain fetch
would and changes no git config.

## Why not GitHub's runners

The repository is public, and `verify` runs on this machine by choice: GitHub's
runners have no part in landing a change. `.github/workflows/ci.yml` stays as the
written-down suite and runs only by hand (`workflow_dispatch`); the `Auto-merge`
workflow is gone, its job is the script's.

`main` is protected. GitHub refuses a pull request whose `verify` status is not
green, that is behind `main`, or that has an open conversation, and admins are
not exempt. It takes the status at this machine's word, since nothing on GitHub
re-runs the suites, so **do not push to `main` or merge by hand**: a change lands
only through `scripts/ci.sh`.

If the merge is refused with *the base branch policy prohibits the merge* right
after `verify` passed, GitHub may not have registered the status yet. Run the
script again; never pass `--admin`.

## Docs-only pull requests

When every changed path ends in `.md` or lives under `docs/` (a rename counts as
a deletion plus an addition), the script skips the image and the suites, checks
the ADR index, and posts `verify` green if it passes. Any other change runs the
full list.

## The landing sequence

1. Work in a worktree on a branch, never in the main checkout.
2. Push the branch and open a pull request against `main`.
3. Put the review trail on the pull request as a comment — what the reviews
   found, what changed, and what was deliberately kept.
4. Merge `origin/main` into the branch if it moved, and push. The script refuses
   a branch that is behind its base.
5. Add the `automerge` label: it is the moment a person or agent says the review
   trail is complete.
6. Run `scripts/ci.sh <pr>` from any checkout. It verifies the head, posts
   `verify`, and — only with the label — merges with a merge commit, pinned to
   the head it verified (`--match-head-commit`), then runs `scripts/cd.sh` to
   build and publish the release when the PR touched code.
   `--no-merge` verifies only. Fix a failure on the branch, push, and run it
   again.
7. Fetch, and confirm the merged tree is the one verified:
   `git diff origin/main <branch>` must be empty.

## CD: the release (`scripts/cd.sh`)

Every code-changing pull request that merges through `scripts/ci.sh` continues
into `scripts/cd.sh` on this machine (docs-only merges skip it). It publishes a
Windows NSIS installer, a Linux Flatpak bundle and the Android APKs, and can be run on its own when
a release needs to be published or retried:

```sh
scripts/cd.sh                    # build and publish origin/main
scripts/cd.sh <ref>              # build and publish a specific commit/ref
scripts/cd.sh [ref] --dry-run    # build into ./release-out without publishing
```

What `scripts/cd.sh` does:

1. Computes the release version `0.1.<N>` (and tag `v0.1.<N>`) from the base
   `<major>.<minor>` in `src-tauri/tauri.conf.json` and `git rev-list --count`
   on the target commit, so releases advance automatically without version-bump
   commits. If the tag is already published at that commit, it exits cleanly.
2. Checks the target commit out into a throwaway worktree (`cd-worktree`) and
   builds `dist/` and the Torrent engine, for both systems, inside the
   `streamingapp-dev:ci` container.
3. Builds the unsigned per-user (`currentUser`) NSIS setup
   (`streamingapp_<version>_x64-setup.exe`) with `libmpv-2.dll`, the Torrent
   engine and its licences (`THIRD-PARTY.md`) beside `streamingapp.exe`:
   - **from WSL**, on Windows: the tree is staged under
     `%LOCALAPPDATA%\Temp\streamingapp-cd-…`, wiped on exit, and
     `scripts/windows/build.ps1 -Bundle` compiles it, keeping `libmpv`,
     `cargo-tauri` and `target/` in `%LOCALAPPDATA%\streamingapp-cd-cache`. It
     never touches `streamingapp-verify` or stops a running Host window;
   - **from Linux**, in the container of `docker/windows.Dockerfile`:
     `scripts/linux/windows.sh` cross-compiles for the same MSVC target with
     `cargo-xwin`, which downloads Microsoft's CRT and SDK under their licence.
     Nobody has opened the result on Windows, and the release notes say so.
4. Builds the Host for Linux in the dev container and bundles it with its own
   libmpv into `streamingapp_<version>_x86_64.flatpak`
   (`scripts/linux/flatpak.sh`, `packaging/flatpak/`), in a privileged container,
   because flatpak-builder makes sandboxes itself. The runtime and the compiled
   libmpv stay in named volumes, so only the first run is long.
5. Builds one signed APK for `armeabi-v7a` and one for `arm64-v8a`
   (`streamingapp_<version>_<abi>.apk`, ADR-0058 §4) in the Android image:
   `scripts/android/release.sh` builds them, with the release's version as
   `versionName` and `<N>` as `versionCode`, and `scripts/android/sign.sh`, the
   only container that sees the key, signs them and checks the signer, the ABI
   and its libraries, the version and that they are not debuggable.
6. Writes a `.sha256` beside each file and publishes them all to GitHub Releases
   as the latest release with `--generate-notes`. Nothing is published unless
   both desktop installers were built.

### The APKs' signing key

The owner makes it once, with `scripts/android/make-signing-key.sh`, into
`~/.config/streamingapp/android-signing/` (or
`STREAMINGAPP_ANDROID_SIGNING_DIR`), and backs that folder up: an update installs
only over the same key. With no key there, `cd.sh` says so and publishes without
APKs. If the Android build fails, it publishes the rest, says so in the release's
notes and exits 3; the next release builds the APKs again, for `cd.sh` does not
add files to a published one.

## What this is not

The Windows walkthrough (`scripts/windows/verify.ps1`) is still a by-hand check,
never run in CI or CD, and installers are published unsigned for now.
