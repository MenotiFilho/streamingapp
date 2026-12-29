# The Library is written to the account, and watching never saves to it

> **Amended 2026-12-28.** "There is still one row and one record, the Host's"
> (§4) is now one per Account profile, and the pulls at start and signing in
> happen when a profile opens
> ([ADR-0063](0063-account-profiles-are-chosen-in-the-host.md)).

Decision date: 2026-12-24 (map [#544](https://github.com/MenotiFilho/streamingapp/issues/544)).
Amends [ADR-0029](0029-the-library-is-the-stremio-account-collection.md) §1 and
[ADR-0016](0016-optional-stremio-account-sync.md) §7 and its 2026-12-20 amendment.

## 1. Saving and removing

A Title can be saved to the account's Library and removed from it, from the window
and the Remote. The account still owns the Library: the Host keeps no copy of its
own and no queue of pending writes. Offline, the control fails and says why.

- Every write reads the item again first and sends the whole document back, with
  the fields the Host does not know.
- Saving clears `removed` and `temp`. Removing sets `removed` and clears `temp`,
  and leaves the position and the watched episodes.
- A Title the account holds twice is removed from both.
- A Snapshot carries a count, `libraryRevision`, that moves with each save and
  removal, so that every client reads the Library again. No item travels in it
  ([ADR-0029](0029-the-library-is-the-stremio-account-collection.md) §2).
- Where the Host's position is newer than the item, the write carries it. The
  write moves the item's time, and the older position would then look newest.

## 2. The account's item is used under the id it has

ADR-0016 refuses to write any item under a `tmdb:` id. Accounts do hold them,
because other clients' Addons put them there. So:

- an item the account already holds for the Title, by its IMDb or its TMDB id and
  of the same type, is the one written to, in its own spelling;
- where it holds both, the one touched last;
- a **new** item is created under the IMDb id, or the Addon's own. With neither,
  the Title cannot be saved, and the control says so.

The guard stays for creating: this Host adds no `tmdb:` id to an account.

## 3. Watching never saves

Pushing progress for a Title the account does not hold creates the item with
`removed` and `temp` both true, as Stremio's own client does: it is in Continue
watching there and not in the Library. Until now the Host created it as saved, so
everything watched was added to the Library. Pushing never changes `removed`; on a
removed item it sets `temp`.

What was already saved that way is left as it is: the Host cannot tell it from
what the owner saved.

## 4. Pulling more often

Watch progress is pulled at start and on signing in. With a TV and a computer that
shows an old position, so it is also pulled when a Title is opened and when the app
comes back to the front, in the background and at most once a minute for each. A
Title is drawn at once and corrected if something newer arrives.

The minute is counted from when a pull begins, a failed one too. A whole pull
stands for every Title's in its minute, and signing in or out forgets what was
pulled. Start and signing in always pull. Coming back reads the whole Library,
not the index: the Library's cache has no account check on what it keeps, and
the once-a-minute limit bounds the cost. A Resume starts where it was pressed
even if a pull moves that Video while its Stream is being found.

A Title begun on another device, with no Watch progress here, is taken in too: what
Stremio shows in its own Continue watching, at most its newest hundred, dated as the
account dates it. This replaces
[ADR-0029](0029-the-library-is-the-stremio-account-collection.md) §5: with a TV and a
computer, a film begun on one has to be found on the other. There is still one row and
one record, the Host's. An item is taken once, and from then on it is Watch progress
like any other, merged by time: removing it from the row removes it from the account's,
and it stays after signing out. A film the account has watched through is taken as
watched, so it does not join the row while it is watched again.

## Rejected, with reasons

- **A local Library** that syncs. It is a second owner for one list, and a merge
  with no last state to compare.
- **Keeping failed writes for later.** The control would say saved when it is not.
- **Polling on a timer.** ADR-0016 §1 refused it, and nothing here needs it.
- **Cleaning up what watching saved.** It would delete by guess.
