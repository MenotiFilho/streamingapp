# Android TV and Fire OS: what a Host there can count on

**Date of research:** 2026-12-24. **Where:** primary sources (Amazon's device
specifications, the Android and Media3 docs, mpv's manual, Go's source) and this
repo's code. Nothing here was run on a device. `[inference]` marks what follows
from the sources but was not observed.

Scope, set by the owner: Fire OS devices, and Android TV / Google TV sets and
boxes. Vega OS (the Fire TV Sticks from the 4K Select of 2025 on, except the 4K
Plus) is not Android, runs no APK and is out.

## 1. The Fire OS sticks

From Amazon's [device specifications][amz], read per model. **Every one has a
32-bit ABI**, so `armeabi-v7a` is the build that matters most.

| Stick | Model | RAM | Storage | OS (API level) |
|---|---|---|---|---|
| 2nd Gen (2016–2019) | AFTT | 1 GB | 8 GB | Fire OS 5 (22) |
| 4K, 1st Gen (2018) | AFTMM | 1.5 GB | 8 GB | Fire OS 6 (25) |
| Lite (2020), HD (2024) | AFTSS | 1 GB | 8 GB | Fire OS 7 (28) |
| 3rd Gen (2020) | AFTSSS | 1 GB | 8 GB | Fire OS 7 (28) |
| 4K Max, 1st Gen (2021) | AFTKA | 2 GB | 8 GB | Fire OS 7 (28) |
| 4K, 2nd Gen (2023) | AFTKM | 2 GB | 8 GB | Fire OS 8 (30) |
| 4K Max, 2nd Gen (2023) | AFTKRT | 2 GB | 16 GB | Fire OS 8 (30) |
| 4K Plus (2025) | AFTMA08C15 | 2 GB | 8 GB | Fire OS 8 (30) |

A minimum of API 25 covers all but the 2nd Gen, which has no HDR and is on
Android 5.1.

## 2. mpv on Android

mpv's manual gives two ways to draw with hardware decoding, and each gives up
something ([`vo.rst`][vo], [`options.rst`][opt]):

- `vo=mediacodec_embed` hands frames straight to an Android `Surface`. "many of
  mpv's features (subtitle rendering, OSD/OSC, video filters, etc) are not
  available with this driver."
- `vo=gpu` with `hwdec=mediacodec` "forces RGB conversion", and where 10-bit is
  supported "the bit depth of the output will be reduced to 8".

mpv-android has open reports of the same: [native HDR][m874], and [10-bit
hardware decoding broken on the Fire TV Stick 4K Max][m540] (2022, still open).
It ships no library to depend on; its README offers its code "as inspiration".

## 3. Media3 (ExoPlayer)

- Draws to a `SurfaceView`, which its docs prefer for "higher quality HDR video
  output on capable devices" and for power use ([surface][m3s]).
- Reads Matroska, MP4, SubRip and SSA/ASS. Its optional FFmpeg library decodes
  DTS, DTS-HD and TrueHD in software ([formats][m3f]). How much of ASS styling it
  draws was not measured.
- Can match the display's frame rate, and offers tunnelling "on some TVs", to be
  verified per device ([battery][m3b]).
- Apache-2.0, which GPL-3.0 can include.

## 4. The system

- **Screensaver.** Android TV starts Ambient Mode after 10 minutes without use.
  An app may hold it off while video plays and should not otherwise. Come back
  within 30 minutes and the app is restored; later, the Home screen shows
  ([ambient][amb]).
- **Opening itself.** From API 29 an app in the background may not open its
  screen, with exceptions such as `SYSTEM_ALERT_WINDOW` ([starts][bg]). Fire OS 7
  is API 28.
- **Running a second program.** An app that targets API 29 or later cannot
  `execve()` a file in its own writable directory; it must come inside the APK
  ([changes][wx]).
- **Go.** `android/arm64` links without cgo. Every other Android architecture
  must link externally ([`supported.go`][go]), so the 32-bit Torrent engine needs
  the Android NDK, against ADR-0042 §1's `CGO_ENABLED=0`.

## 5. Google's developer verification

From the [FAQ][faq], read on this date:

- Since 2026-09-30 it covers Brazil, but only apps from the participating stores,
  and outside Google Play only phones and tablets. A sideloaded APK on a TV is
  not affected yet.
- It widens in 2027, on certified devices from Android 8. Fire OS devices are not
  Google-certified, so it should not reach them `[inference]`.
- ADB installs stay exempt. A free limited distribution account covers up to 50
  devices ([overview][dv]); a full one costs $25.

## 6. What this repo assumes that a TV breaks

| Fact | Where |
|---|---|
| The Stream buffer defaults to 512 MB, half the RAM of a 1 GB stick | `crates/host-core/src/preferences.rs:600` |
| The Torrent cache defaults to 2000 MB, of 8 GB of storage | `preferences.rs:682` |
| HTTP uses `native-tls`, which on Android means shipping OpenSSL | `Cargo.toml` |
| Sampling, background work, sync and the wire's start-up live in the Tauri shell | `src-tauri/src/main.rs`, `src-tauri/src/wire.rs` |
| The announced name comes from `COMPUTERNAME` | `src-tauri/src/wire.rs` |
| `keyring` has no backend enabled for Android, so `host-secret` does not cover it | `crates/host-secret/Cargo.toml` |

In its favour: `Player`, `TorrentEngine`, `SecretStore` and `Store` are seams, the
SQLite is bundled, and `host-core` holds no thread, network or window.

## 7. Not verified

Memory and smoothness of any of this on a real stick; the WebView version on each
Fire OS and whether the window's client runs in it; Media3's handling of Matroska
chapters and of a subtitle delay; mDNS from a stick.

[amz]: https://developer.amazon.com/docs/device-specs/device-specifications-fire-tv-streaming-media-player.html
[vo]: https://github.com/mpv-player/mpv/blob/master/DOCS/man/vo.rst
[opt]: https://github.com/mpv-player/mpv/blob/master/DOCS/man/options.rst
[m874]: https://github.com/mpv-android/mpv-android/issues/874
[m540]: https://github.com/mpv-android/mpv-android/issues/540
[m3s]: https://developer.android.com/media/media3/ui/surface
[m3f]: https://developer.android.com/media/media3/exoplayer/supported-formats
[m3b]: https://developer.android.com/media/media3/exoplayer/battery-consumption
[amb]: https://developer.android.com/training/tv/playback/ambient-mode
[bg]: https://developer.android.com/guide/components/activities/background-starts
[wx]: https://developer.android.com/about/versions/10/behavior-changes-10
[go]: https://github.com/golang/go/blob/master/src/internal/platform/supported.go
[faq]: https://developer.android.com/developer-verification/guides/faq
[dv]: https://developer.android.com/developer-verification
