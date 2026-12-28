# A play the store refuses stands

[ADR-0008](0008-thin-shell-and-one-action-surface.md) has the store written
before the in-memory state is replaced, so that a change the store refuses leaves
the Host exactly where it was. A play cannot keep that: the Player is told to
open first, so by the time a full disk or a locked database refuses the Watch
progress, the new Video is already on screen. The Host stayed on the Video before
and recorded the new one's position on it (#583).

## Decision

Where the store refuses the Watch progress that goes with a play, the play
stands. The Host moves to the new Video, logs a warning and answers as for a play
that worked. The entry is held in memory, and the next write of Watch progress
for the Video tries the store again. The Video played before keeps what the store
had of it.

This holds for every way a Stream is opened: a play, a resume, an episode step, a
Stream switch, a released torrent served again, Autoplay's next episode and the
restart after the Torrent engine exits.

It is the only exception. Every other change the store refuses, the Watch
progress of a pause, a seek, a stop or a Continue watching menu included, still
leaves the state alone.

The cost: if the Host closes before the store takes a write, the new position is
lost, as with the writes made while playing.

## Rejected, with reasons

- **Ending the Stream with a failure.** A full disk would stop the owner from
  watching anything.
