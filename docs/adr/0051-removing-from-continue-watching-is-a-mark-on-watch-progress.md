# Removing from Continue watching is a mark on Watch progress

A Continue watching card has a menu (#457): **Remove from Continue watching**,
**Mark as watched** and **Details**. The first two are Changes,
`remove_from_continue_watching` and `mark_watched`, and both name the Title the
card stands for. The Host works out the card's Video itself.

## 1. Removing hides the Title and keeps its Watch progress

The Title's newest Watch progress entry is rewound and marked `dismissed`, and
the row leaves a Title whose newest entry says so. Watched marks stay. The next
play writes a newer entry, which brings the Title back; progress reported by a
Stream that was already loaded at the removal does not.

The account is written what Stremio itself writes for its own "remove from
Continue watching" (`ActionCtx::RewindLibraryItem`, stremio-core at the
revision of `docs/research/stremio-account-api.md`): `state.timeOffset = 0` and
a new `_mtime`, which takes the item off its row (`timeOffset > 0` is the row's
predicate). The document is never deleted, `removed` and `temp` are Library
membership and are not touched, and an account that never held the Title gets
no document.

A pull brings a removed Title back only for a position the account wrote after
the removal, so a write that never arrived, or an item touched for another
reason, restores nothing.

Rejected: **deleting the Watch progress** (the next pull brings the Title back,
and watched marks go with it); **`removed: true` on the account** (that is the
Library, which this Host does not write, ADR-0029).

## 2. Marking watched reuses the finished rule

The card's Video is written watched, with no position, as the Title's newest
entry. A film then leaves the row and a series moves to its Up next, by the
rule any finished Video follows (ADR-0039). The account is written by the
ordinary sync: the position at zero, and `timesWatched` or the watched
bitfield.

The account's pointer is not advanced to the next episode, so Stremio's own row
drops the series until it is played again.
