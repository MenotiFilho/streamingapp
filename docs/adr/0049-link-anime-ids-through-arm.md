# Link anime ids to TMDB through ARM

> **Amended 2026-12-20.** ARM is also asked in the background, to move old anime
> Watch progress to `tmdb:` ids, not only on opening (§1;
> [ADR-0048](0048-every-title-is-tmdbs.md), #418).

Decision date: 2026-12-20 (map [#409](https://github.com/MenotiFilho/streamingapp/issues/409), ticket [#417](https://github.com/MenotiFilho/streamingapp/issues/417)).

Catalogs that name anime by `kitsu:`, `mal:`, `anilist:` or `anidb:` cannot be
resolved through TMDB's `/find` endpoint, which only takes IMDb or TVDB ids.
Without a bridge, those items would stay Unmapped Titles permanently. To bring
them under the same `tmdb:<id>` identity established in
[ADR-0048](0048-every-title-is-tmdbs.md), the Host links them through ARM.

## 1. Third-party service and data sent

ARM is a community-run, keyless HTTP service operated by `haglund.dev`:

```text
GET https://arm.haglund.dev/api/v2/ids?source=<arm_name>&id=<n>
```

Verified live on 2026-12-20:

| Stremio prefix | ARM `source` value | Example request |
| --- | --- | --- |
| `kitsu:` | `kitsu` | `?source=kitsu&id=12` |
| `mal:` | `myanimelist` | `?source=myanimelist&id=25777` |
| `anilist:` | `anilist` | `?source=anilist&id=20958` |
| `anidb:` | `anidb` | `?source=anidb&id=10944` |

Note that `source=mal` is rejected with HTTP 400; `myanimelist` is required.
ARM's schema also enforces `1 <= id <= 50_000_000`.

**Exactly what leaves the Host:** the `source` name and the positive numeric
`id` in the query string, over HTTPS, through the existing `Fetcher` seam. No
API key, no account credential, no Addon URL, no watch progress, and no user
data are sent. ARM is asked only when opening a single whole-title anime item —
never for a whole Catalog row or search result.

## 2. Persistence, miss TTL, and outages

- **Hits** are stored in `title_links` (migration 13) with `tmdb_id` and
  `tmdb_season` (null for films or series whose season ARM does not report).
  Sibling anime ids returned in the same ARM response are stored beside the
  requested id when no link already exists for them, and a valid `imdb` id is
  stored as a whole-title link (`tmdb_season = NULL`) when absent.
- **Confirmed misses** — HTTP 200 with JSON `null`, missing/null `themoviedb`,
  or a `MOVIE`/`TV` kind mismatch — are stored in `arm_misses` (migration 14)
  with the epoch-millisecond timestamp they were seen. A miss is honoured for
  **7 days** (`ARM_MISS_TTL_MILLIS`): long enough that repeatedly opening an
  unmapped or newly airing anime does not hammer a community-run service, and
  short enough that mappings added after release are picked up without manual
  cache clearing.
- **Outages** — HTTP error status, unreachable host, non-text body, or
  malformed JSON — are never recorded in `arm_misses`, and any fallback page is
  not cached as unmapped, so the next open retries ARM.
- **Fallback:** on a miss, outage, or with the switch off and no kept link,
  opening follows ADR-0048's fallback ladder (source Addon `meta`, kept copy,
  Catalog card preview).

## 3. Switch in Settings

A Host preference `arm_enabled` (default `true`, Action `set_arm_enabled`) is
exposed in both the window and the Remote under **Preferences** as **Link anime
through ARM**. When switched off, no request is made to ARM, and links already
kept continue to work in both directions.

## 4. Reverse mapping for Streams, subtitles, resume, and Autoplay

One TMDB series often corresponds to several anime ids (one per season).
`asks_for` turns a `tmdb:<id>:<s>:<e>` Video back into `<prefix>:<anime_id>:<e>`
(or `<prefix>:<anime_id>` for a film) for Addons declaring anime `idPrefixes`
(`kitsu`, `mal`, `anilist`, `anidb`, with or without a trailing colon). Because
Streams, subtitles, `resume`, and Autoplay all route through `asks_for`, they
all benefit from the same link table.

When an Addon declares `tmdb:`, that spelling is preferred. When it declares
`tt`, IMDb is preferred, falling back to a kept anime link if TMDB carries no
IMDb id. When it declares only anime prefixes, a kept link must match the exact
TMDB season; if `tmdb_season` is null or no link exists for that season, the
Addon is **not** asked for a guess.

## 5. Known numbering limits

- **Absolute vs season episode numbering:** anime catalogs and Stream Addons
  may number long-running series continuously (e.g. episode 500 rather than
  season 14 episode 12). This design stores `(tmdb_id, tmdb_season)` without an
  episode-offset table, so episode numbers pass through as TMDB numbers them.
  For single-entry long-running series where ARM answers
  `"themoviedb-season": null`, the Host refuses to guess and skips anime-only
  Addons.
- **Split cours:** when a single TMDB season is split across multiple anime
  entries (e.g. Season 2 Part 1 and Part 2 sharing `themoviedb-season: 2`),
  there is no per-episode range mapping; only one link per `(type, source_id)`
  is stored, and the reverse lookup returns the first matching link for that
  season.
- **Specials and OVAs:** ARM may map an OVA or special to season `0` or to no
  season at all. Season `0` is preserved when ARM reports it; unmapped specials
  do not guess.
- **Third-party availability:** ARM is a community service with no SLA. A
  permanent shutdown would leave unlinked anime items on the ADR-0048 fallback
  ladder without breaking already-linked titles or the rest of the Host.

## Consequences

- `host-core` gains `arm.rs`, `OpenIdKind::Anime`, `OpenPlan::ArmThenTmdb`,
  `TitleLinks::anime_for_tmdb`, `arm_enabled`, and `Action::SetArmEnabled`.
- `host-sqlite` adds migration 14 (`arm_misses`) and persists `arm_enabled`.
- Both clients expose **Link anime through ARM** in Preferences, and the
  bundled Remote is rebuilt with `set_arm_enabled`.
- `CONTEXT.md` is unchanged because no new domain term is introduced.
