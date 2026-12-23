# Streams are told as each Addon answers

`find_streams` answered once, when the slowest Addon had. In one run an Addon
answered in 48 ms and the others in about 7 s, all of it spent on *Looking for
Streams…* (#437).

## 1. The Response stays whole; what arrived before it is told on the revision path

The Reply to `find_streams` is unchanged: every group, in configured order
([ADR-0023](0023-fan-out-addon-asks-with-scoped-threads.md)). While the Host is
still asking, it also sends the asking client `Answer::StreamsSoFar` through the
same `RevisionSink` a revised Title takes
([ADR-0038](0038-the-title-cache-is-kept-on-disk-and-refreshed-behind-the-client.md) §2):
`{ "streams_so_far": { "video", "groups", "waiting" } }` in a `revision` frame,
or on the window's `host://revision` event. `groups` holds what arrived since
the last one, so each Addon's Streams are told once; `waiting` names the Addons
not heard from. The first is sent before any answer and names them all. The
last answer is not told: it is the Reply.

This changes what a question's answer means in one way: it may be preceded by
parts of itself. A client that ignores them loses nothing, so
`ACTION_VERSION` stays ([ADR-0017](0017-pairing-and-the-wire-protocol.md)). A
phone still holding an older page after the Host was updated reads a `revision`
that is no Title, ignores it, and draws the Reply as before. A newer client of
an older Host is told nothing and waits for the Reply.

[ADR-0045](0045-wire-questions-run-off-the-connection-thread.md) §2 holds a
question's revisions until its Reply is queued. What is told of Streams is not
held, and the connection writes it ahead of the Replies.

## 2. Order: a group that is shown does not move

A client shows groups with Streams in the order they arrive, each below the
ones shown. Addons that answered nothing or failed are added when all have
answered, at the end. The final list therefore differs from the configured
order the Reply carries: it is arrival order, then the silent Addons.

## 3. Leaving

No new Action says a client left. A screen that leaves stops following, and
what is told after that is dropped by the client. A wire connection that asks
for another Video's Streams is told nothing more of the one before, and one
that disconnects or stops being its device loses its channel
([ADR-0045](0045-wire-questions-run-off-the-connection-thread.md) §3). Requests
already under way are not interrupted: the transports are blocking, so they
finish and the Reply is sent or discarded as before. The Host keeps nothing
for a question past its answer. A client keeps what it was told only while the
question is out, for a screen that comes back to it.

Rejected, with reasons:

- **A Reply as soon as the first Addon answers, and the rest as revisions**:
  every client, old ones included, would take a partial list for the whole
  one, and the rest of the question would need a thread and an owner after its
  `dispatch` returned.
- **A new event or frame**: the sink, the per-connection channel and the
  revocation checks already exist.
- **Asking the client to poll**: the Host would have to keep each question's
  state between asks.
