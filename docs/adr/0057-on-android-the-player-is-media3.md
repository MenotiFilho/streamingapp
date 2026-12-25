# On Android the Player is Media3, and a Player says what it can do

Decision date: 2026-12-24 (map [#544](https://github.com/MenotiFilho/streamingapp/issues/544)).
**Confirmed on a 1 GB Fire TV Stick on 2026-12-25**
([what was measured](../research/android-tv-on-a-stick.md)). HDR and two hours of
video in one go are still to be seen.

Amends [ADR-0003](0003-mpv-owns-swapchain-host-owns-window.md),
[ADR-0007](0007-stack-tauri-libmpv-wide-embed.md) and
[ADR-0013](0013-playing-a-stream-the-player-seam.md) for Android alone.

## 1. Media3 draws the picture

ADR-0003 chose mpv, owning its swapchain, because HDR is a hard requirement. On
Android the same requirement leads elsewhere. By mpv's own manual its two paths
with hardware decoding each lose something:

- `vo=mediacodec_embed` draws no subtitles and no OSD;
- `vo=gpu` with `hwdec=mediacodec` reduces 10-bit video to 8.

Media3 (ExoPlayer) decodes in hardware onto a `SurfaceView`, which is the
platform's own path for HDR, and draws the subtitles above it. It is Apache-2.0,
which GPL-3.0 can include.

It sits behind the existing `Player` seam. `Player::observe` must not block, so
the app reports what Media3 is doing and the seam answers from the last report.

| | On Media3 |
| --- | --- |
| Kept | play, seek, audio and subtitle Tracks, speed, volume, external subtitles, subtitle delay, Chapters, Crop, Aspect |
| Gained | matching the TV's refresh rate |
| Lost | Autocrop, the Seek preview |
| May be poorer | heavily styled ASS subtitles; speed, while Dolby goes out undecoded |

### What the device cannot decode

- **DTS and TrueHD** are decoded by Media3's FFmpeg audio extension, built for both
  architectures with only those decoders. It is LGPL, which GPL-3.0 can include, and
  its licence ships in the APK.
- **Video is decoded in hardware or not at all.** Above what the device declares, a
  software decoder plays and stutters, so the Stream fails in words instead.
- **The Host is told only of Tracks that can play**, because it chooses among them.
- **No first frame within a few seconds is a failure**: a decoder can be silent.

## 2. A Player says which controls it has

The Snapshot's playback carries the controls this Player honours. Clients draw
only those. The parity of [ADR-0018](0018-the-remote-is-the-windows-equal.md)
stands: every client offers the same set, which is the Player's. mpv has them all,
so nothing changes on a computer.

An Action for a control the Player lacks is still refused, for a client that asks
anyway.

## Rejected, with reasons

- **mpv on Android.** The losses above, and mpv-android publishes no library to
  depend on: we would keep a build of it.
- **Both, with a setting.** Two Players to test on every device, for a choice an
  owner cannot make from a sofa.
- **Hiding controls by platform in each client.** A client would have to know what
  machine the Host is on, and what its Player does there.

## Consequences

- A capability that depends on mpv is not on every Host. A new `Telling` says, for
  each Player, whether it is honoured.
- The Media3 half is Kotlin, and its tests are Kotlin's.
- The Android build image also builds FFmpeg's audio decoders.
