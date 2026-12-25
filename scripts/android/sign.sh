#!/usr/bin/env bash
# Sign the APKs of `release.sh` with the release key and check each one. Runs
# inside the Android image, with the key's directory mounted read-only.
#
#   scripts/android/sign.sh <version> <directory of the APKs> [key directory]
set -euo pipefail

version="${1:?usage: sign.sh <version> <apks> [key directory]}"
apks="${2:?usage: sign.sh <version> <apks> [key directory]}"
key="${3:-/signing}"
# shellcheck source=scripts/release-lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/../release-lib.sh"

tools="$(printf '%s\n' "${ANDROID_HOME:?run this in the Android image}"/build-tools/* | sort -V | tail -n 1)"
# The password goes by file, so it is in no process list and no log.
certificate="$(keytool -exportcert -keystore "$key/release.p12" -storepass:file "$key/password" \
  -alias streamingapp | sha256sum | cut -d' ' -f1)"

for abi in "${release_abis[@]}"; do
  apk="$apks/$(apk_name "$version" "$abi")"
  # Takes the place of the signature Gradle gave it.
  "$tools/apksigner" sign --ks "$key/release.p12" --ks-key-alias streamingapp \
    --ks-pass "file:$key/password" --v4-signing-enabled false "$apk"
  # Signing leaves it readable by its writer alone, which in CI's image is root.
  chmod 644 "$apk"
  signers="$("$tools/apksigner" verify --print-certs "$apk")"
  signer="$(sed -n 's/.*certificate SHA-256 digest: //p' <<<"$signers" | sort -u)"
  badging="$("$tools/aapt2" dump badging "$apk")"
  entries="$(unzip -Z1 "$apk" | grep '^lib/' || true)"
  if ! problems="$(apk_problems "$abi" "$version" "$badging" "$entries" "$certificate" "$signer")"; then
    echo "$(basename "$apk") is not fit to publish:" >&2
    echo "$problems" >&2
    exit 1
  fi
  echo "$(basename "$apk"): signed with the release key, $abi only, $(version_code "$version")."
done
