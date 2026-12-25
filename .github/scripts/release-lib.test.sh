#!/usr/bin/env bash
# What `scripts/release-lib.sh` decides about a release.
set -u
# shellcheck source=scripts/release-lib.sh
source "$(dirname "$0")/../../scripts/release-lib.sh"
failed=0

is() {
  if [[ "$2" != "$3" ]]; then
    printf 'release-lib: %s: wanted "%s", got "%s"\n' "$1" "$2" "$3" >&2
    failed=1
  fi
}

has() {
  if [[ "$3" != *"$2"* ]]; then
    printf 'release-lib: %s: no "%s" in "%s"\n' "$1" "$2" "$3" >&2
    failed=1
  fi
}

lacks() {
  if [[ "$3" == *"$2"* ]]; then
    printf 'release-lib: %s: unwanted "%s" in "%s"\n' "$1" "$2" "$3" >&2
    failed=1
  fi
}

# The version code is the commit count, which grows even when the minor moves.
is "code" 1054 "$(version_code 0.1.1054)"
is "code after a new minor" 1060 "$(version_code 0.2.1060)"
for bad in 0.1 0.1.x 0.1.0 0.1.1054-rc1 ""; do
  version_code "$bad" >/dev/null 2>&1 && is "code of '$bad'" refused accepted
done

is "signing dir" /home/u/.config/streamingapp/android-signing \
  "$(HOME=/home/u XDG_CONFIG_HOME='' STREAMINGAPP_ANDROID_SIGNING_DIR='' signing_dir)"
is "signing dir, XDG" /c/streamingapp/android-signing \
  "$(XDG_CONFIG_HOME=/c STREAMINGAPP_ANDROID_SIGNING_DIR='' signing_dir)"
is "signing dir, chosen" /k "$(STREAMINGAPP_ANDROID_SIGNING_DIR=/k signing_dir)"

desktop="streamingapp_0.1.9_x64-setup.exe streamingapp_0.1.9_x86_64.flatpak"
apks="streamingapp_0.1.9_armeabi-v7a.apk streamingapp_0.1.9_arm64-v8a.apk"
is "assets with APKs" "$desktop $apks" "$(release_assets 0.1.9 built | xargs)"
is "assets, Android failed" "$desktop" "$(release_assets 0.1.9 failed | xargs)"
is "assets, no key" "$desktop" "$(release_assets 0.1.9 skipped | xargs)"

notes="$(release_notes 0.1.9 true skipped o/r)"
has "notes" streamingapp_0.1.9_x64-setup.exe "$notes"
has "notes" streamingapp_0.1.9_x86_64.flatpak "$notes"
lacks "notes, no key" apk "$notes"
lacks "notes, no key" Android "$notes"
lacks "notes on WSL" cross-compiled "$notes"
has "notes on Linux" cross-compiled "$(release_notes 0.1.9 false skipped o/r)"
notes="$(release_notes 0.1.9 true built o/r)"
has "notes with APKs" streamingapp_0.1.9_armeabi-v7a.apk "$notes"
has "notes with APKs" streamingapp_0.1.9_arm64-v8a.apk "$notes"
has "notes with APKs" "https://github.com/o/r#on-a-tv" "$notes"
notes="$(release_notes 0.1.9 true failed o/r)"
has "notes, Android failed" "no Android APKs" "$notes"
lacks "notes, Android failed" .apk "$notes"

# What a built APK is held to: its ABI and libraries, version, and signer.
badging="package: name='dev.streamingapp.tv' versionCode='9' versionName='0.1.9'
sdkVersion:'25'"
libs="lib/armeabi-v7a/libhost_android.so
lib/armeabi-v7a/libstreamingapp_torrent.so
lib/armeabi-v7a/libffmpegJNI.so"
check() { apk_problems armeabi-v7a 0.1.9 "$1" "$2" "${3-ab12}" "${4-ab12}"; }
is "a good APK" "" "$(check "$badging" "$libs")"
check "$badging" "$libs" >/dev/null || is "a good APK passes" 0 1
check "$badging" "" >/dev/null && is "a bad APK fails" 1 0
has "a stray ABI" "lib/arm64-v8a/libffmpegJNI.so" \
  "$(check "$badging" "$libs
lib/arm64-v8a/libffmpegJNI.so")"
has "a missing library" "libhost_android.so" "$(check "$badging" "${libs#*$'\n'}")"
has "debuggable" debuggable "$(check "$badging
application-debuggable" "$libs")"
has "an old code" versionCode "$(check "${badging/Code=\'9\'/Code=\'1\'}" "$libs")"
has "an old name" versionName "$(check "${badging/0.1.9/0.1.0}" "$libs")"
has "another key" signer "$(check "$badging" "$libs" ab12 cd34)"
has "no signer" signer "$(check "$badging" "$libs" "" "")"

exit "$failed"
