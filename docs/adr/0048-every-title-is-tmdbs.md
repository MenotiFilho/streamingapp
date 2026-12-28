# Every Title is TMDB's

> **Amended 2026-12-24.** Account sync writes the item the account already
> holds, `tmdb:` ids included (§4;
> [ADR-0061](0061-the-library-is-written-to-the-account.md) §2).

> **Amended 2026-12-24.** Where an Addon is the Metadata source, its `meta` for
> `tmdb:<id>` is read before TMDB (§2;
> [ADR-0054](0054-a-metadata-addon-can-be-the-metadata-source.md)).

Decision date: 2026-12-20 (map [#409](https://github.com/MenotiFilho/streamingapp/issues/409), ticket [#415](https://github.com/MenotiFilho/streamingapp/issues/415)).

Every Title page is the same wherever the item came from. A Catalog only
supplies the item — its id, type and card preview — which the Host links to
TMDB. Opening a Title no longer depends on the source Addon being configured,
enabled, or declaring `meta`.

This supersedes parts of [ADR-0011](0011-opening-a-title-a-lenient-meta-answer.md),
[ADR-0015](0015-watch-progress-the-library-and-resume.md),
[ADR-0020](0020-tmdb-as-a-second-content-source.md), and
[ADR-0044](0044-marquee-host-behaviors.md); each carries a dated amendment
pointing here.

## 1. One identity: `tmdb:<id>`

A Title linked to TMDB carries `id: "tmdb:<id>"`, `key: TitleKey::Tmdb { id }`,
and `addon: None` however it was opened — from Addon A's Catalog, from Addon B's
Catalog, from Search, or from Discover. Its Videos are spelled the way
Discovered Videos already are (`tmdb:<id>` for a film, `tmdb:<id>:<s>:<e>` for
an episode).

Watch progress, Continue watching, Up next, the Title cache, the player's
episodes menu, and Autoplay all meet on that identity. The Host keeps a
persistent `title_links` table (migration 13) mapping `(type, source_id)` to
`(tmdb_id, tmdb_season)` so:

- links are learned on open (from TMDB's `/find`), from `imdb_id` /
  `external_ids` in a TMDB record, and when `/external_ids` is answered for
  Streams or subtitles — never per card while browsing a row;
- both directions are indexed: outside id to TMDB when opening, TMDB to outside
  ids when spelling Videos back to Addons, building Snapshot aliases, and in
  later sync (#416) and anime-id linking (#417, which fills `tmdb_season`);
- `Snapshot` entries on `continueWatching` and `watchProgress` carry optional
  `aliases` populated from kept whole-title links so Catalog cards (`tt...`)
  still find Watched marks and Resume words, and a TMDB Title still sees legacy
  `tt...` progress until #418 migrates it.

## 2. Opening does not depend on the source Addon

When a Title's TMDB id is already known (from `tmdb:<id>` or a kept link), or
when a whole-title `tt...` id can be looked up through `/find`, the Host reads
TMDB directly and does not fetch the source Addon's `meta`. A source Addon that
was removed, switched off, or lacks `meta` changes nothing for a Title TMDB has.

A `tt` episode id (`tt...:s:e`) or a type mismatch (an Addon calling a TMDB
movie a `series`, or vice versa) never links to the wrong record: `read_find`
only inspects the requested kind's result array, and `title_links` is scoped by
`type`.

Because `open_title` no longer fetches the source Addon's `meta` before TMDB, a
cold series open sends TMDB's default initial batch (`season/0..19`) and reads
any further seasons TMDB lists in subsequent batches.

## 3. Fallback and outages

When TMDB has no record (`Ok(None)`), or cannot answer and no TMDB-keyed copy is
kept in the Title cache, the Host falls back in order:

1. the source Addon's `meta`, if configured, enabled, and declaring `meta`;
2. a kept Addon-keyed copy in the Title cache (even stale);
3. the Catalog card's preview (carried optionally on `Action::OpenTitle`,
   bounded and validated, or found in the in-memory catalog cache).

A series with no known Videos opens cleanly and says so rather than turning into
a film or an error.

An outage is **not** "no record":

- If a link is already known and a TMDB-keyed copy is kept, the Host opens that
  kept copy under `tmdb:<id>` and never falls back to the Addon.
- If a link is known and nothing is kept, a fallback page may be shown, but it
  keeps `tmdb:<id>` identity (`key: TitleKey::Tmdb { id }`, `addon: None`) so
  Watch progress started from it does not create a second identity.
- If no link is known and `/find` fails, the fallback is not cached as an
  unmapped `TitleSource::Addon` copy, so the next open retries `/find`.

## 4. Streams, Autoplay, and Stremio sync

Streams and subtitles for a TMDB-linked Title use the exact same per-Addon
spelling bridge as Discovered Titles (`asks_for` / `spelling_of` in ADR-0020),
reusing kept whole-title `tt...` links before calling `/external_ids`.

Next and previous episode (`tmdb_neighbour_video`) read the Title cache before
asking TMDB, so Autoplay and stepping work from the kept copy even offline.

Stremio account sync (#416) is not rewritten here; until it maps TMDB ids back
through `title_links`, `push_title` skips any id that is not a whole-title
`tt...` id so no `tmdb:` id is written to the account.

## 5. Known limits and key requirement

- **Episode numbering:** TMDB and an Addon can number a series differently
  (anime, split seasons, specials). Asking an Addon in its spelling with TMDB's
  season/episode numbers can return nothing or another episode. This is the
  known cost first recorded in ADR-0020.
- **TMDB key required:** The owner agreed on 2026-12-20 that a TMDB credential
  is required for the app (#409 decision 3; startup gate lands in #414).
  Without a key, opening a Title falls back to the Addon/cache/preview ladder.

## Consequences

- `host-core` gains `title_links` (store migration 13), `title_open` (pure
  decision table), optional `preview` on `Action::OpenTitle`, optional `aliases`
  on `ContinueEntry` and `ResumeEntry`, cache-first `tmdb_neighbour_video`, and
  the `is_imdb_id` guard in `push_title`.
- Shared client code matches Watch progress and Continue watching entries by
  direct id or `aliases` via one helper (`entryMatchesTitle` /
  `watchedFilmKeysOf`).
- `ADR-0011`, `ADR-0015`, `ADR-0020`, and `ADR-0044` are amended to point here.

## Amendment 2026-12-20: background Watch progress migration (#418)

Legacy Watch progress entries keyed under `tt...` or anime ids (`kitsu:`,
`mal:`, `anilist:`, `anidb:`) are migrated to `tmdb:<id>` in the background
queue (`HostDoor::drain` / `HostDoor::migrate_watch`):

- Link resolution (TMDB `/find`, ARM) runs off the change lock; committing
  re-reads live Watch progress under the lock so concurrent playback or a
  Stremio `pull_remote` never loses newer progress or resurrects old ids.
- Replacement is atomic via `Store::replace_watch_progress` (one SQLite
  transaction deleting old rows and upserting merged `tmdb:` rows).
- Colliding entries merge by taking the newest `position` and `updated_at`
  (falling back to the older `duration` when the newer has none), OR-ing
  `watched`, and keeping `(stream_addon, binge_group)` paired from the newest
  entry that has them.
- Unmappable entries, unknown anime seasons, and outages stay unchanged (with
  outages retried on the next pass, startup, key save, or enabling ARM).
- At most one Snapshot is published per migration pass, and only when Continue
  watching changed.

## Amendment 2026-12-24: the record can come from a metadata Addon (#525)

[ADR-0054](0054-a-metadata-addon-can-be-the-metadata-source.md)
lets the owner choose an Addon as the **Metadata source**. The identity of §1
stands. Where §2 reads TMDB directly, that Addon's `meta` for `tmdb:<id>` is
read instead, with TMDB behind it and then the ladder of §3.
