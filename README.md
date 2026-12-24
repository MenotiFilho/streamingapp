# streamingapp

A living-room player for the Stremio addon ecosystem. Browse on the big screen,
pick a source, and control everything from your phone, with nothing to install
on it.

![The phone picks Big Buck Bunny and a stream, the TV starts playing it, and the phone seeks and pauses](docs/media/play.gif)

## What it does

- **Browse like a streaming service.** Home puts together a featured title, what
  you were watching, and a row for each catalog your addons offer. Discover and
  Search cover everything on TMDB.
- **Pick up where you left off.** Films and episodes resume where you stopped,
  and the next episode is ready when one ends.
- **Choose your source.** See every stream your addons found, with resolution,
  audio and size.
- **Keep the picture intact.** [mpv](https://mpv.io) draws the video, with HDR
  and 10-bit colour on displays that support them.
- **Use what is at hand.** Mouse, keyboard, game controller or phone.

![On the TV, the arrow keys move from Home through the rows to a series and its episodes](docs/media/browse.gif)

## Your phone is the remote

Search on the phone, pick a stream, and it plays on the TV.

![The phone searches for Big Buck Bunny, opens it and picks a stream, and the TV starts playing it](docs/media/search.gif)

Switch subtitles, change their size, seek, or pick another stream while you
watch. The TV follows right away.

![The phone switches the subtitles from English to Portuguese and makes them larger while the film plays on the TV](docs/media/subtitles.gif)

Only playback is shared. Browsing on the phone does not move what the TV shows.

## Get started

1. **Install** from the [latest release](../../releases/latest).
   - **Windows**: run `streamingapp_<version>_x64-setup.exe`.
   - **Linux**: with [Flatpak](https://flatpak.org/setup/) set up, run
     `flatpak install --user ./streamingapp_<version>_x86_64.flatpak`.
2. **Add your TMDB key.** The app asks for it on first start. It is free, from
   [your TMDB account settings](https://www.themoviedb.org/settings/api).
3. **Add an addon.** Open **Addons** and paste its manifest URL. The app comes
   with no content of its own.
4. **Pair your phone.** Open **Settings → Remote devices** and scan the QR code
   with a phone on the same network.

You can also sign in to Stremio under **Settings → Credentials** to see your
library and keep your watch progress in sync.

## Good to know

- **Your data stays on your computer.** The app talks only to your addons and
  the sources they give you, to TMDB, to Stremio if you sign in, and to
  [ARM](https://github.com/BeeeQueue/arm-server) to match anime ids, which you
  can turn off in **Settings → Preferences**.
- **Torrents use your own connection**, uploads included.
- **Use the phone remote only on a network you trust.** It is plain HTTP, not
  encrypted. **Settings → Remote devices** can revoke a phone at any time.
- **The phone can't connect?** Check that it is on the same network and that the
  computer's firewall lets the app through. On Linux, **Remote devices** shows
  the command to run.

## License

[GPL-3.0-or-later](https://www.gnu.org/licenses/gpl-3.0.html). An independent
project, not affiliated with Stremio.
It uses the TMDB API but is not endorsed or certified by TMDB.

The films shown here are open movies by the [Blender Foundation](https://studio.blender.org/films/),
under Creative Commons Attribution: *Big Buck Bunny*, *Sintel*, *Tears of Steel*
(CC BY 3.0), *Caminandes* (CC BY 3.0 and 4.0), *Elephants Dream* (CC BY 2.5 and
4.0), *Cosmos Laundromat* and *Spring* (CC BY 4.0). The images are cropped and
scaled.

---

Working on the code? Start with [`AGENTS.md`](AGENTS.md),
[`CONTEXT.md`](CONTEXT.md) and [`docs/architecture.md`](docs/architecture.md).
