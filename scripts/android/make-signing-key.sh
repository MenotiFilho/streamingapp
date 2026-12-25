#!/usr/bin/env bash
# Make the key the Android APKs are signed with. The owner runs this once, on the
# machine that publishes releases; it refuses to replace a key.
#
#   scripts/android/make-signing-key.sh
#
# The key goes to ~/.config/streamingapp/android-signing/, or to
# STREAMINGAPP_ANDROID_SIGNING_DIR (which `scripts/cd.sh` then needs set too).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=scripts/release-lib.sh
source "$root/scripts/release-lib.sh"

dir="$(realpath -m "$(signing_dir)")"
if [[ "$dir/" == "$root/"* ]]; then
  echo "make-signing-key: $dir is inside the repository; the key must stay out of it." >&2
  exit 1
fi
if [[ -e "$dir/release.p12" || -e "$dir/password" ]]; then
  echo "make-signing-key: there is already a key in $dir; it is not overwritten." >&2
  exit 1
fi
mkdir -p "$dir"
chmod 700 "$dir"

image="streamingapp-android:ci"
docker build --quiet -t "$image" -f "$root/docker/android.Dockerfile" "$root/docker"
docker run --rm --init --user "$(id -u):$(id -g)" -e HOME=/tmp \
  -v "$dir:/signing" -v "$root/scripts/android/new-key.sh:/new-key.sh:ro" \
  "$image" bash /new-key.sh /signing

cat <<DONE

The signing key is made. Back up this folder now, both files, somewhere that is
not this machine:

  $dir

Android installs an update only if it is signed with the same key. Lose it, and
every TV has to uninstall the app, and its data with it, to install a new one.
Anyone who has the folder can sign an update as you, so keep the copy private.
DONE
