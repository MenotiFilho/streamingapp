# Architecture Decision Records

Read this index, then open only the ADRs of your subject. "What holds today" is
the rule in force now; the ADR has the reasons and the rejected alternatives.
Where an ADR was amended, the note under its title says by what.

States:

- **In force**: read the ADR as written (its own dated amendments included).
- **In part**: the listed ADRs changed something in it; read them with it.
- **Superseded**: the linked ADR replaces it; the old one is kept for its reasons.

A new ADR ([rules](../agents/domain.md#writing-an-adr)):

- About one page. Evidence and detail go in `docs/research/`; the ADR keeps the
  decision, why, and what was rejected.
- In the same change, add its line here, set the state of every ADR it changes,
  and put a note under that older ADR's title.

`.github/scripts/adr-index.sh` checks this file on every pull request.

## Foundations and licence

| ADR | What holds today | State |
| --- | --- | --- |
| [0001](0001-clean-room-rebuild-parked-harbor-fork.md) | A new codebase; the Harbor fork stays parked. | In force |
| [0004](0004-gpl3-with-stock-gpl-mpv.md) | The app is GPL-3.0-or-later and may link stock GPL mpv; AGPL addons are never bundled or hosted. | In force |
| [0006](0006-host-is-not-an-addon-v1.md) | The Host consumes Stremio addons and does not serve a manifest of its own. | In force |
| [0007](0007-stack-tauri-libmpv-wide-embed.md) | Desktop: Tauri 2 and React, libmpv linked in-process and owning the video surface. | In part [0046](0046-on-wayland-the-picture-is-a-layer-beneath-the-host.md) Wayland; [0057](0057-on-android-the-player-is-media3.md), [0058](0058-the-android-app-is-a-shell-over-the-same-host.md) Android |

## Host, Actions and Snapshots

| ADR | What holds today | State |
| --- | --- | --- |
| [0002](0002-host-authoritative-single-command-surface.md) | All state lives in the Host; every client uses one Action surface (bar the Data file); state leaves as Snapshots and answers. | In part [0055](0055-the-owners-data-goes-out-to-a-file-of-their-own.md) Data file; [0010](0010-an-answer-beside-the-snapshot-and-the-catalog-request-path.md) answers |
| [0005](0005-clients-browse-independently.md) | Each client browses on its own; what one is looking at is never shared, while Host state reaches all of them. | In part [0015](0015-watch-progress-the-library-and-resume.md) Watch progress |
| [0008](0008-thin-shell-and-one-action-surface.md) | `crates/` is the Host, shells are thin; one versioned envelope; validate, store, then update state, except for a play. | In part [0010](0010-an-answer-beside-the-snapshot-and-the-catalog-request-path.md) answers; [0062](0062-a-play-the-store-refuses-stands.md) |
| [0022](0022-questions-fetch-outside-the-change-lock.md) | A question resolves from a frozen view outside the change lock; changes are serialized and release it while asking Addons, TMDB or Stremio. | In part [0029](0029-the-library-is-the-stremio-account-collection.md), [0059](0059-signing-in-to-stremio-by-code.md) more questions; [0052](0052-a-stream-is-found-outside-the-change-lock.md) |
| [0023](0023-bounded-fan-out-inside-a-question.md) | `search_catalogs` and `find_streams` ask Addons on scoped threads, eight at a time, answering in configured order. | In part [0020](0020-tmdb-as-a-second-content-source.md) no prefixes; [0038](0038-the-title-cache-is-kept-on-disk-and-refreshed-behind-the-client.md) §4; [0050](0050-streams-are-told-as-each-addon-answers.md) |
| [0027](0027-a-control-that-waits-says-so.md) | A client draws its own wait and drops a second identical press, episode steps included; seek, chapter steps and Autocrop are never joined. | In part [0035](0035-the-remote-is-a-second-entry-of-the-windows-client.md) Remote code; [0060](0060-addons-are-kept-in-step-with-the-account.md) sync running; [0052](0052-a-stream-is-found-outside-the-change-lock.md) lock |
| [0055](0055-the-owners-data-goes-out-to-a-file-of-their-own.md) | Only the window writes or imports a Data file, the owner's own act; addresses and, if asked, credentials go into it. | In part [0060](0060-addons-are-kept-in-step-with-the-account.md) addresses; [0063](0063-account-profiles-are-chosen-in-the-host.md) |
| [0062](0062-a-play-the-store-refuses-stands.md) | A play whose Watch progress the store refuses still stands; every other refused change leaves state alone. | In force |

## Addons and Streams

| ADR | What holds today | State |
| --- | --- | --- |
| [0009](0009-blocking-fetcher-addon-identity-and-the-manifest-url.md) | The `Fetcher` blocks; Addons are keyed by manifest id; an address is secret, leaving only in a Data file or opted-in account sync. | In part [0010](0010-an-answer-beside-the-snapshot-and-the-catalog-request-path.md) cache hints; [0017](0017-pairing-and-the-wire-protocol.md), [0022](0022-questions-fetch-outside-the-change-lock.md) threads; [0055](0055-the-owners-data-goes-out-to-a-file-of-their-own.md), [0060](0060-addons-are-kept-in-step-with-the-account.md) exceptions |
| [0010](0010-an-answer-beside-the-snapshot-and-the-catalog-request-path.md) | A question is answered to its asker, not by Snapshot; catalog pages are cached in memory by their response's hints. | In part [0038](0038-the-title-cache-is-kept-on-disk-and-refreshed-behind-the-client.md) Titles; [0043](0043-the-marquee-design-system-supersedes-repertory.md) §4 search; [0044](0044-marquee-host-behaviors.md) disabled Addons; [0020](0020-tmdb-as-a-second-content-source.md) search; [0050](0050-streams-are-told-as-each-addon-answers.md) parts |
| [0012](0012-choosing-a-stream-the-provider-seam.md) | Streams of every enabled Addon that answers, grouped, never re-ranked, words verbatim; malformed ones dropped, unplayable ones refused when pressed. | In part [0020](0020-tmdb-as-a-second-content-source.md) ids; [0042](0042-the-torrent-engine-is-a-bundled-go-program-the-host-starts.md) torrents; [0050](0050-streams-are-told-as-each-addon-answers.md) order; [0044](0044-marquee-host-behaviors.md) disabled Addons |
| [0044](0044-marquee-host-behaviors.md) | A disabled Addon is kept but not asked; `switch_stream` changes Stream in place; subtitle delay is per Stream, size 25-300% in 5% steps. | In part [0048](0048-every-title-is-tmdbs.md) opening Titles |
| [0050](0050-streams-are-told-as-each-addon-answers.md) | `find_streams` tells each Addon's group as it answers, in arrival order; the Reply is still whole. | In force |
| [0052](0052-a-stream-is-found-outside-the-change-lock.md) | A Stream is found outside the change lock (plan, resolve, apply); the newest play wins; subtitles and episode lists likewise. | In force |
| [0060](0060-addons-are-kept-in-step-with-the-account.md) | With the owner's permission, off by default, each profile's Addons merge three ways with the Stremio account, addresses included. | In part [0063](0063-account-profiles-are-chosen-in-the-host.md) |

## Titles and metadata

| ADR | What holds today | State |
| --- | --- | --- |
| [0011](0011-opening-a-title-a-lenient-meta-answer.md) | Opening a Title is lenient: a sparse answer is still a Title; its logo is drawn where the Title is shown large. | In part [0020](0020-tmdb-as-a-second-content-source.md), [0048](0048-every-title-is-tmdbs.md) source; [0038](0038-the-title-cache-is-kept-on-disk-and-refreshed-behind-the-client.md) kept; [0054](0054-a-metadata-addon-can-be-the-metadata-source.md) no name; [0044](0044-marquee-host-behaviors.md) description |
| [0020](0020-tmdb-as-a-second-content-source.md) | TMDB gives Discover and Title metadata with a key; each Addon is asked in its declared id spelling, or IMDb ids when it declares none. | In part [0043](0043-the-marquee-design-system-supersedes-repertory.md) search; [0048](0048-every-title-is-tmdbs.md); [0054](0054-a-metadata-addon-can-be-the-metadata-source.md) source; [0061](0061-the-library-is-written-to-the-account.md) Library; [0049](0049-link-anime-ids-through-arm.md) anime ids |
| [0038](0038-the-title-cache-is-kept-on-disk-and-refreshed-behind-the-client.md) | Titles are kept on disk, fresh a day or a month, served stale while refreshed; read-ahead is limited. | In part [0011](0011-opening-a-title-a-lenient-meta-answer.md) #540 batch; [0020](0020-tmdb-as-a-second-content-source.md) retry; [0044](0044-marquee-host-behaviors.md) mark; [0054](0054-a-metadata-addon-can-be-the-metadata-source.md); [0058](0058-the-android-app-is-a-shell-over-the-same-host.md) Android; [0063](0063-account-profiles-are-chosen-in-the-host.md) |
| [0048](0048-every-title-is-tmdbs.md) | Every TMDB-linked Title is `tmdb:<id>` with no Addon; TMDB or the Metadata source supplies it, the card's Addon `meta` only as fallback. | In part [0054](0054-a-metadata-addon-can-be-the-metadata-source.md) source; [0061](0061-the-library-is-written-to-the-account.md) sync |
| [0049](0049-link-anime-ids-through-arm.md) | Anime ids link to TMDB through ARM, on opening and when migrating old Watch progress; misses are kept a week; Settings can switch it off. | In part [0048](0048-every-title-is-tmdbs.md) migration |
| [0054](0054-a-metadata-addon-can-be-the-metadata-source.md) | The owner may choose an Addon as Metadata source; TMDB is default and fallback, and identity stays `tmdb:<id>`. | In part [0063](0063-account-profiles-are-chosen-in-the-host.md) |

## Player and playback

| ADR | What holds today | State |
| --- | --- | --- |
| [0003](0003-mpv-owns-swapchain-host-owns-window.md) | HDR passthrough requires the Player to draw the video; desktop UI sits over it on Windows and layered Wayland, elsewhere mpv has its own window. | In part [0046](0046-on-wayland-the-picture-is-a-layer-beneath-the-host.md) Wayland; [0057](0057-on-android-the-player-is-media3.md) Android |
| [0013](0013-playing-a-stream-the-player-seam.md) | `Player` is a seam the Host samples; a Stream URL never enters a Snapshot, only a `find_streams` answer; a failed open is `idle`. | In part [0033](0033-the-playback-clock-is-projected.md) publishing; [0042](0042-the-torrent-engine-is-a-bundled-go-program-the-host-starts.md) torrents; [0046](0046-on-wayland-the-picture-is-a-layer-beneath-the-host.md); [0057](0057-on-android-the-player-is-media3.md); [0014](0014-the-full-control-set-one-telling-and-what-travels.md) `tell`; [0015](0015-watch-progress-the-library-and-resume.md) `open` |
| [0014](0014-the-full-control-set-one-telling-and-what-travels.md) | Every control is a `Telling` and travels in the Snapshot; Autocrop is manual; episode steps follow the same Addon and `bingeGroup`. | In part [0039](0039-specials-come-last-and-stand-apart.md), [0044](0044-marquee-host-behaviors.md), [0048](0048-every-title-is-tmdbs.md) episodes; [0041](0041-the-host-chooses-the-track.md) tracks; [0052](0052-a-stream-is-found-outside-the-change-lock.md) off lock; [0057](0057-on-android-the-player-is-media3.md) controls; [0054](0054-a-metadata-addon-can-be-the-metadata-source.md) episodes |
| [0021](0021-previous-episode-on-the-surface.md) | `previous_episode` mirrors `next_episode`; the Snapshot says season and episode, and the press answers whether a neighbour exists. | In part [0039](0039-specials-come-last-and-stand-apart.md) order; [0043](0043-the-marquee-design-system-supersedes-repertory.md) window; [0044](0044-marquee-host-behaviors.md), [0048](0048-every-title-is-tmdbs.md), [0054](0054-a-metadata-addon-can-be-the-metadata-source.md) source |
| [0024](0024-subtitle-appearance-is-a-preference.md) | Subtitle colour and size are preferences of each Account profile; authored ASS colour is never overridden. | In part [0035](0035-the-remote-is-a-second-entry-of-the-windows-client.md); [0044](0044-marquee-host-behaviors.md) §5 size; [0063](0063-account-profiles-are-chosen-in-the-host.md) |
| [0026](0026-the-stream-buffer-is-a-preference.md) | The Stream buffer is a Host preference bounded by seconds and megabytes, default 300 s and 512 MB, in memory only. | In part [0035](0035-the-remote-is-a-second-entry-of-the-windows-client.md); [0042](0042-the-torrent-engine-is-a-bundled-go-program-the-host-starts.md) torrents; [0058](0058-the-android-app-is-a-shell-over-the-same-host.md) Android |
| [0028](0028-the-seek-preview-is-a-second-silent-player.md) | The Seek preview is a second silent mpv, only for direct Streams with a known bitrate of 20 Mbps or less. | In part [0042](0042-the-torrent-engine-is-a-bundled-go-program-the-host-starts.md) torrents; [0057](0057-on-android-the-player-is-media3.md) Android |
| [0033](0033-the-playback-clock-is-projected.md) | A moving position publishes no Snapshot; clients project the clock from the last one. | In force |
| [0039](0039-specials-come-last-and-stand-apart.md) | Videos order numbered seasons then specials; no step or Up next crosses between the two. | In force |
| [0040](0040-autoplay-is-the-hosts-own-countdown.md) | Autoplay is the Host's 5 s countdown, holding on "Still watching?" after three unattended episodes. | In part [0052](0052-a-stream-is-found-outside-the-change-lock.md) §3, §6; [0044](0044-marquee-host-behaviors.md) #410 |
| [0041](0041-the-host-chooses-the-track.md) | The Host picks audio and subtitle Tracks by id from ordered language lists and the Hand pick. | In force |
| [0046](0046-on-wayland-the-picture-is-a-layer-beneath-the-host.md) | On Wayland a proxy in the Host puts mpv's window as a layer beneath; own window is the fallback. | In force |

## Torrents

| ADR | What holds today | State |
| --- | --- | --- |
| [0042](0042-the-torrent-engine-is-a-bundled-go-program-the-host-starts.md) | A bundled Go engine serves torrents over loopback; bounded disk cache, nothing outlives the Stream, no seeding, no Seek preview. | In part [0058](0058-the-android-app-is-a-shell-over-the-same-host.md) Android build and limits |

## Watch progress, Library and the Stremio account

| ADR | What holds today | State |
| --- | --- | --- |
| [0015](0015-watch-progress-the-library-and-resume.md) | Watch progress is per profile and Video, written while playing, published in Snapshots; `resume` takes the first playable Stream of an enabled Addon. | In part [0039](0039-specials-come-last-and-stand-apart.md) row; [0048](0048-every-title-is-tmdbs.md) ids; [0051](0051-removing-from-continue-watching-is-a-mark-on-watch-progress.md) menu; [0044](0044-marquee-host-behaviors.md) disabled Addons; [0063](0063-account-profiles-are-chosen-in-the-host.md) |
| [0016](0016-optional-stremio-account-sync.md) | Account sync is optional and on while signed in: newest wins, watched bits union, the key stays in the secret store. | In part [0048](0048-every-title-is-tmdbs.md) ids; [0055](0055-the-owners-data-goes-out-to-a-file-of-their-own.md); [0059](0059-signing-in-to-stremio-by-code.md) sign-in; [0060](0060-addons-are-kept-in-step-with-the-account.md) Addons; [0061](0061-the-library-is-written-to-the-account.md); [0063](0063-account-profiles-are-chosen-in-the-host.md) |
| [0029](0029-the-library-is-the-stremio-account-collection.md) | The Library is the account's collection, read as a question, one row per Title, its items never in a Snapshot. | In part [0048](0048-every-title-is-tmdbs.md) cards; [0061](0061-the-library-is-written-to-the-account.md) writes; [0044](0044-marquee-host-behaviors.md) #410 mark; [0063](0063-account-profiles-are-chosen-in-the-host.md) |
| [0051](0051-removing-from-continue-watching-is-a-mark-on-watch-progress.md) | Removing from Continue watching marks and rewinds Watch progress; "Mark as watched" uses the finished rule. | In force |
| [0059](0059-signing-in-to-stremio-by-code.md) | Stremio sign-in is by code, password as fallback; the code is secret; signing out is local, not ending Stremio's session. | In part [0063](0063-account-profiles-are-chosen-in-the-host.md) |
| [0061](0061-the-library-is-written-to-the-account.md) | The owner saves and removes Library Titles, from window or Remote; watching never saves; what was begun elsewhere joins Continue watching. | In part [0063](0063-account-profiles-are-chosen-in-the-host.md) |
| [0063](0063-account-profiles-are-chosen-in-the-host.md) | The account's profiles are chosen in the Host, one open for every client, PIN checked by Stremio; Watch progress, Addons and viewing preferences are a profile's. | In force |

## Remote and the wire

| ADR | What holds today | State |
| --- | --- | --- |
| [0017](0017-pairing-and-the-wire-protocol.md) | One port serves page and WebSocket; a single-use code pairs a Device, only its token digest is stored. | In part [0035](0035-the-remote-is-a-second-entry-of-the-windows-client.md) page build; [0045](0045-wire-questions-run-off-the-connection-thread.md) question threads |
| [0018](0018-the-remote-is-the-windows-equal.md) | The Remote can do all the window can, bar the Data file; its capability list is checked against the Action surface. | In part [0021](0021-previous-episode-on-the-surface.md) previous episode; [0035](0035-the-remote-is-a-second-entry-of-the-windows-client.md) page; [0055](0055-the-owners-data-goes-out-to-a-file-of-their-own.md) Data file |
| [0034](0034-the-remotes-system-back-unwinds-the-page.md) | The phone's Back unwinds the Remote through one history entry; at the foot, two presses leave, with no notice. | In force |
| [0035](0035-the-remote-is-a-second-entry-of-the-windows-client.md) | The Remote is a second Vite entry of the window's client: shared core and kit, built artifact committed and served at `/`. | In force |
| [0045](0045-wire-questions-run-off-the-connection-thread.md) | Wire questions run on four workers per connection; changes stay on the connection thread, in order. | In part [0050](0050-streams-are-told-as-each-addon-answers.md) §2; [0052](0052-a-stream-is-found-outside-the-change-lock.md) §4 liveness |

## Window: focus, input and design

| ADR | What holds today | State |
| --- | --- | --- |
| [0025](0025-focus-crosses-to-the-closest-control.md) | Inside a region focus goes to the lined-up control, else the closest; Up reaches the top strip last. | In part [0035](0035-the-remote-is-a-second-entry-of-the-windows-client.md) window only; [0053](0053-a-rows-horizontal-end-is-a-wall.md) row ends |
| [0030](0030-the-repertory-design-system-supersedes-velvet-curtains.md) | Replaced the Velvet Curtains design with Repertory. | Superseded [0043](0043-the-marquee-design-system-supersedes-repertory.md) |
| [0031](0031-motion-is-the-animation-layer.md) | Motion and CSS share no-bounce presets, springs for movement and short fades; reduced motion drops movement and keeps fades. | In part [0035](0035-the-remote-is-a-second-entry-of-the-windows-client.md) bundle; [0036](0036-both-kinds-at-once-a-steerable-feature-and-fitted-screens.md) hero; [0043](0043-the-marquee-design-system-supersedes-repertory.md) shapes |
| [0036](0036-both-kinds-at-once-a-steerable-feature-and-fitted-screens.md) | Search shows Movies and Series together; fitted screens scroll in panels; the hero rotates even under reduced motion, pausing while held. | In part [0043](0043-the-marquee-design-system-supersedes-repertory.md) Discover, hero, dock, row ends |
| [0037](0037-focus-is-an-input-modality.md) | Arrows and the pad draw focus and reveal it; a pointer draws none; Tab shows a ring without entering navigation. | In force |
| [0043](0043-the-marquee-design-system-supersedes-repertory.md) | Marquee is the design (`docs/design-system.md`): side rail, white focus, lavender accent, grids behind See all; search asks Addons and TMDB at once. | In part [0054](0054-a-metadata-addon-can-be-the-metadata-source.md) Discover over an Addon; [0036](0036-both-kinds-at-once-a-steerable-feature-and-fitted-screens.md) #512 hero |
| [0053](0053-a-rows-horizontal-end-is-a-wall.md) | Right at the end of a row is a wall; a poster grid wraps to the next line. | In force |

## Android TV

| ADR | What holds today | State |
| --- | --- | --- |
| [0056](0056-each-tv-is-a-host-of-its-own.md) | Each TV runs the whole Host, in Full mode or Receiver mode (no WebView, driven by a Remote). | In part [0063](0063-account-profiles-are-chosen-in-the-host.md) |
| [0057](0057-on-android-the-player-is-media3.md) | On Android the Player is Media3; a Player says which controls it has, and clients draw only those. | In force |
| [0058](0058-the-android-app-is-a-shell-over-the-same-host.md) | Android is a Kotlin shell over `host-shell`; under 2 GB / from 2 GB: Stream buffer 64/128 MB, Torrent cache 256/512 MB. | In force |

## Packaging, tests and conformance

| ADR | What holds today | State |
| --- | --- | --- |
| [0019](0019-live-conformance-read-only-against-real-addons.md) | `live_check` is a read-only run against real addons that reports and never fails on third-party content. | In force |
| [0032](0032-the-windows-tests-assert-decisions-not-markup.md) | Window tests assert decisions, not markup; CSS is read as text in two locks only. | In part [0035](0035-the-remote-is-a-second-entry-of-the-windows-client.md) Remote suites; [0043](0043-the-marquee-design-system-supersedes-repertory.md) tokens |
| [0047](0047-linux-ships-as-a-flatpak.md) | Linux ships as a Flatpak; the Windows installer can be cross-built from Linux. | In force |
