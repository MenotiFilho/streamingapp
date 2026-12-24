# On Wayland the picture is a layer beneath the Host's window

[ADR-0003](0003-mpv-owns-swapchain-host-owns-window.md) and
[ADR-0007](0007-stack-tauri-libmpv-wide-embed.md) said that native Wayland has no
`wid`, so mpv cannot be in the Host's window there and gets one of its own. The
first half is true. This revises the second: the picture is in the Host's window
on Wayland too, and mpv still owns its swapchain.

## Decision

1. **A Wayland proxy runs inside the Host** (`crates/host-wayland`, over the
   `wl-proxy` crate, MIT or Apache-2.0). GTK and mpv connect to it instead of to
   the compositor, and it carries both over one connection. Wayland lets a
   surface be a layer (`wl_subsurface`) only of a surface of the same
   connection, which is why two connections could never do this.
2. **mpv's window ends at the proxy.** mpv creates an `xdg_toplevel` as it always
   does; the compositor never hears of it. Its surface is made a desynchronized
   subsurface placed below GTK's, and the proxy answers mpv with the size of the
   webview. Everything else either client says goes through as it was said,
   mpv's buffers and its colour description among them.
3. **mpv keeps `vo=gpu-next` and its own swapchain**, so ADR-0003's requirement
   stands: nothing of the Host's touches a frame.
4. **Two sockets tell the two clients apart**, because they are one process.
   `WAYLAND_DISPLAY` names the first while GTK connects and the second from then
   on. A child the Host starts inherits the second and is let through untouched.
5. **mpv is never made to wait for the Host's window.** It is told a provisional
   size the moment it can be, and the real one once the window is laid out. The
   Host's main thread sends mpv commands while it starts, and is also what lays
   the window out: mpv waiting for the window was a Host that never opened.
6. **It is a `Placement` of its own, `Beneath`, and the same `Picture`,
   `InWindow`.** No client can tell it from Windows, and none needs to.
7. **Where it cannot be done, mpv's own window is the fallback**: on X11, on a
   compositor without `wl_subcompositor`, and where `STREAMINGAPP_OWN_WINDOW` is
   set. A proxy that stops while the Host runs takes GTK's connection with it, so
   the Host starts itself again with that variable set.
8. **The layer is made at mpv's first frame, not before.** mpv is told its size
   at once, as in 5, but a compositor says which screen a layer is on as soon as
   there is one, and mpv 0.42 told that before it has set itself up never works
   out its scale: at 100% it divides by zero, asks for a 0x0 picture and has the
   connection closed on it. A real window is on no screen until it has shown
   something, so mpv never meets this elsewhere. It happened whenever the Host's
   window was laid out before mpv made its own, which is every fast start.

Two things came with it. libmpv refuses to start where the C library writes
numbers with a comma, and GTK sets the person's locale, so the shell puts
`LC_NUMERIC` back to `C` on every Linux. That is a second module of the app
shell allowed `unsafe` (`src-tauri/src/player/linux.rs`), beside the Windows one
of ADR-0013. And the window has a Linux configuration of its own
(`tauri.linux.conf.json`): transparent, with no background colour, which would
be painted over the picture.

## What was checked

On KWin (Plasma 6.8, AMD, mpv 0.42), in the app itself: a Stream played with the
interface over it, resized, fullscreen, paused and stopped; and, on a virtual
KWin, the restart after the proxy's connection was cut, and fifty openings on a
new profile. In the prototype
(`prototype/wayland-embed`): 125% scale, and a BT.2020 PQ file whose colour
description reached the compositor through the proxy.

**Not checked**: a display that is actually in HDR, GNOME, wlroots compositors,
NVIDIA and Intel.

## Rejected

- **mpv's render API**, drawing into a `GtkGLArea`. It is the usual way to embed
  mpv, and it has no HDR passthrough. Its `gpu-next` backend (mpv 0.43) maps
  colours to what the monitor is said to be, and does not change that.
- **Forcing X11 through XWayland** to have a `wid`. mpv has no HDR passthrough on
  X11.
- **A second window kept in step with the Host's.** Wayland does not tell a
  client where its window is, nor let it choose.
- **Patching mpv** to accept a parent surface. The Host would carry its own libmpv
  on every distribution.

## Consequences

- Every Wayland message of the Host's goes through one more thread. Buffers are
  passed as descriptors, never copied.
- The proxy speaks only the protocols `wl-proxy` was generated with. A newer one
  is hidden from GTK and mpv until the crate is updated.
- X11 is where it was: #19 still settles whether `wid` works there.
