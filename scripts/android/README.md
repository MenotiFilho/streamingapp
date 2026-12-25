# The app on a TV, walked by hand

No CI run plays video on a TV. This is the walk that stands in for one before an
APK is released (#566, ADR-0058). It runs over ADB from any machine on the TV's
network. What was measured before is in `docs/research/android-tv-on-a-stick.md`.

- `build.sh`: the Host's crates, the Torrent engine and the libraries, for Android.
- `release.sh`, `sign.sh`: the APKs of a release (`docs/agents/ci.md`).
- `make-signing-key.sh`: the release key, made once by the owner.

## Before

1. Say it to whoever uses the TV: it takes the screen and the sound.
2. On the TV, turn on ADB debugging; `adb connect <TV>` and accept on the screen.
3. Install the **release** APK over the version before it, not over an empty app:
   `adb install -r <file>.apk`. The first signed APK is the exception: over a
   debug-signed app the system refuses it, and that app must be uninstalled.
4. Write down the model, Android's version, the ABI, the memory
   (`adb shell getprop`, `adb shell cat /proc/meminfo`) and what the TV itself
   takes (HDR, Dolby, a sound bar).
5. Keep the log: `adb logcat -c`, then `adb logcat -v time > tv.log` for the
   whole walk.

A test with made-up videos goes in a copy with another `applicationId`, so that it
leaves nothing in the owner's *Continue watching*, nor in their account.

## The walk

Each line is done, failed, or not tried and why. A number says how it was taken.

### Start and pairing

- [ ] The update kept the paired Devices, the Addons and Continue watching
- [ ] First start of an empty app asks for the mode, and suggests Receiver under 2 GB
- [ ] The idle screen shows the TV's name, the code and the QR code; it dims and
      drifts after a minute, and the system's screensaver still starts
- [ ] A phone pairs by the QR code and by the typed code, and is found by mDNS
- [ ] Idle memory: up to 150 MB (`adb shell dumpsys meminfo <package>`)

### Playback, from a Remote

- [ ] 1080p H.264 and HEVC start; a command reaches the screen within 300 ms
- [ ] AC3, E-AC3, AAC, DTS and TrueHD are heard; DTS-HD MA and Atmos where there is
      a receiver to hear them
- [ ] **Mute silences Dolby** sent out undecoded
- [ ] Embedded and Addon subtitles: colour, size, position, delay
- [ ] HDR: the TV enters HDR, and leaves it when the Stream stops
- [ ] The refresh rate follows a video of 25 and of 23.976, where the system offers
      it (`adb shell dumpsys display | grep mActiveModeId`), once per Stream, and what
      was fetched ahead is kept
- [ ] A torrent starts, seeks far ahead, and gives its disk back after Stop and
      after `adb shell am force-stop <package>` and a new start
- [ ] A dead address, and a video the device cannot decode, each say why

### The physical remote

- [ ] OK and Play/Pause hold and resume; Left and Right seek, faster held
- [ ] Up or Down opens audio and subtitles; Back closes it, then asks before leaving
- [ ] An ending counts down to the next episode, which plays; Cancel holds it
- [ ] **Still watching?** is answered from the TV

### Leaving and sleeping

- [ ] HOME, another app and sleep: silent at once, paused, and the Remote says so
- [ ] Coming back finds it paused in the same place, and it plays
- [ ] `am force-stop` one second after HOME, then Resume: the same position
- [ ] After a night asleep the Remote still reaches it. Up to Android 9 a play wakes
      the TV; from Android 10 the Remote says to open the app on the TV
- [ ] HOME while a Stream is still being found: up to Android 9 the app comes back by
      itself when it is. Known; say whether it bothers

### Full mode (#569, #570)

- [ ] Every destination, Settings, sign-in, the Streams picker and the player with
      only the D-pad, OK and Back
- [ ] Changing mode from the TV and from a Remote, and the memory of the WebView
      comes back

### The long run

- [ ] Two hours of 1080p in one go, while a Remote browses: never closes, and under
      0.1% of frames dropped. Sample the memory every 30 s
- [ ] One hour of a torrent larger than the cache
- [ ] The log has no crash and no address:
      `grep -E 'Fatal signal|FATAL EXCEPTION|ANR in|Audioserver died' tv.log`, and
      `grep -E 'https?://' tv.log` on the app's own lines

## Where it is walked

| Device | State |
| --- | --- |
| Fire TV Stick, 3rd Gen (Fire OS 7, 32-bit, 1 GB) | the owner's |
| An Android TV or Google TV, 64-bit, 4K and HDR if it can be had | **none yet** |

What was not tried goes in the release's notes, in those words.
