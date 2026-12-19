# Linux ships as a Flatpak, and either system can build both installers

The Host runs on Linux ([ADR-0046](0046-on-wayland-the-picture-is-a-layer-beneath-the-host.md)),
and people on any distribution should be able to install it.

## Decision

1. **One Flatpak bundle, on the GNOME runtime.** The runtime brings WebKitGTK
   4.1, ffmpeg with its codecs and the graphics drivers at one known version. The
   bundle adds libmpv and what it needs. It is a file on the GitHub Release that
   names Flathub as the source of its runtime.
2. **The Host is compiled in the dev container and packed, not compiled by
   flatpak-builder.** The release then holds the program the suites ran against,
   and no list of every crate and npm package has to be kept for an offline
   build. Flathub requires building from source, so going there would mean
   revisiting this.
3. **The sandbox gets what the Host uses**: the network, audio, the devices
   (the GPU and game controllers; naming only those two needs a Flatpak newer
   than some distributions have), the desktop's keyring, and the machine's `/etc` read-only, only to see whether a
   firewall is on (ADR-0017 §3). No home directory.
4. **The executable is named `dev.streamingapp.host`**, because GTK gives a
   Wayland window its program's name, and that is how a desktop finds its icon.
5. **The Windows installer can be cross-compiled from Linux** for the same MSVC
   target, with `cargo-xwin` and NSIS, so a release does not wait for a Windows
   machine. Opening the window on Windows is still a by-hand check, and a release
   built this way says it has not had one.

## Rejected

- **AppImage**: WebKitGTK starts helper processes from fixed paths and the GPU
  drivers are the machine's, so "runs anywhere" would be a promise per
  distribution.
- **`.deb`, `.rpm` and the AUR**: one package per distribution and release, each
  with whichever WebKitGTK and mpv it has.
- **MinGW for the Windows build**: no Microsoft licence to accept, but another ABI
  and C runtime than every release so far.

## Consequences

- A bundle does not update itself: an update is the next file. A repository of our
  own, or Flathub, would change that.
- The Flatpak keeps its data in `~/.var/app/dev.streamingapp.host`, apart from a
  build run outside it.
