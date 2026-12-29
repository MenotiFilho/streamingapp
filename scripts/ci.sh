#!/usr/bin/env bash
# Run `verify` on this machine for a pull request, record it on GitHub, and —
# when it carries the `automerge` label — land the pull request and, if its base
# branch is `main`, publish the release (Windows and Linux) through `scripts/cd.sh`.
#
#   scripts/ci.sh <pr-number>        verify, report, merge + release if labelled
#   scripts/ci.sh <pr-number> --no-merge
#
# GitHub's runners are not used: the suites are the ones `.github/workflows/ci.yml`
# lists, run in the same development image through `.github/scripts/dev-run.sh`.
# The pull request's head is checked out into a throwaway worktree, so whatever
# is uncommitted in the checkout you run this from never reaches the result.
#
# The outcome is posted as a commit status named `verify` on the head commit —
# the same name the workflow's check had — so the pull request shows it. It is
# this machine's word; nothing on GitHub re-runs it (docs/agents/ci.md).
set -euo pipefail

pr="${1:?usage: scripts/ci.sh <pr-number> [--no-merge]}"
merge=true
if [[ "${2:-}" == "--no-merge" ]]; then
  merge=false
fi

root="$(git rev-parse --show-toplevel)"
repo="$(gh repo view --json nameWithOwner --jq .nameWithOwner)"
image="streamingapp-dev:ci"
android_image="streamingapp-android:ci"

read -r head_ref head_sha base_ref state labels < <(
  gh pr view "$pr" --json headRefName,headRefOid,baseRefName,state,labels \
    --jq '[.headRefName, .headRefOid, .baseRefName, .state, ([.labels[].name] | join(",") | if . == "" then "-" else . end)] | @tsv'
)

if [[ "$state" != "OPEN" ]]; then
  echo "PR #$pr is $state; nothing to verify." >&2
  exit 1
fi

status() {
  gh api --method POST "repos/$repo/statuses/$head_sha" \
    -f state="$1" -f context=verify -f description="$2" --silent
}

# Fetched over HTTPS with gh's own credential rather than through `origin`,
# whose SSH URL needs a loaded key and an agent that does not always answer. The
# refspecs write the same `origin/*` refs a plain fetch would, so everything
# below reads them unchanged; nothing in the git config is touched.
git -C "$root" -c credential.helper= -c 'credential.helper=!gh auth git-credential' \
  fetch --quiet --no-tags "https://github.com/$repo.git" \
  "+refs/heads/${base_ref}:refs/remotes/origin/${base_ref}" \
  "+refs/heads/${head_ref}:refs/remotes/origin/${head_ref}"
if [[ "$(git -C "$root" rev-parse "origin/$head_ref")" != "$head_sha" ]]; then
  echo "origin/$head_ref is not the PR's head $head_sha; fetch again." >&2
  exit 1
fi

# A branch that is behind its base was verified against a tree that will not be
# the one landing; docs/agents/ci.md asks for it to be current first.
if ! git -C "$root" merge-base --is-ancestor "origin/$base_ref" "$head_sha"; then
  echo "PR #$pr is behind origin/$base_ref: merge it into the branch and push." >&2
  exit 1
fi

work="$(git -C "$root" rev-parse --git-common-dir)/ci-worktree"
work="$(cd "$(dirname "$work")" && pwd)/$(basename "$work")"
git -C "$root" worktree remove --force "$work" 2>/dev/null || rm -rf "$work"
git -C "$root" worktree prune
git -C "$root" worktree add --quiet --detach "$work" "$head_sha"

# The pnpm store is a named volume, like the cargo and node_modules ones
# dev-run.sh already keeps, so a second run does not download every package again.
run_in() {
  local in="$1"
  shift
  GITHUB_WORKSPACE="$work" IMAGE="$in" CI_PNPM_STORE=streamingapp-pnpm-store \
    "$root/.github/scripts/dev-run.sh" "$@"
}

run() {
  run_in "$image" "$@"
}

cleanup() {
  # The container writes as root into the bind mount; hand those files back
  # before the worktree is removed. The named volumes are left as they are.
  if [[ -d "$work" ]]; then
    run sh -c "find /app -path /app/target -prune -o -path /app/node_modules -prune \
      -o -user 0 -exec chown $(id -u):$(id -g) {} +" >/dev/null 2>&1 || true
    git -C "$root" worktree remove --force "$work" 2>/dev/null || true
  fi
}
trap cleanup EXIT

fail() {
  status failure "$1 failed on the owner's machine" || true
  echo "verify: $1 failed." >&2
  exit 1
}

step() {
  local name="$1"
  shift
  echo "==> $name"
  "$@" || fail "$name"
}

# The same docs-only rule as the workflow: every changed path ends in `.md` or
# lives under `docs/`, and renames count as a deletion plus an addition.
code=false
while IFS= read -r file; do
  case "$file" in
    *.md | docs/*) ;;
    *)
      code=true
      break
      ;;
  esac
done < <(git -C "$work" diff --no-renames --name-only "origin/$base_ref...$head_sha")

# Android is built only when the change touches what it uses.
# Not a pipe: the rule stops reading at its first yes, which would fail one.
android=false
if "$root/.github/scripts/android-scope.sh" \
    < <(git -C "$work" diff --no-renames --name-only "origin/$base_ref...$head_sha"); then
  android=true
fi

status pending "running on the owner's machine"

# On every pull request, documents alone included. This runs on the host, so it
# is the copy in the checkout ci.sh is run from, never one from the pull
# request's tree.
step "Check the ADR index" "$root/.github/scripts/adr-index.sh" "$work/docs/adr"

if [[ "$code" == true ]]; then
  step "Build the development image" \
    docker build --quiet -t "$image" -f "$work/docker/dev.Dockerfile" "$work"
  step "Install the window's dependencies" run pnpm install --frozen-lockfile --store-dir=/pnpm-store
  step "Check the release rules" run .github/scripts/release-lib.test.sh
  step "Check the ADR index rules" run .github/scripts/adr-index.test.sh
  step "Typecheck the window" run pnpm typecheck
  step "Build the window" run pnpm build
  step "Build the Remote" run pnpm build:remote
  echo "==> Check the committed Remote artifact is current"
  stale="$(git -C "$work" status --porcelain -- crates/host-wire/remote)"
  if [[ -n "$stale" ]]; then
    printf '%s\n' "$stale"
    fail "the committed Remote artifact check (run pnpm build:remote and commit it)"
  fi
  step "Check the Remote stays out of the window's bundle" test ! -e "$work/dist/remote.html"
  step "Test the window" run pnpm test
  step "Check Rust formatting" run cargo fmt --check
  step "Clippy" run cargo clippy --all-targets -- -D warnings
  step "Test the Rust workspace" run cargo test --workspace --no-fail-fast
  # The Torrent engine is a Go module of its own (ADR-0042 §1), outside the cargo
  # workspace and the window's packages; `-C` keeps each step one command.
  step "Vet the Torrent engine" run go -C crates/host-torrent/engine vet ./...
  step "Test the Torrent engine" run go -C crates/host-torrent/engine test ./...
  if [[ "$android" == true ]]; then
    # The image's layers stay on this machine, so only a change to it
    # downloads the SDK and the NDK again.
    step "Build the Android image" \
      docker build --quiet -t "$android_image" -f "$work/docker/android.Dockerfile" "$work/docker"
    step "Check the Android scope rule" run_in "$android_image" .github/scripts/android-scope.test.sh
    step "Build the Host for Android" run_in "$android_image" scripts/android/build.sh
    # After the Host, whose libraries the app packs.
    if compgen -G "$work/android/settings.gradle*" >/dev/null; then
      step "Test and build the Android app" run_in "$android_image" \
        gradle -p android --no-daemon --build-cache testDebugUnitTest assembleDebug
    fi
  fi
else
  echo "Docs only: the suites are skipped."
fi

status success "passed on the owner's machine"
echo "verify: passed for $head_sha."

if [[ "$merge" == true && ",$labels," == *",automerge,"* ]]; then
  gh pr merge "$pr" --merge --match-head-commit "$head_sha"
  if [[ "$code" == true && "$base_ref" == "main" ]]; then
    released=0
    "$root/scripts/cd.sh" "origin/$base_ref" || released=$?
    # 3: published, without the Android APKs, and `cd.sh` has said so.
    if [[ "$released" == 3 ]]; then
      echo "ci: PR #$pr merged and released, without the Android APKs." >&2
      exit 3
    elif [[ "$released" != 0 ]]; then
      echo "ci: PR #$pr merged, but the release build failed; re-run 'scripts/cd.sh' to publish it." >&2
      exit 1
    fi
  elif [[ "$code" == true ]]; then
    echo "Base branch is '$base_ref' (not main): skipping release build."
  else
    echo "Docs only: skipping release build."
  fi
elif [[ "$merge" == true ]]; then
  echo "PR #$pr has no automerge label; not merging."
fi
