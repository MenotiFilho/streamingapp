# A Host on a 1 GB Fire TV Stick: what was measured

**Date:** 2026-12-25. **Where:** the owner's Fire TV Stick, 3rd Gen (AFTSSS): 1 GB
(922 MB seen by Android), 32-bit, Fire OS 7 (Android 9), on a TV without HDR.
**With what:** throwaway code for
[#556](https://github.com/MenotiFilho/streamingapp/issues/556), not merged: the
Host's crates built for `armeabi-v7a`, one Activity with a `SurfaceView`, Media3
1.11.2 behind the `Player` seam, the Remote's page served by the stick, and the
window's client in a WebView. It follows
[`android-tv-facts.md`](android-tv-facts.md), which ran nothing on a device.

## 1. Against the goals

| | Goal | Measured |
| --- | --- | --- |
| Memory, idle in Receiver mode | up to 150 MB | 57–65 MB fresh; 94–119 MB paired, after playing |
| Memory, playing 1080p | — | 122–143 MB |
| 1080p for 2 hours | under 0.1% dropped | **not run.** Over 20 minutes of use by hand, at most 1 frame dropped in each stretch and no growth in memory |
| HDR in 1080p | the TV enters HDR | **not tried**: the TV has none. HEVC Main10 1080p decodes in hardware |
| A Remote's command | up to 300 ms | 87 ms median with a small Snapshot; 278 ms with a large one, on a slower Wi-Fi band |

Memory is Android's PSS (`dumpsys meminfo`). Dropped frames are Media3's own
counter. A command is `set_paused` from a script speaking the Remote's protocol,
timed to its Response, so it includes the Snapshot that comes back.

The app opened in 0.6 s, and the Host was up in 0.2–0.6 s of that.

## 2. The Player

- **1080p** H.264 and HEVC, 8 and 10 bits, decode in hardware.
- **Above 1080p** the stick's decoder refuses (it declares 1920×1088). Media3 then
  fell back to a software decoder, which played with sound and stuttered. A
  fallback that cannot keep up is worse than a refusal that says so.
- **A decoder that never draws is silent**: no error came. A watch of 6 seconds
  without a first frame turned it into a failure in words.
- **Tracks the device cannot decode** must not be told to the Host as if it could:
  it chose one by language and the Stream died.
- **DTS and TrueHD** have no decoder on the stick. Media3's FFmpeg audio extension
  (FFmpeg 6.0, LGPL) plays both, in stereo, at 59% of one core against 40% for
  AC-3, with nothing dropped. It adds about 1 MB. Tried with a DTS core and
  TrueHD 5.1 made for the test; DTS-HD MA and Atmos were not.
- **Dolby Digital goes out undecoded.** Speed then does nothing. Mute reads as
  silent in the system's mixer; nobody listened for it.
- **Subtitle delay** has no setting in Media3. Shifting the time the text renderer
  is given works, exactly, at +3 s and −1 s.
- **Chapters** are read from Matroska. **Crop** and **Aspect** work by laying out
  the surface.
- **Changing audio or subtitles** is immediate.
- **Letting the player go** took over 500 ms on the interface's thread, and Media3
  complained. It should not happen there.
- **A large 1080p remux** stalled every few seconds on 2.4 GHz, which gave about
  20 Mbps, and not on 5 GHz, which gave 32–57 (26 seconds seen). The stick itself
  was 73% idle: the limit was the network.

## 3. The Snapshot's weight

With an account in use, a Snapshot is 89 KB, sent whole with every Response: Watch
progress is 48 KB of it, Continue watching 26 and the Addons 13. Inside the Host a
command takes 6–24 ms. What is left is writing, sending and reading that.

## 4. The system

- **Asleep.** On Fire OS 7 a Remote wakes the TV and plays. After 20 seconds asleep
  the first frame came in 0.9 s; after 10 minutes, with no debugger connected, in
  2.6 s. The app's foreground service kept the Host and its socket alive. A whole
  night was not tried.
- **mDNS.** The stick announces itself and answers a direct question. In the network
  it was tried on, its multicast did not cross from Wi-Fi to a wired computer. The
  QR code and the address stay the way in; mDNS is a convenience.
- **HTTPS** works with `rustls` and the system's certificates.
- **Android's log** holds 256 KB there, about four minutes. The Host's own log file
  is what a report can count on.

## 5. The window's client in the WebView

The stick has WebView 138. The client starts and draws its first words in
0.8–1.2 s. The player over the picture is smooth. The app takes 173–277 MB and the
WebView's renderer 58–91 MB more, and the system's swap reached zero: a 1 GB stick
runs Full mode without room to spare.

**Home was slow, and not for want of a native interface.** The same walk of arrow
keys, from a key to the next painted frame, each version twice after opening the
app again:

| | Median | p90 |
| --- | --- | --- |
| As it is | 1309 / 1120 ms | 1809 / 1653 ms |
| Rows drawn again only when they change; smaller posters | 694 / 667 | 1392 / 1066 |
| + smaller backdrop, cheaper row fade, rows off the screen skipped | 354 / 379 | 1082 / 712 |
| + the shift's variable not inherited | 394 / 370 | 607 / 503 |
| + the hero's shift by a transform, Continue watching kept | 327 / 339 | 617 / 495 |

A trace put most of the time in drawing the whole of Home again at each focus
move. Shadows and transitions cost next to nothing. Android still counted about
70% of frames as late at the end (84% before), and the first key after opening
still took over a second. The work is
[#573](https://github.com/MenotiFilho/streamingapp/issues/573), for the desktop too.

## 6. The refresh rate on Fire OS 7

The stick's display has modes at 23.976, 24, 25, 29.97, 30, 50, 59.94 and 60 Hz
(`dumpsys display`). `Display.getSupportedModes()` gives an app only 60, 59.94 and
50. So a video of 25 gets 50 Hz and one of 23.976 stays at 59.94. Whether the
system's own setting to match the frame rate gives the others was not seen.

Changing the mode takes the audio output away (`AudioTrack` error -32), and Media3
recovers with a seek to the current position. With no back buffer that threw away
30 s already fetched and stood still for 1.75 s; keeping the last keyframe, nothing
is fetched again and it stands still for about 1 s.

## 7. Not verified

Two hours of video in one go; a night asleep; HDR; DTS-HD MA and Atmos; torrents; any Android TV
or Google TV device; any 64-bit one; a stick with 2 GB.
