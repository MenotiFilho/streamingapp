//! Ticket #415 acceptance tests: every Title is TMDB's, whatever Catalog it
//! came from.

use std::sync::{Arc, Mutex};

use host_core::{
    Action, AddonId, AddonProvider, CachedTitle, CodeRead, FetchError, FixtureClock,
    FixtureFetcher, FixturePlayer, Host, InMemorySecretStore, InMemoryStore, LibraryMeta, Provider,
    SecretBackend, SignInCode, StremioApi, SyncError, Title, TitleKey, TitleLink, TitleSource,
    Video, ACTION_VERSION,
};

const CINEMETA: &str = "https://v3-cinemeta.strem.io/manifest.json";
const SECOND: &str = "https://second.example.org/manifest.json";
const NO_META: &str = "https://nometa.example.org/manifest.json";
const CINEMETA_MOVIE: &str = "https://v3-cinemeta.strem.io/meta/movie/tt0133093.json";
const CINEMETA_MOVIE_UNMAPPED: &str = "https://v3-cinemeta.strem.io/meta/movie/tt9999999.json";
const CINEMETA_SERIES_MISMATCH: &str = "https://v3-cinemeta.strem.io/meta/series/tt0133093.json";
const CINEMETA_SERIES_EPISODE: &str =
    "https://v3-cinemeta.strem.io/meta/series/tt0903747%3A1%3A1.json";

const TMDB_KEY: &str = "0123456789abcdef0123456789abcdef";
const TMDB_FIND_MOVIE: &str =
    "https://api.themoviedb.org/3/find/tt0133093?external_source=imdb_id&api_key=0123456789abcdef0123456789abcdef";
const TMDB_FIND_UNMAPPED: &str =
    "https://api.themoviedb.org/3/find/tt9999999?external_source=imdb_id&api_key=0123456789abcdef0123456789abcdef";
const TMDB_MOVIE_603: &str =
    "https://api.themoviedb.org/3/movie/603?append_to_response=images&include_image_language=en,null&api_key=0123456789abcdef0123456789abcdef";
const TMDB_TV_1396: &str = concat!(
    "https://api.themoviedb.org/3/tv/1396?append_to_response=images,",
    "season/0,season/1,season/2,season/3,season/4,season/5,season/6,season/7,",
    "season/8,season/9,season/10,season/11,season/12,season/13,season/14,season/15,",
    "season/16,season/17,season/18",
    "&include_image_language=en,null",
    "&api_key=0123456789abcdef0123456789abcdef",
);
const TMDB_FIND_SERIES: &str =
    "https://api.themoviedb.org/3/find/tt0903747?external_source=imdb_id&api_key=0123456789abcdef0123456789abcdef";
const TMDB_EXTERNAL_IDS_MOVIE: &str =
    "https://api.themoviedb.org/3/movie/603/external_ids?api_key=0123456789abcdef0123456789abcdef";
const TMDB_FIND_SERIES_BODY: &str = include_str!("fixtures/tmdb-find-bb.json");
const TMDB_TV_DETAILS_APPENDED: &str = include_str!("fixtures/tmdb-tv-details-appended.json");

const CINEMETA_MANIFEST: &str = include_str!("fixtures/cinemeta-manifest.json");
const MOVIE_BODY: &str = include_str!("fixtures/cinemeta-meta-movie.json");
const TMDB_FIND_MOVIE_BODY: &str = include_str!("fixtures/tmdb-find-matrix.json");
const TMDB_MOVIE_DETAILS: &str = include_str!("fixtures/tmdb-movie-details.json");

fn second_manifest() -> String {
    r#"{"id":"org.example.second","name":"Second","version":"1.0.0",
        "resources":["meta",{"name":"stream","types":["movie","series"],"idPrefixes":["tt"]}],
        "types":["movie","series"],"catalogs":[]}"#
        .to_owned()
}

fn no_meta_manifest() -> String {
    r#"{"id":"org.example.nometa","name":"NoMeta","version":"1.0.0",
        "resources":[{"name":"stream","types":["movie","series"],"idPrefixes":["tmdb:"]}],
        "types":["movie","series"],"catalogs":[]}"#
        .to_owned()
}

fn action(body: serde_json::Value) -> Action {
    let envelope = serde_json::json!({ "version": ACTION_VERSION, "action": body });
    Action::parse(&envelope.to_string()).expect("action parses")
}

fn open(addon: &str, r#type: &str, id: &str) -> Action {
    action(serde_json::json!({
        "type": "open_title",
        "addon": addon,
        "title": { "type": r#type, "id": id },
    }))
}

fn open_discovered(id: u32, kind: &str) -> Action {
    action(serde_json::json!({
        "type": "open_discovered_title",
        "key": { "kind": "tmdb", "id": id },
        "kind": kind,
    }))
}

fn host_over(
    store: Arc<InMemoryStore>,
    fetcher: Arc<FixtureFetcher>,
    clock: Arc<FixtureClock>,
    tmdb_key: Option<&str>,
) -> Host {
    let provider: Arc<dyn Provider> = Arc::new(AddonProvider::new(fetcher.clone()));
    let mut host = Host::new(
        store,
        fetcher,
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
        provider,
        Arc::new(FixturePlayer::new()),
        clock,
    )
    .expect("host starts");
    if let Some(key) = tmdb_key {
        host.dispatch(action(serde_json::json!({
            "type": "set_tmdb_key",
            "key": key,
        })))
        .expect("key sets");
    }
    host
}

fn add_addon(host: &mut Host, url: &str) {
    host.dispatch(action(
        serde_json::json!({ "type": "add_addon", "url": url }),
    ))
    .expect("addon adds");
}

fn opened(host: &mut Host, req: Action) -> Title {
    host.dispatch(req)
        .expect("open succeeds")
        .title()
        .expect("answer carries a Title")
        .clone()
}

#[derive(Default)]
struct RecordingStremio {
    put_ids: Mutex<Vec<String>>,
    library_calls: Mutex<Vec<Option<Vec<String>>>>,
}

impl StremioApi for RecordingStremio {
    fn login(&self, _email: &str, _password: &str) -> Result<String, SyncError> {
        Ok("auth-key".to_owned())
    }

    fn library(
        &self,
        _auth_key: &str,
        ids: Option<&[String]>,
    ) -> Result<Vec<serde_json::Value>, SyncError> {
        self.library_calls
            .lock()
            .expect("not poisoned")
            .push(ids.map(|s| s.to_vec()));
        Ok(Vec::new())
    }

    fn library_meta(&self, _auth_key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        Ok(Vec::new())
    }

    fn put_library(&self, _auth_key: &str, items: &[serde_json::Value]) -> Result<(), SyncError> {
        for item in items {
            if let Some(id) = item.get("_id").and_then(|v| v.as_str()) {
                self.put_ids
                    .lock()
                    .expect("not poisoned")
                    .push(id.to_owned());
            }
        }
        Ok(())
    }

    fn create_code(&self) -> Result<SignInCode, SyncError> {
        unimplemented!("no test here signs in by code")
    }

    fn read_code(&self, _code: &str) -> Result<CodeRead, SyncError> {
        unimplemented!("no test here signs in by code")
    }

    fn user(&self, _: &str) -> Result<host_core::AccountUser, SyncError> {
        Ok(host_core::AccountUser {
            id: "user-1".to_owned(),
            can_manage_addons: true,
            email: None,
            avatar: None,
            profile_name: None,
            additional_profile: false,
            main_id: None,
        })
    }

    fn addon_collection(&self, _auth_key: &str) -> Result<Vec<serde_json::Value>, SyncError> {
        Ok(Vec::new())
    }

    fn set_addon_collection(
        &self,
        _auth_key: &str,
        _entries: &[serde_json::Value],
    ) -> Result<(), SyncError> {
        Ok(())
    }
}

#[test]
fn opening_from_two_addons_and_discover_is_one_identical_title() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(SECOND, second_manifest())
            .serving(TMDB_FIND_MOVIE, TMDB_FIND_MOVIE_BODY)
            .serving(TMDB_MOVIE_603, TMDB_MOVIE_DETAILS),
    );
    let mut host = host_over(
        store.clone(),
        fetcher.clone(),
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut host, CINEMETA);
    add_addon(&mut host, SECOND);

    let from_cinemeta = opened(&mut host, open("com.linvo.cinemeta", "movie", "tt0133093"));
    let from_second = opened(&mut host, open("org.example.second", "movie", "tt0133093"));
    let from_discover = opened(&mut host, open_discovered(603, "movie"));

    assert_eq!(from_cinemeta, from_second);
    assert_eq!(from_cinemeta, from_discover);
    assert_eq!(from_cinemeta.id, "tmdb:603");
    assert_eq!(from_cinemeta.key, TitleKey::Tmdb { id: 603 });
    assert_eq!(from_cinemeta.addon, None);
    assert_eq!(
        fetcher
            .asked()
            .iter()
            .filter(|url| url.as_str() == TMDB_FIND_MOVIE)
            .count(),
        1,
        "only the first open asks /find"
    );
    assert_eq!(
        fetcher
            .asked()
            .iter()
            .filter(|url| url.as_str() == TMDB_MOVIE_603)
            .count(),
        1,
        "subsequent opens hit the same TMDB cache entry"
    );
    assert_eq!(
        store.persisted_title_links(),
        vec![TitleLink {
            r#type: "movie".to_owned(),
            source_id: "tt0133093".to_owned(),
            tmdb_id: 603,
            tmdb_season: None,
        }]
    );
}

#[test]
fn link_persists_across_restart_and_opens_when_addon_is_gone_disabled_or_without_meta() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(NO_META, no_meta_manifest())
            .serving(TMDB_FIND_MOVIE, TMDB_FIND_MOVIE_BODY)
            .serving(TMDB_MOVIE_603, TMDB_MOVIE_DETAILS),
    );
    let mut host = host_over(
        store.clone(),
        fetcher.clone(),
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut host, CINEMETA);
    add_addon(&mut host, NO_META);

    // First open learns the link.
    let first = opened(&mut host, open("com.linvo.cinemeta", "movie", "tt0133093"));
    assert_eq!(first.id, "tmdb:603");

    // Disable Cinemeta, then restart a fresh Host with NO cached Title copy —
    // only the kept link survives.
    let empty_cache_store =
        Arc::new(InMemoryStore::new().holding_title_links(store.persisted_title_links()));
    let fetcher2 = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(NO_META, no_meta_manifest())
            .serving(TMDB_MOVIE_603, TMDB_MOVIE_DETAILS),
    );
    let mut host2 = host_over(
        empty_cache_store,
        fetcher2.clone(),
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    // Source Addon completely gone:
    let from_gone = opened(&mut host2, open("org.example.gone", "movie", "tt0133093"));
    assert_eq!(from_gone.id, "tmdb:603");

    // Source Addon without `meta`:
    add_addon(&mut host2, NO_META);
    let from_no_meta = opened(&mut host2, open("org.example.nometa", "movie", "tt0133093"));
    assert_eq!(from_no_meta.id, "tmdb:603");

    // Source Addon disabled:
    add_addon(&mut host2, CINEMETA);
    host2
        .dispatch(action(serde_json::json!({
            "type": "set_addon_enabled",
            "addon": "com.linvo.cinemeta",
            "enabled": false,
        })))
        .expect("disable works");
    let from_disabled = opened(&mut host2, open("com.linvo.cinemeta", "movie", "tt0133093"));
    assert_eq!(from_disabled.id, "tmdb:603");

    assert!(
        !fetcher2.asked().iter().any(|url| url.contains("/find/")),
        "a kept link never asks /find again: {:?}",
        fetcher2.asked()
    );
}

#[test]
fn type_mismatch_and_tt_episode_id_fall_back_rather_than_linking_wrong_record() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(TMDB_FIND_MOVIE, TMDB_FIND_MOVIE_BODY)
            .serving(
                CINEMETA_SERIES_MISMATCH,
                r#"{"meta":{"id":"tt0133093","type":"series","name":"Wrongly a series"}}"#,
            )
            .serving(
                CINEMETA_SERIES_EPISODE,
                r#"{"meta":{"id":"tt0903747:1:1","type":"series","name":"Episode as title"}}"#,
            ),
    );
    let mut host = host_over(
        store.clone(),
        fetcher.clone(),
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut host, CINEMETA);

    // Addon calls a TMDB movie a "series": /find has movie_results=[603],
    // tv_results=[] -> falls back and keeps NO link.
    let mismatch = opened(&mut host, open("com.linvo.cinemeta", "series", "tt0133093"));
    assert_eq!(mismatch.name, "Wrongly a series");
    assert_eq!(
        mismatch.key,
        TitleKey::Addon {
            addon: host_core::AddonId::parse("com.linvo.cinemeta").expect("id"),
            id: "tt0133093".to_owned(),
        }
    );
    assert!(store.persisted_title_links().is_empty());

    // tt episode id skips /find entirely and falls back.
    let episode = opened(
        &mut host,
        open("com.linvo.cinemeta", "series", "tt0903747:1:1"),
    );
    assert_eq!(episode.name, "Episode as title");
    assert!(
        !fetcher
            .asked()
            .iter()
            .any(|url| url.contains("tt0903747:1:1") && url.contains("themoviedb")),
        "tt episode id must not hit TMDB /find"
    );
}

#[test]
fn no_tmdb_record_falls_back_through_addon_meta_then_kept_copy_then_preview() {
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(
                TMDB_FIND_UNMAPPED,
                r#"{"movie_results":[],"tv_results":[]}"#,
            )
            .serving(
                CINEMETA_MOVIE_UNMAPPED,
                r#"{"meta":{"id":"tt9999999","type":"movie","name":"Indie Film"}}"#,
            ),
    );
    let mut host = host_over(
        Arc::new(InMemoryStore::new()),
        fetcher,
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut host, CINEMETA);

    // 1. Addon meta answers and is cached as unmapped.
    let from_addon = opened(&mut host, open("com.linvo.cinemeta", "movie", "tt9999999"));
    assert_eq!(from_addon.name, "Indie Film");

    // 2. Preview fallback when Addon is gone and no copy is kept.
    let mut bare_host = host_over(
        Arc::new(InMemoryStore::new()),
        Arc::new(FixtureFetcher::new().serving(
            TMDB_FIND_UNMAPPED,
            r#"{"movie_results":[],"tv_results":[]}"#,
        )),
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    let from_preview = opened(
        &mut bare_host,
        action(serde_json::json!({
            "type": "open_title",
            "addon": "org.example.gone",
            "title": { "type": "series", "id": "tt9999999" },
            "preview": {
                "id": "wrong-id",
                "type": "movie",
                "name": "Catalog Fallback Series\u{0007}",
                "poster": "https://img.example.org/p.jpg",
                "posterShape": null,
                "background": null,
                "releaseInfo": "2024",
                "imdbRating": null,
                "genres": ["Drama"],
                "description": "From card"
            }
        })),
    );
    assert_eq!(
        from_preview.id, "tt9999999",
        "preview cannot rename the Title"
    );
    assert_eq!(from_preview.r#type, "series");
    assert!(
        from_preview.videos.is_empty(),
        "a series fallback with no known Videos opens cleanly"
    );
    assert_eq!(
        from_preview.poster.as_deref(),
        Some("https://img.example.org/p.jpg")
    );
    assert_eq!(from_preview.release_info.as_deref(), Some("2024"));
    assert_eq!(
        from_preview.name, "tt9999999",
        "control chars drop the name back to id"
    );
}

#[test]
fn tmdb_outage_keeps_known_link_identity_and_never_caches_unlinked_fallback() {
    // Case 1: link known, NO kept TMDB copy, TMDB down -> fallback keeps tmdb:603 identity.
    let store = Arc::new(InMemoryStore::new().holding_title_links(vec![TitleLink {
        r#type: "movie".to_owned(),
        source_id: "tt0133093".to_owned(),
        tmdb_id: 603,
        tmdb_season: None,
    }]));
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(CINEMETA_MOVIE, MOVIE_BODY)
            .failing(TMDB_MOVIE_603, FetchError::Status { status: 503 }),
    );
    let mut host = host_over(
        store,
        fetcher,
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut host, CINEMETA);

    let fallback = opened(&mut host, open("com.linvo.cinemeta", "movie", "tt0133093"));
    assert_eq!(fallback.key, TitleKey::Tmdb { id: 603 });
    assert_eq!(fallback.id, "tmdb:603");
    assert_eq!(fallback.addon, None);

    // Case 2: link NOT known, TMDB down -> fallback shown, NOT cached as unmapped,
    // so when TMDB recovers the next open retries /find and maps it.
    let unlinked_store = Arc::new(InMemoryStore::new());
    let down_fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(CINEMETA_MOVIE, MOVIE_BODY)
            .failing(TMDB_FIND_MOVIE, FetchError::Status { status: 503 }),
    );
    let mut down_host = host_over(
        unlinked_store.clone(),
        down_fetcher,
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut down_host, CINEMETA);

    let during_outage = opened(
        &mut down_host,
        open("com.linvo.cinemeta", "movie", "tt0133093"),
    );
    assert_eq!(during_outage.id, "tt0133093");
    assert!(
        unlinked_store.persisted_titles().is_empty(),
        "TMDB outage fallback must not be cached as unmapped"
    );

    let up_fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(TMDB_FIND_MOVIE, TMDB_FIND_MOVIE_BODY)
            .serving(TMDB_MOVIE_603, TMDB_MOVIE_DETAILS),
    );
    let mut recovered = host_over(
        unlinked_store,
        up_fetcher,
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut recovered, CINEMETA);
    let after_recovery = opened(
        &mut recovered,
        open("com.linvo.cinemeta", "movie", "tt0133093"),
    );
    assert_eq!(after_recovery.id, "tmdb:603");
}

#[test]
fn tmdb_neighbour_video_reads_title_cache_before_tmdb() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(TMDB_FIND_SERIES, TMDB_FIND_SERIES_BODY)
            .serving(TMDB_TV_1396, TMDB_TV_DETAILS_APPENDED),
    );
    let mut host = host_over(
        store.clone(),
        fetcher,
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut host, CINEMETA);
    // Warm the Title cache.
    opened(&mut host, open("com.linvo.cinemeta", "series", "tt0903747"));

    // Now start a second Host over the SAME store with NO TMDB fixtures at all.
    let offline_fetcher = Arc::new(FixtureFetcher::new());
    let mut offline_host = host_over(
        store,
        offline_fetcher.clone(),
        Arc::new(FixtureClock::new()),
        None,
    );
    // Playing S1E1 and stepping next_episode works strictly from the cache.
    offline_host
        .dispatch(action(serde_json::json!({
            "type": "play_stream",
            "video": { "type": "series", "id": "tmdb:1396:1:1" },
            "addon": "com.linvo.cinemeta",
            "title": {
                "addon": null,
                "id": "tmdb:1396",
                "type": "series",
                "name": "Breaking Bad",
                "poster": null,
                "background": null,
            },
            "stream": {
                "name": "1080p",
                "playback": { "kind": "direct", "url": "https://cdn.example.org/s1e1.mkv" }
            }
        })))
        .expect("play starts");
    let step = offline_host.dispatch(action(serde_json::json!({ "type": "next_episode" })));
    // It reached continuity (no Addon configured for streams) rather than
    // failing to find the next episode on TMDB!
    assert!(
        matches!(step, Err(host_core::ActionError::NoNextEpisode { ref detail }) if detail.contains("no enabled Addon") || detail.contains("tmdb:1396:1:2")),
        "cache supplied next episode without hitting TMDB: {step:?}"
    );
    assert!(
        offline_fetcher.asked().is_empty(),
        "zero network calls when stepping from the cached Title"
    );
}

#[test]
fn snapshot_aliases_expose_kept_links_in_both_directions() {
    let store = Arc::new(InMemoryStore::new().holding_title_links(vec![TitleLink {
        r#type: "movie".to_owned(),
        source_id: "tt0133093".to_owned(),
        tmdb_id: 603,
        tmdb_season: None,
    }]));
    let mut host = host_over(
        store,
        Arc::new(FixtureFetcher::new()),
        Arc::new(FixtureClock::new()),
        None,
    );
    host.dispatch(action(serde_json::json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": "tmdb:603" },
        "addon": "com.linvo.cinemeta",
        "title": {
            "addon": null,
            "id": "tmdb:603",
            "type": "movie",
            "name": "The Matrix",
            "poster": null,
            "background": null,
        },
        "stream": {
            "name": "1080p",
            "playback": { "kind": "direct", "url": "https://cdn.example.org/matrix.mkv" }
        }
    })))
    .expect("play starts");

    let snapshot = host.snapshot();
    assert_eq!(snapshot.watch_progress[0].aliases, vec!["tt0133093"]);
    assert_eq!(snapshot.continue_watching[0].aliases, vec!["tt0133093"]);
}

#[test]
fn streams_reuse_kept_link_without_calling_external_ids_and_push_uses_imdb_id() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(SECOND, second_manifest())
            .serving(NO_META, no_meta_manifest())
            .serving(TMDB_FIND_MOVIE, TMDB_FIND_MOVIE_BODY)
            .serving(TMDB_MOVIE_603, TMDB_MOVIE_DETAILS)
            .serving(
                "https://second.example.org/stream/movie/tt0133093.json",
                r#"{"streams":[]}"#,
            )
            .serving(
                "https://nometa.example.org/stream/movie/tmdb%3A603.json",
                r#"{"streams":[]}"#,
            ),
    );
    let stremio = Arc::new(RecordingStremio::default());
    let provider: Arc<dyn Provider> = Arc::new(AddonProvider::new(fetcher.clone()));
    let mut host = Host::new(
        store,
        fetcher.clone(),
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
        provider,
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("host starts")
    .with_stremio(stremio.clone());

    host.dispatch(action(
        serde_json::json!({ "type": "set_tmdb_key", "key": TMDB_KEY }),
    ))
    .expect("key sets");
    add_addon(&mut host, SECOND);
    add_addon(&mut host, NO_META);
    host.dispatch(action(serde_json::json!({
        "type": "sign_in_stremio",
        "email": "a@example.org",
        "password": "pw",
    })))
    .expect("sign in");

    // Open learns tt0133093 <-> tmdb:603.
    let title = opened(&mut host, open("org.example.second", "movie", "tt0133093"));
    assert_eq!(title.id, "tmdb:603");

    // FindStreams asks `second` by tt0133093 and `nometa` by tmdb:603, with ZERO /external_ids hop.
    host.dispatch(action(serde_json::json!({
        "type": "find_streams",
        "video": { "type": "movie", "id": "tmdb:603" },
    })))
    .expect("find_streams succeeds");
    assert!(
        !fetcher
            .asked()
            .iter()
            .any(|url| url == TMDB_EXTERNAL_IDS_MOVIE),
        "kept link avoids /external_ids round trip: {:?}",
        fetcher.asked()
    );
    assert!(
        fetcher
            .asked()
            .iter()
            .any(|url| url.ends_with("/stream/movie/tt0133093.json")),
        "tt-only Addon gets tt spelling"
    );
    assert!(
        fetcher
            .asked()
            .iter()
            .any(|url| url.ends_with("/stream/movie/tmdb%3A603.json")),
        "tmdb-only Addon gets tmdb spelling"
    );

    // Play and stop under tmdb:603: push_title maps back to tt0133093 and NEVER pushes a tmdb: id.
    host.dispatch(action(serde_json::json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": "tmdb:603" },
        "addon": "org.example.nometa",
        "title": {
            "addon": null,
            "id": "tmdb:603",
            "type": "movie",
            "name": "The Matrix",
            "poster": null,
            "background": null,
        },
        "stream": {
            "name": "1080p",
            "playback": { "kind": "direct", "url": "https://cdn.example.org/matrix.mkv" }
        }
    })))
    .expect("play starts");
    host.dispatch(action(serde_json::json!({ "type": "stop_playback" })))
        .expect("stop");
    host.sync();

    let put_ids = stremio.put_ids.lock().expect("not poisoned").clone();
    assert_eq!(
        put_ids,
        vec!["tt0133093"],
        "must push under kept tt id, never a tmdb: id"
    );
}

#[test]
fn link_known_tmdb_down_addon_answers_progress_kept_then_tmdb_back_is_one_entry() {
    let store = Arc::new(
        InMemoryStore::new().holding_title_links(vec![TitleLink::whole(
            "series",
            "tt0903747",
            host_core::TmdbId(1396),
        )]),
    );
    let addon_series_meta = serde_json::json!({
        "meta": {
            "id": "tt0903747",
            "type": "series",
            "name": "Breaking Bad",
            "videos": [
                {
                    "id": "tt0903747:1:1",
                    "title": "Pilot",
                    "season": 1,
                    "episode": 1
                },
                {
                    "id": "tt0903747:bonus",
                    "title": "Bonus"
                }
            ]
        }
    })
    .to_string();
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(SECOND, second_manifest())
            .serving(NO_META, no_meta_manifest())
            .serving(
                "https://second.example.org/meta/series/tt0903747.json",
                addon_series_meta,
            )
            .serving(
                "https://second.example.org/stream/series/tt0903747%3A1%3A1.json",
                r#"{"streams":[]}"#,
            )
            .serving(
                "https://nometa.example.org/stream/series/tmdb%3A1396%3A1%3A1.json",
                r#"{"streams":[]}"#,
            )
            .failing(TMDB_TV_1396, FetchError::Status { status: 503 }),
    );
    let mut host = host_over(
        store.clone(),
        fetcher.clone(),
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut host, SECOND);
    add_addon(&mut host, NO_META);

    // Link known, TMDB down, Addon answers: Title gets TMDB identity and its
    // numbered Videos are respelled to `tmdb:<id>:<s>:<e>`; unnumbered stay.
    let fallback = opened(&mut host, open("org.example.second", "series", "tt0903747"));
    assert_eq!(fallback.key, TitleKey::Tmdb { id: 1396 });
    assert_eq!(fallback.id, "tmdb:1396");
    assert_eq!(fallback.addon, None);
    assert_eq!(fallback.videos.len(), 2);
    assert_eq!(fallback.videos[0].id, "tmdb:1396:1:1");
    assert_eq!(fallback.videos[1].id, "tt0903747:bonus");

    // Streams from that fallback Title reach Addons in their declared spellings.
    host.dispatch(action(serde_json::json!({
        "type": "find_streams",
        "video": { "type": "series", "id": &fallback.videos[0].id },
    })))
    .expect("find_streams succeeds");
    assert!(fetcher
        .asked()
        .iter()
        .any(|url| url.ends_with("/stream/series/tt0903747%3A1%3A1.json")));
    assert!(fetcher
        .asked()
        .iter()
        .any(|url| url.ends_with("/stream/series/tmdb%3A1396%3A1%3A1.json")));

    // Play the fallback episode so progress is kept.
    host.dispatch(action(serde_json::json!({
        "type": "play_stream",
        "video": { "type": "series", "id": &fallback.videos[0].id },
        "addon": "org.example.nometa",
        "title": {
            "addon": null,
            "id": &fallback.id,
            "type": "series",
            "name": "Breaking Bad",
            "poster": null,
            "background": null,
        },
        "stream": {
            "name": "1080p",
            "playback": { "kind": "direct", "url": "https://cdn.example.org/bb-1-1.mkv" }
        }
    })))
    .expect("play starts from fallback");
    host.dispatch(action(serde_json::json!({ "type": "stop_playback" })))
        .expect("stop");

    // TMDB comes back: reopen and play the same episode — still one entry.
    let fetcher_back = Arc::new(
        FixtureFetcher::new()
            .serving(TMDB_TV_1396, TMDB_TV_DETAILS_APPENDED)
            .serving(NO_META, no_meta_manifest()),
    );
    let mut host_back = host_over(
        store,
        fetcher_back,
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );
    add_addon(&mut host_back, NO_META);
    let live = opened(
        &mut host_back,
        open("org.example.second", "series", "tt0903747"),
    );
    assert_eq!(live.id, "tmdb:1396");
    assert_eq!(live.videos[0].id, "tmdb:1396:1:1");
    host_back
        .dispatch(action(serde_json::json!({
            "type": "play_stream",
            "video": { "type": "series", "id": &live.videos[0].id },
            "addon": "org.example.nometa",
            "title": {
                "addon": null,
                "id": &live.id,
                "type": "series",
                "name": "Breaking Bad",
                "poster": null,
                "background": null,
            },
            "stream": {
                "name": "1080p",
                "playback": { "kind": "direct", "url": "https://cdn.example.org/bb-1-1.mkv" }
            }
        })))
        .expect("play starts from TMDB record");
    assert_eq!(
        host_back.snapshot().watch_progress.len(),
        1,
        "fallback and TMDB record share one Watch progress entry"
    );
}

#[test]
fn legacy_tmdb_keyed_cached_copy_learns_link_and_answers_under_tmdb_identity() {
    let legacy = CachedTitle {
        title: Title {
            addon: Some(AddonId::parse("org.example.second").expect("addon id")),
            id: "tt0903747".to_owned(),
            key: TitleKey::Tmdb { id: 1396 },
            r#type: "series".to_owned(),
            name: "Breaking Bad".to_owned(),
            poster: None,
            background: None,
            logo: None,
            description: None,
            release_info: None,
            runtime: None,
            imdb_rating: None,
            genres: Vec::new(),
            videos: vec![Video {
                id: "tt0903747:1:1".to_owned(),
                name: Some("Pilot".to_owned()),
                season: Some(1),
                episode: Some(1),
                thumbnail: None,
                air_date: None,
                description: None,
            }],
            ratings: Vec::new(),
            certification: None,
            tagline: None,
            cast: Vec::new(),
            directors: Vec::new(),
            writers: Vec::new(),
        },
        read_at: 0,
        source: TitleSource::Both,
        status: None,
        next_episode: None,
    };
    let store = Arc::new(InMemoryStore::new().holding_titles(vec![legacy]));
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(SECOND, second_manifest())
            .serving(
                "https://second.example.org/stream/series/tt0903747%3A1%3A1.json",
                r#"{"streams":[]}"#,
            ),
    );
    let mut host = host_over(
        store.clone(),
        fetcher.clone(),
        Arc::new(FixtureClock::new().at(1_000)),
        Some(TMDB_KEY),
    );

    // Link was learned on Host load and persisted even with no network.
    assert_eq!(
        store.persisted_title_links(),
        vec![TitleLink::whole(
            "series",
            "tt0903747",
            host_core::TmdbId(1396)
        )]
    );

    // Opening while fresh answers under the TMDB identity with Videos respelled.
    let title = opened(&mut host, open("org.example.second", "series", "tt0903747"));
    assert_eq!(title.key, TitleKey::Tmdb { id: 1396 });
    assert_eq!(title.id, "tmdb:1396");
    assert_eq!(title.addon, None);
    assert_eq!(title.videos[0].id, "tmdb:1396:1:1");
    assert!(
        fetcher.asked().is_empty(),
        "fresh legacy copy must not hit the network: {:?}",
        fetcher.asked()
    );

    // Streams use the learned link without calling /external_ids.
    add_addon(&mut host, SECOND);
    host.dispatch(action(serde_json::json!({
        "type": "find_streams",
        "video": { "type": "series", "id": &title.videos[0].id },
    })))
    .expect("find_streams succeeds");
    assert!(fetcher
        .asked()
        .iter()
        .any(|url| url.ends_with("/stream/series/tt0903747%3A1%3A1.json")));
    assert!(!fetcher
        .asked()
        .iter()
        .any(|url| url.contains("/external_ids")));
}

#[test]
fn a_long_running_series_keeps_every_video_tmdb_lists() {
    let mut details: serde_json::Value =
        serde_json::from_str(TMDB_TV_DETAILS_APPENDED).expect("the fixture is JSON");
    details["season/0"]["episodes"] = serde_json::json!([]);
    // One season alone passes the old bound, as a daily series' can.
    for (season, last) in [("season/1", 1242), ("season/2", 8)] {
        details[season]["episodes"] = (1..=last)
            .map(|episode| serde_json::json!({ "episode_number": episode }))
            .collect();
    }
    let fetcher = Arc::new(FixtureFetcher::new().serving(TMDB_TV_1396, details.to_string()));
    let mut host = host_over(
        Arc::new(InMemoryStore::new()),
        fetcher,
        Arc::new(FixtureClock::new()),
        Some(TMDB_KEY),
    );

    let title = opened(&mut host, open_discovered(1396, "series"));

    assert_eq!(title.videos.len(), 1250);
}
