# A metadata Addon can be the Metadata source

> **Amended 2026-12-28.** A switch of Account profile that changes the source in
> effect marks no copy stale (§6). Profiles change the database, so an older Host
> no longer opens the same data (§5)
> ([ADR-0063](0063-account-profiles-are-chosen-in-the-host.md)).

Decision date: 2026-12-24 (map [#524](https://github.com/MenotiFilho/streamingapp/issues/524), ticket [#525](https://github.com/MenotiFilho/streamingapp/issues/525)).

**Kept as a choice.** This began as a trial. After trying it the owner kept it,
with TMDB still the default and the fallback
([#536](https://github.com/MenotiFilho/streamingapp/issues/536), released in
v0.1.995). Whether Search and the TMDB key requirement follow was left open.

The owner asked to draw Discover and the Title page from a metadata Addon they
already have, for what it knows that TMDB does not (critics' scores,
certification, cast, *More like this*), and to compare the two on one Host. This
amends [ADR-0020](0020-tmdb-as-a-second-content-source.md) and
[ADR-0048](0048-every-title-is-tmdbs.md), which make TMDB the only metadata
source.

## 1. The preference

**Metadata source** is a preference of the Host's: TMDB, which is the default, or
one configured Addon, kept by its id and named nowhere in code. An Addon may be
chosen only if its manifest answers `meta` for both `movie` and `series` with a
`tmdb:` id. The source *in effect* is TMDB while the chosen Addon is absent or
disabled, and the preference is kept.

A TMDB key is still required, and Search stays TMDB's.

Below, the **source Addon** is the one chosen as the Metadata source. ADR-0048
uses the same words for the Addon a card came from, which may be another; here
that one is the card's Addon.

## 2. The identity does not change

A Title is still `tmdb:<id>`, with no Addon. Where the Host would read TMDB's
record of a Title, it asks the source Addon's `meta` for `tmdb:<id>` instead and
moves the answer onto that identity: key, id, no Addon, and each numbered Video
spelled `tmdb:<id>:<s>:<e>`. So Watch progress, Continue watching, Up next and
Account sync are untouched.

A whole-title `tt` id with no kept link is asked of the source Addon by that
`tt` id, and the TMDB id in the answer is kept as the link. With none there,
TMDB is asked as before.

## 3. TMDB is the fallback

| The source Addon | A Title | Discover |
| --- | --- | --- |
| removed | read from TMDB | TMDB's |
| disabled | read from TMDB, until it is enabled again | TMDB's |
| fails, or gives an answer the Host refuses | read from TMDB | the Catalog's Row says why, naming the Addon |
| does not know the Title, or lists no Videos for a series | read from TMDB | — |

Where TMDB cannot answer either, the ladder of ADR-0048 §3 follows. A Title TMDB
has no record of keeps ADR-0048's identity and ladder, which asks the card's
Addon.

## 4. Discover

With an Addon as the source in effect, Discover is that Addon's own Catalogs,
asked with `browse_catalog` and filtered by the `extra` each one declares. There
is no new Action. A card there is an item of a Catalog, opened with `open_title`.
With TMDB in effect, Discover is as ADR-0020 has it.

## 5. The same data, for an older Host and across a switch

- An older Host must still open the same data. This adds no migration and
  stores no word an older Host refuses: the preference is one more row it reads
  past, and a copy in the Title cache carries a source word it already knows.
  TMDB's six-month ceiling
  ([ADR-0038](0038-the-title-cache-is-kept-on-disk-and-refreshed-behind-the-client.md) §1) applies to these
  copies too.
- When the source in effect changes, copies kept from the other source become
  stale, not deleted. A stale copy is answered at once and revised (ADR-0038 §2),
  so Continue watching and Up next do not blink.

## 6. What reading Titles from it settled (#529)

- **Older Hosts.** A copy read from the source Addon is stored as `both`: an
  older Host reads it as a copy TMDB met, drops it at six months, and otherwise
  serves and refreshes it from TMDB as its status says.
- **A switch** (the source in effect is another Addon, another address or
  manifest of it, or TMDB) is stored as its moment, in the preference row
  `metadata_source_changed_at`. A record's copy read up to then is stale, after
  a restart too. Nothing is rewritten or asked for at the switch.
- **A copy from the fallback** is re-dated to stay fresh for one hour, so a
  later open asks the source Addon again.
- **Another record.** An answer to `tmdb:<id>` that names another TMDB id is
  refused. One that names none is accepted.
- **A film's Videos** in an answer are dropped: a film is played by its Title's
  id.
- **No `meta`** includes a `meta` with no `name`.

## The numbering risk

Videos are matched by season and episode number alone. An Addon that numbers a
series differently from TMDB (by TVDB, as anime often is) **puts Watch progress
on another episode**: the wrong one reads as watched or resumes, and Up next
follows it. The same numbers go to Stream Addons. The Host cannot tell from the
answer, so it does not try to correct it. An Addon that can be set to number by
TMDB should be.

## Rejected, with reasons

- **An Addon named in code.** The repository is public and another owner has
  another Addon. The manifest says enough to decide eligibility.
- **A second identity** for a Title read from the Addon. Watch progress and
  Continue watching would split between the two, and switching back would lose
  sight of it.
- **A new Discover Action.** The Addon's feeds are Catalogs, and `browse_catalog`
  already asks them.
- **Merging both sources field by field.** It asks both on every open, needs a
  rule per field, and leaves nothing to compare.

## Consequences

- What only the Addon knows is optional on every screen: it is missing on some
  Titles, and on all of them while TMDB is in effect.
- The new preference only adds to the Action surface, so `ACTION_VERSION` stays.
- Discover's order and filters are the Addon's, and may offer less than TMDB's.
- Were the choice ever withdrawn, the data would need no undoing (§5).
