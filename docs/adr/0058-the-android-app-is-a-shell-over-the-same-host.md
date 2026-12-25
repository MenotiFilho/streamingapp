# The Android app is a shell over the same Host

Decision date: 2026-12-24 (map [#544](https://github.com/MenotiFilho/streamingapp/issues/544)).
**Confirmed on a 1 GB Fire TV Stick on 2026-12-25**
([what was measured](../research/android-tv-on-a-stick.md)).

## 1. A Kotlin app over JNI

`android/` is a Kotlin app; `crates/host-android` is the bridge. What crosses it
is what crosses the other bridges: Action envelopes in, Responses and Snapshots
out, as JSON, plus the `Player` seam. The workspace forbids `unsafe_code`; this
crate denies it and allows it in one module, as `src-tauri` does.

Receiver mode is native views. Full mode is the window's client in a WebView above
the video's surface, over its own `HostLink`: one more way to reach the Host, not
a second client.

## 2. What both shells need leaves `src-tauri`

The sampling clock, the background queue, sync and the wire's start-up live in the
Tauri shell today. They move to a crate both shells use, so that neither has a
copy. The desktop's behaviour does not change.

## 3. Limits that fit the device

The Stream buffer's default is 512 MB, half the memory of a 1 GB stick, and the
Torrent cache's is 2 GB, of 8 GB of storage. The shell tells the Host what the
device can take, which sets both the default and the ceiling:

| Memory | Stream buffer | Torrent cache |
| --- | --- | --- |
| under 2 GB | 64 MB | 256 MB |
| 2 GB or more | 128 MB | 512 MB |

These are starting values, to be settled by measuring. Titles are not read ahead
while something plays on such a device.

## 4. What it supports and how it is given out

From Android 7.1 (API 25), on `armeabi-v7a` and `arm64-v8a`. Every Fire OS stick is
32-bit. Nothing depends on Google's services. Vega OS runs no APK and is out.

APKs are built and signed by `scripts/cd.sh` and published in GitHub Releases
beside the other installers.

## 5. The Torrent engine

It is the same Go program, started by the Host on the first torrent. Android runs
a second program only from inside the APK, so it ships as a native library file.
Go links 32-bit Android only through the Android NDK, and on every architecture
only the system's resolver knows the DNS servers, for Android has no
`/etc/resolv.conf`. So the Android builds are not `CGO_ENABLED=0`; this amends
[ADR-0042](0042-the-torrent-engine-is-a-bundled-go-program-the-host-starts.md) §1.

## Rejected, with reasons

- **Tauri's Android target.** It is a WebView app first, and Receiver mode must
  have none.
- **Full mode in Compose for TV.** A second implementation of every screen, to be
  kept equal to the window's by hand. Home was slow on the stick, but for drawing
  itself whole at each focus move, which #573 mends in the window, for every Host.
- **Google Play or the Amazon Appstore.** Neither is needed to install it. It can
  be decided later.

## Consequences

- An Android build image, apart from the everyday one, holds the SDK and the NDK.
- No CI run plays video on a TV. A by-hand checklist over ADB does, as
  `scripts/windows/verify.ps1` does for Windows.
- Google's developer verification does not yet reach an APK sideloaded on a TV and
  widens in 2027. The app is registered before that.
