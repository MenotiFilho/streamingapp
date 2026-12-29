# Optional Stremio account sync: bidirectional merge, pure decision surface, and credential storage

> **Amended 2026-12-28.** There is a key for the main profile and one for each
> profile used (§2), so `stremio_held` means any is held. Sync also waits for a
> known owner and an open profile (§8), the pull at launch (§7) happens at each
> opening, and a push keeps its profile across a switch
> ([ADR-0063](0063-account-profiles-are-chosen-in-the-host.md)).

> **Amended 2026-12-24.** The Library membership sync that the terminology note
> below calls not built is built: the account's collection is read
> ([ADR-0029](0029-the-library-is-the-stremio-account-collection.md)) and
> written ([ADR-0061](0061-the-library-is-written-to-the-account.md)).

> **Amended 2026-12-24.** A Data file may carry the Stremio `authKey`, when the
> owner asks for it
> ([ADR-0055](0055-the-owners-data-goes-out-to-a-file-of-their-own.md) §2).

> **Amended 2026-12-24.** Signing in is also by code
> ([ADR-0059](0059-signing-in-to-stremio-by-code.md)); Addons are kept in step by a preference of
> their own ([ADR-0060](0060-addons-are-kept-in-step-with-the-account.md)); progress is pulled more often and
> goes to the item the account holds, never saving it
> ([ADR-0061](0061-the-library-is-written-to-the-account.md)).

> **Amended 2026-12-20 ([ADR-0048](0048-every-title-is-tmdbs.md), #416).**
> Because Watch progress is now keyed by `tmdb:<id>` for TMDB-linked Titles
> while the Stremio account names its items by IMDb (`tt...`) ids:
> - **Pull** matches each account item to the local Title through the kept
>   `title_links` table (scoped by `type`), falling back to direct id match for
>   legacy or unmapped Titles. Before scanning a pulled library, any local
>   `tmdb:` Watch progress entry that has no kept `tt...` link yet is resolved
>   once via `HostView::tmdb_imdb` (`/external_ids`) so unrelated Stremio
>   library items never trigger TMDB `/find` requests.
> - **Push** scopes the Title by `(type, id)` (since TMDB movie and TV ids are
>   separate namespaces) and maps a TMDB Title back to its kept `tt...` id (or
>   learns it once via `HostView::tmdb_imdb` / `/external_ids`). A Title with
>   no `tt` id is skipped without error, and a guard rejects any `tmdb:` title
>   id, `video_id`, or bitfield anchor before writing to the account.
> - **Watched bitfield order** for TMDB series comes from the Title's own TMDB
>   Videos (cached copy first, else `HostView::read_discovered`), respelled to
>   `{imdb}:{season}:{episode}` from `(season, episode)` rather than from a
>   source Addon. The watched field is
>   built in Stremio's own order, specials first; anchor realignment only covers
>   a list that grew or shrank (#546).
> - **Library cache protection and read-ahead** resolve kept `tt...` links to
>   `tmdb:<id>` probes so Library items protect their TMDB-keyed cache entries.
> - `merge_for_account` in `crates/host-core/src/sync.rs` keeps merge pure by
>   projecting Video ids between local (`tmdb:...`) and account (`tt...`)
>   spellings.

> **Terminology note (#55).** This ADR says it reconciles "the Host's Library";
> after the Library / Continue watching split that is the Host's **Watch
> progress** (Continue watching). Library *membership* sync is not built, and is
> out of scope for the new-UI effort.

Ticket #30 ("Optional Stremio account sync") adds bidirectional reconciliation
between the Host's Library and a personal Stremio account. Eight architectural
decisions are recorded here.

## 1. Sync is strictly optional and zero-overhead by default

With sync off (the default), the Host makes zero network calls to Stremio's API.
The Host is constructed with an optional `StremioApi` seam via `.with_stremio(...)`.
Even when an implementation is wired in, nothing reaches Stremio until the owner
explicitly signs in (`Action::SignInStremio`). A Host without a signed-in account
or with sync disabled operates purely off its local SQLite store.

Rejected, with reasons: **mandatory account sign-in** (contradicts the local-first,
clean-room architecture established in ADR-0001); **polling Stremio on a timer**
(the Host holds no background timers or runtimes, and polling would waste bandwidth
and battery).

## 2. Credentials live in the secret store and never enter Snapshots or logs

Signing in takes an email and password via `Action::SignInStremio`. The password
is wrapped in a `Password` type whose `Debug` implementation is `[REDACTED]` to
prevent accidental leakage in test failure outputs or debug logs. The password
is exchanged once with `https://api.strem.io/api/login` for an `authKey`.

The `authKey` is written directly to the OS keyring or owner-only file via
`host-secret` under `CredentialKind::StremioAuthKey`. At no point is the `authKey`
or password held in `State`, serialized into a `Snapshot`, or recorded in logs.
`Snapshot.protection` exposes only a boolean `stremio_held` so the client UI can
render sign-in status without accessing secrets.

Rejected, with reasons: **storing credentials in SQLite or plain settings** (violates
security boundary; credentials belong exclusively in the secret store); **passing
credentials through Snapshots** (Snapshots are broadcast to all connected IPC and
remote clients).

## 3. The `StremioApi` seam lives outside `host-core`

In keeping with ADR-0009 and ADR-0013, `host-core` contains only the `StremioApi`
trait and error definitions. The real network client `HttpStremio` lives in
`host-addon`, using blocking `ureq` calls with native platform TLS and trust
stores (schannel on Windows, OpenSSL on Linux).

In tests, `FixtureStremio` provides an in-memory mock that records calls and
simulates remote library states, auth rejections, and network failures deterministically.

Rejected, with reasons: **putting HTTP clients inside `host-core`** (would infect
core domain logic and tests with network runtimes and async baggage).

## 4. Merge is a pure decision surface

All synchronization and conflict resolution logic lives in
[`crates/host-core/src/sync.rs`](../../crates/host-core/src/sync.rs). The `merge`
function takes local `WatchProgress` records, an optional `RemoteItem`, an optional
canonical episode list for series, and the current timestamp — and returns a `Merged`
struct containing local changes to adopt and an updated `RemoteItem` to push.
It performs no I/O, spawns no threads, and cannot panic.

Rejected, with reasons: **intertwining HTTP requests with merge logic** (untestable,
error-prone, and prone to partial-state corruptions); **performing database writes
inside the merge routine** (`Host` retains ownership of state and store writes).

## 5. Timestamp conflict resolution in both directions

When both the local Host and the remote Stremio account hold progress for the same
Title or Video:
- If the remote `_mtime` (ISO-8601 UTC timestamp) is newer than the local entry's
  `updated_at`, the remote position and watched status are merged into local state.
- If the local `updated_at` is newer, the local progress is pushed to the account.
- If timestamps are identical, neither side is modified.

Timestamps from Stremio are parsed from ISO-8601 strings to millisecond epochs
using pure civil date conversion (Hinnant's algorithms) without depending on heavy
external date-time crates.

Rejected, with reasons: **always letting remote win** (would wipe out local progress
made offline); **always letting local win** (would overwrite progress made on other
Stremio devices like TVs or phones).

## 6. Watched bitfields are merged as bitwise unions

Stremio stores series episode watched state as a compressed bitfield string
formatted as `{anchor_video}:{anchor_length}:{bitfield}` where the bitfield is
compressed with zlib and encoded with base64.

Crucially:
- A progress position update must not overwrite or clear watched episodes.
- When merging series progress, watched states from local entries and the remote
  bitfield are unioned (OR'd).
- If the Addon's catalog drifts and changes total episode count, the bitfield is
  re-anchored using the canonical episode order so bit indices remain aligned
  to the correct episodes.

Rejected, with reasons: **treating watched status as a binary flag on the whole Title**
(destroys per-episode progress tracking); **ignoring the bitfield and only syncing
the last played position** (causes Stremio apps to mark earlier episodes as unwatched).

## 7. Lifecycle integration: open pulls, pause/stop/exit push, failures degrade gracefully

- **On open**: `HostHandle::pull_remote()` is invoked in a background thread on
  application launch. Any newer progress from the account is merged into the library
  and published as a Snapshot.
- **On pause and stop**: Any Video currently playing has its progress pushed to
  Stremio via `datastorePut`.
- **On exit**: Tauri's `RunEvent::Exit` hook calls `HostHandle::shutdown()`, which
  records the final playback position and pushes it to the account.
- **Graceful degradation**: Network drops, API timeouts, or server 5xx errors
  return non-fatal `SyncError`s. Playback and local library writes continue
  uninterrupted.

> **Amended (#455).** None of this runs under the Host's change lock. Pause,
> stop, a replaced or ended Stream and signing in *queue* a push or a pull on the
> background queue; the account is reached with the lock released, and the lock
> is taken again only to merge, against Watch progress as it is then. A Video
> that is loaded, or was played while the sync ran, keeps its own position. A
> result for an account signed out of meanwhile is dropped. A push carries the
> Title's entries as they stood when it became owed, one per Title waits, and
> exit finishes the waiting ones within 15 s, past which only the account's copy
> is behind: the position is in the store. A pull is abandoned.

## 8. The window's account surface: sync is implied by an account being held

#30's Rust half was reachable only from a test: no client had an Action for the
account, so a criterion written in terms of "signing in" had no owner-reachable
path. The surface now lands on the one Action surface every client shares
(ADR-0002), as two Actions and no more:

- `Action::SignInStremio { email, password }` — the window sends what is typed
  and pre-judges nothing. Whether a sign-in is *shaped* like one, and whether
  Stremio takes it, are the Host's answers (`invalid_stremio_login`,
  `sync_unavailable`, `sync`), shown where every refusal is shown. The sign-in
  form is `noValidate` for the same reason: the browser must not turn a wrong
  shape into a silent non-submit a person cannot read.
- `Action::SignOutStremio` — offered in place of the form once an account is
  held. It stops the Host talking to Stremio; progress already merged stays in
  the Library (ADR-0016 §2's promise that a Snapshot never carries a credential
  is unchanged: what travels is `stremio_held`, a boolean).

**Sync is not a switch.** The prototype branch had a separate
`set_stremio_sync`; the Host has none, and this decision keeps it that way.
`host-core` syncs whenever an account is held — the presence of the `authKey`
*is* "sync is on" — so a switch would be a second fact free to disagree with the
first, and a window showing "off" while the Host pushed would be lying.

Rejected, with reasons: **a `set_stremio_sync` Action** (a redundant bit with no
owner on the Host side to enforce it); **a window-local toggle** (this window
decides nothing — the Snapshot is the truth, ADR-0002).

**What the window says about sync status.** The single protection line — the one
place the Snapshot's credential facts are rendered — now covers both
credentials: where they live, whether a TMDB key is held, and whether a Stremio
account is signed in ("A Stremio account is signed in." or "No Stremio account
is signed in."). The line states the account fact and no more: whether a sync is
in flight, or when the last one ran, is not something it claims. There is no
separate sync-status field: the Host's only sync status is whether it holds the
account, and `stremio_held` already says it.

Rejected, with reasons: **a `lastSyncedAt` or in-flight indicator in the
Snapshot** (a new field that says more than the Host tracks, and one a stale
value makes a lie); **a window-local "synced" badge** (the window has no channel
the Host does not). A later ticket may add a status surface if a SyncError needs
to be shown somewhere a Snapshot already reaches; it is not needed to sign in,
sign out, or read whether sync is on.
