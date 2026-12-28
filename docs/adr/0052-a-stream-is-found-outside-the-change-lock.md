# A Stream is found outside the change lock

[ADR-0022](0022-questions-fetch-outside-the-change-lock.md) kept every change
under the Host's lock, I/O included. Opening a Stream asks Addons one after the
other, up to 30 s each, and serving a torrent takes up to about 5 s. Meanwhile
the sampler, every greeting and every other command waited (#463).

## 1. Plan, resolve, apply

- **Plan**, under the lock: refuse what can be refused at once, take a number,
  and freeze what the finding reads (a `HostView`, as a question does).
- **Resolve**, with no lock: ask the Addons and TMDB, then the Torrent engine.
- **Apply**, under the lock: if the request still stands, tell the Player to
  open and commit. The Player is only touched under the lock.

This covers `play_stream`, `switch_stream`, `resume`, `play_up_next`,
`next_episode`, `previous_episode`, Autoplay's next episode, the restart of a
Stream after the Torrent engine exits, and the controls that serve a torrent
again after it was let go for being idle (play, seek, chapter, Track). The
client still gets one Reply, after the apply; only its own thread waits. There
is no new frame and `ACTION_VERSION` stays.

What was playing keeps playing, and takes every control, until the apply.

## 2. The newest play wins

Every client play takes a number from one counter. It is applied only if that is
still the newest number, whatever order the answers arrive in: an older play
loses even where it answers first, and even where the newer one then fails. A
play refused at once (no Watch progress, nothing playing to step from) takes no
number and cancels nothing.

A play that lost gets an empty Reply: no error, no Snapshot, nothing written.
A torrent served for it is let go, unless the Stream that is open, or another
resolve, holds the same infoHash. While a resolve holds an infoHash the Host's
own let-go of it waits for that resolve.

| What cancels | What it cancels | Why |
|---|---|---|
| Any of the six plays above | every earlier play, and Autoplay's | it is the newer wish |
| `stop_playback` | every play, Autoplay's, a reopen and a restart | the owner closed the Player; with no Stream yet it is accepted and only cancels |
| The Host leaving | all of them | nothing may open after it |
| `cancel_autoplay`, `set_autoplay` off | Autoplay's | it is what they are about |
| The Player no longer reporting `Ended` | Autoplay's | the episode came back |
| The Stream ended by a failure | Autoplay's, a reopen, a restart | that Stream is gone; a client's play still stands |

Nothing else cancels. Pause, seek, volume, mute, speed, Tracks, subtitle delay,
chapters and picture controls are about the Stream that is open. Preferences,
Addon changes, account sign-in and sign-out, Continue watching edits and Device
revocation are not about the Player: as for a question (ADR-0022), a play that
was already asked for resolves from what was there when it was asked.

A reopen and a restart take no number, so they cancel no play; a play applied
first replaces the Stream and they are dropped. A pause pressed while a released
torrent is served again holds.

## 3. What the Host starts on its own

Autoplay takes no number of its own, so it never beats a client's play, and it
does not start while one is being resolved; if that play fails, the countdown
that ran out starts it then. Until it is applied the Snapshot shows the
countdown at zero, and the finished torrent is not let go for being idle.

The clock does not wait either: `HostDoor::sample` resolves on a thread of its
own, and a later tick publishes what was opened. While the Torrent engine is
restarted the Player, which holds the dead URL, is not read.

## 4. The Remote's liveness bound

`LIVENESS.deadWhileAskingAfter` goes from 45 s to 40 s. A change still runs on
the connection thread ([ADR-0045](0045-wire-questions-run-off-the-connection-thread.md)
§1), so the asking socket is silent while its play resolves: 30 s for an Addon
plus 5 s for the engine, and a margin. It no longer also queues behind other
clients' plays. Addons asked in turn can exceed any bound; the socket is then
replaced and the Host still applies the play.

## 5. Addon subtitles (amended 2026-12-28, #582)

The subtitles the clock asks Addons for (ADR-0014) take the same three steps.
The tick records the attempt, so no later tick asks again, and freezes the
Addons, the Video and the languages the file lacks. The Addons are asked one
after the other with no lock held. The apply adds what was found and records how
many were added, for the one switch to them (ADR-0041).

- A change made meanwhile to the languages or the Addons does not change what was
  asked, as in §2. The switch ranks by the lists as they are when it is made.
- A Track picked by hand meanwhile, "off" included, stops the switch. The files
  are still added.
- The answer is dropped if the Player was told to open anything since, a reopen
  of the same Stream included, the Stream was stopped, ended by a failure or
  let go, or the Host is recovering from an engine exit. A reopened Stream asks
  for itself, as it did before.

Telling the Player to add a file returns at once. mpv's `sub-add` waits for the
subtitle's server, so `host-mpv` runs it on one thread of its own:

- one file at a time, so the Tracks land in the order the Addons gave them;
- a `loadfile`, a `stop` or closing the Host aborts the add under way. Those
  still waiting check, inside mpv's own command, that the file they were asked
  for is still loaded, so none reaches the next Stream;
- the ones mpv gave up on are counted in the `Observation`, and the switch does
  not wait for them.

The switch still waits for every file to land or fail, so a silent server delays
it by up to mpv's `network-timeout` (90 s) for each such file. Being added one
at a time, the files behind it also wait that long before they load. On Android the app
fetches each file itself and reports no failures.

`add_addon` and `sign_in_stremio` take the lock off their I/O too
([ADR-0022](0022-questions-fetch-outside-the-change-lock.md)).

## 6. Autoplay's episode list (amended 2026-12-28, #582)

The list a countdown waits on
([ADR-0040](0040-autoplay-is-the-hosts-own-countdown.md)) takes the same three
steps, planned by the tick that sees the episode end, or by switching Autoplay
on over an ended one, and read on a thread of its own. Each read is numbered,
and only one is waited for.

- The answer is dropped if, meanwhile, a play was applied, the Stream was
  stopped or ended by a failure, the Player stopped reporting `Ended`, or
  Autoplay was cancelled or switched off. Turning it on again reads again.
- Nothing else drops it, as for a countdown already running: marking something
  watched, or changing the Addons, leaves it standing.
- A play still being resolved does not drop it: if that play fails, the
  countdown is still owed (§3).
- A read that fails or panics found nothing: the end is told with no countdown,
  and nothing asks again.

## Rejected, with reasons

- **A number per client, or first come first served.** There is one Player.
- **Cancelling on every control.** A volume nudge would drop the episode asked for.
- **A refusal for the play that lost.** Every client would raise an alert about
  what the owner themself replaced, or need a new kind to ignore.
- **Interrupting a fetch under way.** The transports are blocking
  ([ADR-0009](0009-blocking-fetcher-addon-identity-and-the-manifest-url.md)); a
  lost resume only stops before the next Addon.
- **Plays on the wire's question pool.** Two controls from one client would be
  reordered (ADR-0045). The cost: that client's next command, a stop included,
  waits for its own play; another client's does not.
