#!/usr/bin/env bash
# Build Media3's FFmpeg audio extension into /opt/media3-ffmpeg (ADR-0057 §1):
# DTS and TrueHD alone, under the LGPL. Run by docker/android.Dockerfile.
#
#   java/                        the extension's Java sources
#   jniLibs/<abi>/libffmpegJNI.so
#   licenses/                    what the LGPL asks the APK to carry
set -euo pipefail

# Media3's README asks for FFmpeg's 6.0 branch. The checksum is of the release
# tarball, checked against the signature of FFmpeg's release key
# (FCF9 86EA 15E6 E293 A564 4F10 B432 2F04 D676 58D8) when it was pinned.
ffmpeg_version=6.0.1
ffmpeg_sha256=9b16b8731d78e596b4be0d720428ca42df642bb2d78342881ff7f5bc29fc9623
ffmpeg_url="https://ffmpeg.org/releases/ffmpeg-$ffmpeg_version.tar.xz"
media3_version=1.11.2
media3_commit=c2ad13e8f34b72c4b4bf63bfa0af811e0f129e14
media3_url=https://github.com/androidx/media.git

decoders=(dca truehd mlp)
# Android 7.1, the oldest the app supports.
api=25
# The machine that builds this is in use.
jobs=4
out=/opt/media3-ffmpeg
tools="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"

fail() {
  echo "media3-ffmpeg: $*" >&2
  exit 1
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

curl -fsSL -o "$work/ffmpeg.tar.xz" "$ffmpeg_url"
echo "$ffmpeg_sha256  $work/ffmpeg.tar.xz" | sha256sum -c -
mkdir "$work/ffmpeg"
tar -xJf "$work/ffmpeg.tar.xz" -C "$work/ffmpeg" --strip-components=1

git init -q "$work/media3"
git -C "$work/media3" sparse-checkout set libraries/decoder_ffmpeg
git -C "$work/media3" fetch -q --depth 1 --filter=blob:none "$media3_url" "$media3_commit"
git -C "$work/media3" checkout -q FETCH_HEAD
[[ "$(git -C "$work/media3" rev-parse HEAD)" == "$media3_commit" ]] || fail "Media3 is not at $media3_commit"
extension="$work/media3/libraries/decoder_ffmpeg/src/main"

mkdir -p "$out/java/androidx/media3/decoder/ffmpeg" "$out/licenses"
cp "$extension"/java/androidx/media3/decoder/ffmpeg/*.java "$out/java/androidx/media3/decoder/ffmpeg/"

# The methods Java declares native. 1.11.2 exports no `Java_…` function for
# them: `JNI_OnLoad` registers each by name, so that is what a library is held to.
natives=()
for source in "$out"/java/androidx/media3/decoder/ffmpeg/*.java; do
  while read -r method; do
    natives+=("$method")
  done < <(tr '\n' ' ' <"$source" | grep -oE '\bnative +[A-Za-z0-9_.]+(\[\])* +[A-Za-z0-9]+ *\(' | sed -E 's/ *\($//; s/.* //')
done
((${#natives[@]})) || fail "found no native method in the extension's Java"

# Media3's build_ffmpeg.sh, for these decoders.
common=(
  --target-os=android --enable-static --disable-shared --disable-doc --disable-programs
  --disable-everything --disable-avdevice --disable-avformat --disable-swscale
  --disable-postproc --disable-avfilter --disable-symver --enable-swresample
  --disable-v4l2-m2m --disable-vulkan
)
for decoder in "${decoders[@]}"; do
  common+=("--enable-decoder=$decoder")
done

configure_lines=""
for abi in armeabi-v7a arm64-v8a x86; do
  case "$abi" in
    armeabi-v7a)
      target=armv7a-linux-androideabi
      arch=(--arch=arm --cpu=armv7-a "--extra-cflags=-march=armv7-a -mfloat-abi=softfp"
        --extra-ldflags=-Wl,--fix-cortex-a8)
      ;;
    arm64-v8a)
      target=aarch64-linux-android
      arch=(--arch=aarch64 --cpu=armv8-a)
      ;;
    # Only the emulator runs this one, whose Android TV is 32-bit: no assembly,
    # so no assembler to install.
    x86)
      target=i686-linux-android
      arch=(--arch=x86 --cpu=i686 --disable-asm)
      ;;
  esac
  clang="$tools/$target$api-clang"
  build="$work/$abi"
  args=(
    "${arch[@]}" "--cross-prefix=$tools/llvm-" "--cc=$clang" "--ld=$clang"
    "${common[@]}"
  )
  configure_lines+="$abi: ./configure$(printf ' %q' "${args[@]}")"$'\n'

  echo "==> $abi"
  mkdir "$build"
  (
    cd "$build"
    "$work/ffmpeg/configure" "--prefix=$build/installed" "${args[@]}" >configure.out ||
      { tail -n 30 configure.out ffbuild/config.log; exit 1; }
    grep -qx 'License: LGPL version 2.1 or later' configure.out ||
      fail "FFmpeg's configure does not say LGPL: $(grep '^License' configure.out)"
    make -j"$jobs" >make.out 2>&1 && make install-libs install-headers >>make.out 2>&1 ||
      { tail -n 30 make.out; exit 1; }
  )

  so="$out/jniLibs/$abi/libffmpegJNI.so"
  mkdir -p "$(dirname "$so")"
  libs="$build/installed/lib"
  "$clang++" -std=c++17 -O2 -fPIC -shared -static-libstdc++ \
    -fvisibility=hidden -fvisibility-inlines-hidden \
    -I"$build/installed/include" -o "$so" "$extension/jni/ffmpeg_jni.cc" \
    "$libs/libswresample.a" "$libs/libavcodec.a" "$libs/libavutil.a" \
    -llog -landroid -lm -Wl,-Bsymbolic -Wl,--no-undefined -Wl,-z,max-page-size=16384

  # Asked before stripping: the decoders are not exported, and FFmpeg's table of
  # codec names would answer for any of them.
  held="$("$tools/llvm-nm" --defined-only "$so" | grep -oE ' ff_[a-z0-9_]+_decoder$' | sed 's/^ ff_//; s/_decoder$//' | sort | xargs)"
  wanted="$(printf '%s\n' "${decoders[@]}" | sort | xargs)"
  [[ "$held" == "$wanted" ]] || fail "$abi holds the decoders '$held', not '$wanted'"

  "$tools/llvm-strip" "$so"
  exported="$("$tools/llvm-nm" -D --defined-only "$so" | awk '{print $3}')"
  grep -qx JNI_OnLoad <<<"$exported" || fail "$abi does not export JNI_OnLoad"
  names="$("$tools/llvm-strings" "$so")"
  for native in "${natives[@]}"; do
    grep -qx "$native" <<<"$names" || fail "$abi does not register $native"
  done
  echo "$abi: decoders $held; JNI_OnLoad and ${#natives[@]} native methods"
done

cp "$work/ffmpeg/COPYING.LGPLv2.1" "$out/licenses/"
cp "$work/media3/LICENSE" "$out/licenses/LICENSE.media3"
cat >"$out/licenses/NOTICE" <<NOTICE
libffmpegJNI.so is FFmpeg, linked into the JNI wrapper of AndroidX Media3's
FFmpeg decoder extension.

FFmpeg $ffmpeg_version, unmodified, under the GNU Lesser General Public License,
version 2.1 or later (COPYING.LGPLv2.1). Its source:
$ffmpeg_url
SHA-256 $ffmpeg_sha256

AndroidX Media3 $media3_version, libraries/decoder_ffmpeg, unmodified, under the
Apache License 2.0 (LICENSE.media3). Its source:
$media3_url, commit $media3_commit

The only decoders built are ${decoders[*]}. Built with the Android NDK
$(basename "$ANDROID_NDK_HOME") at API $api; the whole recipe is docker/media3-ffmpeg.sh in
https://github.com/MenotiFilho/streamingapp
FFmpeg was configured with:

$configure_lines
NOTICE
