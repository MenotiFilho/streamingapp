#!/usr/bin/env bash
# Build the release APKs, one per ABI, not yet signed with the release key
# (`sign.sh` does that, so that Gradle never sees the key). Runs inside the image
# of docker/android.Dockerfile, with the repository at /app, after `pnpm build`:
# the APKs carry the window's client from `dist/`.
#
#   scripts/android/release.sh <version> <out directory>
set -euo pipefail

version="${1:?usage: release.sh <version> <out>}"
out="${2:?usage: release.sh <version> <out>}"
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
# shellcheck source=scripts/release-lib.sh
source scripts/release-lib.sh
code="$(version_code "$version")"

PROFILE=release scripts/android/build.sh
mkdir -p "$out"
for abi in "${release_abis[@]}"; do
  gradle -p android --no-daemon "-Pabis=$abi" "-PversionName=$version" "-PversionCode=$code" \
    assembleRelease
  cp android/app/build/outputs/apk/release/app-release.apk "$out/$(apk_name "$version" "$abi")"
done
