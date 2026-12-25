# shellcheck shell=bash
# What a release decides, apart from the building: sourced by `scripts/cd.sh` and
# the Android scripts, and held by `.github/scripts/release-lib.test.sh`.

# The ABIs that get an APK each (ADR-0058 §4), and the libraries each must hold.
release_abis=(armeabi-v7a arm64-v8a)
apk_libraries=(libhost_android.so libstreamingapp_torrent.so libffmpegJNI.so)

# Android installs an update only over a lower code. The commit count, last in
# `0.1.<N>`, keeps growing even when the minor moves.
version_code() {
  if [[ ! "$1" =~ ^[0-9]+\.[0-9]+\.([1-9][0-9]*)$ ]]; then
    echo "not a release version: '$1'" >&2
    return 1
  fi
  echo "${BASH_REMATCH[1]}"
}

# Where the APKs' signing key lives: outside the repository.
signing_dir() {
  echo "${STREAMINGAPP_ANDROID_SIGNING_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}/streamingapp/android-signing}"
}

apk_name() {
  echo "streamingapp_$1_$2.apk"
}

# release_assets <version> <built|failed|skipped>, one per line.
release_assets() {
  local abi
  echo "streamingapp_$1_x64-setup.exe"
  echo "streamingapp_$1_x86_64.flatpak"
  if [[ "$2" == built ]]; then
    for abi in "${release_abis[@]}"; do
      apk_name "$1" "$abi"
    done
  fi
}

# release_notes <version> <on WSL: true|false> <built|failed|skipped> <owner/repo>
release_notes() {
  local version="$1" on_wsl="$2" android="$3" repo="$4"
  local bundle="streamingapp_${version}_x86_64.flatpak"
  cat <<NOTES
**Linux**, any distribution with [Flatpak](https://flatpak.org/setup/): download the \`.flatpak\` file and run \`flatpak install --user ./$bundle\`.

**Windows**: download and run \`streamingapp_${version}_x64-setup.exe\`.
NOTES
  if [[ "$android" == built ]]; then
    printf '\n**Fire TV and Android TV**: install `%s` (every Fire TV Stick), or `%s` on a device that only takes 64-bit apps. [How](https://github.com/%s#on-a-tv).\n' \
      "$(apk_name "$version" armeabi-v7a)" "$(apk_name "$version" arm64-v8a)" "$repo"
  fi
  if [[ "$on_wsl" == false ]]; then
    printf '\n> [!NOTE]\n> This Windows installer was cross-compiled on Linux and has not been tried on Windows yet.\n'
  fi
  if [[ "$android" == failed ]]; then
    printf '\n> [!NOTE]\n> This release has no Android APKs: their build failed. An installed app keeps working.\n'
  fi
}

# apk_problems <abi> <version> <`aapt2 dump badging`> <entries under lib/>
#   <the release key's certificate SHA-256> <the APK's signer's>
# Says each way the APK is not the release's, and fails if there is one.
apk_problems() {
  local abi="$1" version="$2" badging="$3" entries="$4" key="$5" signer="$6"
  local code library entry found=()
  code="$(version_code "$version")" || return 1
  [[ "$badging" == *"versionCode='$code'"* ]] || found+=("versionCode is not $code")
  [[ "$badging" == *"versionName='$version'"* ]] || found+=("versionName is not $version")
  [[ "$badging" != *application-debuggable* ]] || found+=("it is debuggable")
  for library in "${apk_libraries[@]}"; do
    grep -qxF "lib/$abi/$library" <<<"$entries" || found+=("lib/$abi/$library is missing")
  done
  while IFS= read -r entry; do
    [[ -z "$entry" || "$entry" == "lib/$abi/"* ]] || found+=("$entry is of another ABI")
  done <<<"$entries"
  [[ -n "$signer" && "$signer" == "$key" ]] || found+=("its signer is not the release key")
  ((${#found[@]} == 0)) && return 0
  printf '%s\n' "${found[@]}"
  return 1
}
