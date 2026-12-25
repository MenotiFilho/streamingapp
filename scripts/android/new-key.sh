#!/usr/bin/env bash
# Write a new signing key and its random password into a directory. Runs inside
# the Android image; `make-signing-key.sh` is what a person runs.
#
#   scripts/android/new-key.sh <directory>
set -euo pipefail
umask 077

dir="${1:?usage: new-key.sh <directory>}"
if [[ -e "$dir/release.p12" || -e "$dir/password" ]]; then
  echo "new-key: there is already a key in $dir; it is not overwritten." >&2
  exit 1
fi
trap 'rm -f "$dir/release.p12" "$dir/password"' ERR

# Never printed, and handed to keytool as a file.
head -c 32 /dev/urandom | base64 | tr -d '\n' >"$dir/password"
keytool -genkeypair -keystore "$dir/release.p12" -storetype PKCS12 \
  -storepass:file "$dir/password" -alias streamingapp \
  -keyalg RSA -keysize 4096 -validity 36500 -dname "CN=streamingapp"
