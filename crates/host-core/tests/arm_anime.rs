//! Ticket #417 acceptance tests: link anime ids to TMDB through ARM.

use std::sync::Arc;

use host_core::{
    Action, AddonId, AddonProvider, CachedTitle, CredentialKind, FetchError, FixtureClock,
    FixtureFetcher, FixturePlayer, FixtureStremio, Host, InMemorySecretStore, InMemoryStore,
    Provider, SecretBackend, SecretStore, Store, Title, TitleCard, TitleKey, TitleLink,
    TitleSource, TitleStub, VideoRef, WatchProgress, ACTION_VERSION, ARM_MISS_TTL_MILLIS,
    MAX_CACHED_TITLES,
};

const TMDB_KEY: &str = "0123456789abcdef0123456789abcdef";

const ANIME_ADDON: &str = "https://anime.example.org/manifest.json";
const ANIME_ADDON_MANIFEST: &str = r#"{
  "id": "org.example.anime",
  "name": "Anime",
  "version": "1.0.0",
  "resources": [
    "catalog",
    { "name": "meta", "types": ["movie", "series"], "idPrefixes": ["kitsu", "mal", "anilist", "anidb"] },
    { "name": "stream", "types": ["movie", "series"], "idPrefixes": ["kitsu"] },
    { "name": "subtitles", "types": ["movie", "series"], "idPrefixes": ["kitsu"] }
  ],
  "types": ["movie", "series"],
  "catalogs": [{ "type": "series", "id": "top", "name": "Top Anime" }]
}"#;

const DUAL_PREFIX_ADDON: &str = "https://dual.example.org/manifest.json";
const DUAL_PREFIX_MANIFEST: &str = r#"{
  "id": "org.example.dual",
  "name": "Dual",
  "version": "1.0.0",
  "resources": [
    { "name": "stream", "types": ["movie", "series"], "idPrefixes": ["tt", "kitsu"] }
  ],
  "types": ["movie", "series"],
  "catalogs": []
}"#;

const ARM_KITSU_7442: &str = "https://arm.haglund.dev/api/v2/ids?source=kitsu&id=7442";
const ARM_KITSU_8671: &str = "https://arm.haglund.dev/api/v2/ids?source=kitsu&id=8671";
const ARM_KITSU_12: &str = "https://arm.haglund.dev/api/v2/ids?source=kitsu&id=12";
const ARM_KITSU_99999: &str = "https://arm.haglund.dev/api/v2/ids?source=kitsu&id=99999";
const ARM_MAL_25777: &str = "https://arm.haglund.dev/api/v2/ids?source=myanimelist&id=25777";
const ARM_ANILIST_20958: &str = "https://arm.haglund.dev/api/v2/ids?source=anilist&id=20958";
const ARM_ANIDB_10944: &str = "https://arm.haglund.dev/api/v2/ids?source=anidb&id=10944";

const ARM_AOT_S1_BODY: &str = r#"{"anidb":9541,"anilist":16498,"imdb":"tt2560140","kitsu":7442,"myanimelist":16498,"media":"TV","themoviedb":1429,"themoviedb-season":1}"#;
const ARM_AOT_S2_BODY: &str = r#"{"anidb":10944,"anilist":20958,"imdb":"tt2560140","kitsu":8671,"myanimelist":25777,"media":"TV","themoviedb":1429,"themoviedb-season":2}"#;
const ARM_AOT_S2_NO_IMDB: &str =
    r#"{"kitsu":8671,"media":"TV","themoviedb":1429,"themoviedb-season":2}"#;
const ARM_ONE_PIECE_BODY: &str = r#"{"anidb":69,"anilist":21,"imdb":"tt0388629","kitsu":12,"myanimelist":21,"media":"TV","themoviedb":37854,"themoviedb-season":null}"#;

const TMDB_TV_1429: &str = concat!(
    "https://api.themoviedb.org/3/tv/1429?append_to_response=images,",
    "season/0,season/1,season/2,season/3,season/4,season/5,season/6,season/7,",
    "season/8,season/9,season/10,season/11,season/12,season/13,season/14,season/15,",
    "season/16,season/17,season/18",
    "&include_image_language=en,null",
    "&api_key=0123456789abcdef0123456789abcdef",
);
const TMDB_TV_1429_EXT: &str =
    "https://api.themoviedb.org/3/tv/1429/external_ids?api_key=0123456789abcdef0123456789abcdef";
const TMDB_TV_1429_BODY: &str = r#"{
  "id": 1429,
  "name": "Attack on Titan",
  "first_air_date": "2013-04-07",
  "seasons": [
    { "season_number": 1, "episode_count": 2 },
    { "season_number": 2, "episode_count": 2 }
  ],
  "season/1": { "episodes": [
    { "season_number": 1, "episode_number": 1, "name": "S1E1" },
    { "season_number": 1, "episode_number": 2, "name": "S1E2" }
  ]},
  "season/2": { "episodes": [
    { "season_number": 2, "episode_number": 1, "name": "S2E1" },
    { "season_number": 2, "episode_number": 2, "name": "S2E2" }
  ]}
}"#;

const TMDB_TV_37854: &str = concat!(
    "https://api.themoviedb.org/3/tv/37854?append_to_response=images,",
    "season/0,season/1,season/2,season/3,season/4,season/5,season/6,season/7,",
    "season/8,season/9,season/10,season/11,season/12,season/13,season/14,season/15,",
    "season/16,season/17,season/18",
    "&include_image_language=en,null",
    "&api_key=0123456789abcdef0123456789abcdef",
);
const TMDB_TV_37854_BODY: &str = r#"{
  "id": 37854,
  "name": "One Piece",
  "first_air_date": "1999-10-20",
  "seasons": [{ "season_number": 1, "episode_count": 1 }],
  "season/1": { "episodes": [{ "season_number": 1, "episode_number": 1, "name": "EP1" }] }
}"#;

const ANIME_META_99999: &str = "https://anime.example.org/meta/series/kitsu%3A99999.json";
const ANIME_META_8671: &str = "https://anime.example.org/meta/series/kitsu%3A8671.json";
const ANIME_META_8671_BODY: &str = r#"{
  "meta": {
    "id": "kitsu:8671",
    "type": "series",
    "name": "Attack on Titan S2",
    "videos": [
      { "id": "kitsu:8671:3", "title": "Ep 3", "season": 1, "episode": 3 }
    ]
  }
}"#;

const ANIME_CATALOG_TOP: &str = "https://anime.example.org/catalog/series/top.json";
const ANIME_CATALOG_TOP_BODY: &str = r#"{
  "metas": [
    { "id": "kitsu:7442", "type": "series", "name": "Attack on Titan" },
    { "id": "kitsu:8671", "type": "series", "name": "Attack on Titan S2" }
  ]
}"#;

const STREAMS_EMPTY: &str = r#"{"streams":[]}"#;
const STREAMS_ONE: &str =
    r#"{"streams":[{"name":"Sub","url":"https://stream.example.org/aot-s2e2.mkv"}]}"#;
const SUBTITLES_EMPTY: &str = r#"{"subtitles":[]}"#;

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

fn open_with_preview(addon: &str, r#type: &str, id: &str, name: &str) -> Action {
    action(serde_json::json!({
        "type": "open_title",
        "addon": addon,
        "title": { "type": r#type, "id": id },
        "preview": { "id": id, "type": r#type, "name": name, "genres": [] },
    }))
}

fn find_streams(r#type: &str, id: &str) -> Action {
    action(serde_json::json!({
        "type": "find_streams",
        "video": { "type": r#type, "id": id },
    }))
}

fn set_arm(enabled: bool) -> Action {
    action(serde_json::json!({
        "type": "set_arm_enabled",
        "enabled": enabled,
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
    host.dispatch(action(serde_json::json!({
        "type": "add_addon",
        "url": ANIME_ADDON,
    })))
    .expect("anime addon adds");
    host
}

fn opened(host: &mut Host, req: Action) -> Title {
    host.dispatch(req)
        .expect("open succeeds")
        .title()
        .expect("answer carries a Title")
        .clone()
}

#[test]
fn opening_an_anime_season_links_through_arm_and_maps_streams_both_directions() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .serving(ARM_KITSU_7442, ARM_AOT_S1_BODY)
            .serving(ARM_KITSU_8671, ARM_AOT_S2_BODY)
            .serving(TMDB_TV_1429, TMDB_TV_1429_BODY)
            .serving(
                "https://anime.example.org/stream/series/kitsu%3A7442%3A1.json",
                STREAMS_EMPTY,
            )
            .serving(
                "https://anime.example.org/stream/series/kitsu%3A8671%3A2.json",
                STREAMS_ONE,
            )
            .serving(
                "https://anime.example.org/subtitles/series/kitsu%3A8671%3A2.json",
                SUBTITLES_EMPTY,
            ),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store.clone(), fetcher.clone(), clock, Some(TMDB_KEY));

    // Open season 1
    let s1 = opened(&mut host, open("org.example.anime", "series", "kitsu:7442"));
    assert_eq!(s1.id, "tmdb:1429");
    assert_eq!(s1.key, TitleKey::Tmdb { id: 1429 });
    assert_eq!(s1.addon, None);

    // Open season 2: ARM is asked for kitsu:8671, TMDB record is reused from cache
    let s2 = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(s2.id, "tmdb:1429");
    assert!(s2.videos.iter().any(|v| v.id == "tmdb:1429:2:2"));
    assert_eq!(
        fetcher
            .asked()
            .iter()
            .filter(|url| url.as_str() == TMDB_TV_1429)
            .count(),
        1,
        "season 2 reuses the cached TMDB record for 1429"
    );

    // Links persisted for both seasons, sibling anime ids, and whole-title IMDb
    let links = store.persisted_title_links();
    assert!(links.contains(&TitleLink {
        r#type: "series".to_owned(),
        source_id: "kitsu:7442".to_owned(),
        tmdb_id: 1429,
        tmdb_season: Some(1),
    }));
    assert!(links.contains(&TitleLink {
        r#type: "series".to_owned(),
        source_id: "kitsu:8671".to_owned(),
        tmdb_id: 1429,
        tmdb_season: Some(2),
    }));
    assert!(links.contains(&TitleLink {
        r#type: "series".to_owned(),
        source_id: "mal:25777".to_owned(),
        tmdb_id: 1429,
        tmdb_season: Some(2),
    }));
    assert!(links.contains(&TitleLink::whole(
        "series",
        "tt2560140",
        host_core::TmdbId(1429)
    )));

    // Back direction: tmdb:1429:1:1 -> kitsu:7442:1, tmdb:1429:2:2 -> kitsu:8671:2
    host.dispatch(find_streams("series", "tmdb:1429:1:1"))
        .expect("S1 streams");
    host.dispatch(find_streams("series", "tmdb:1429:2:2"))
        .expect("S2 streams");
    let res = host
        .dispatch(find_streams("series", "tmdb:1429:3:1"))
        .expect("S3 streams");
    let groups = res.streams().expect("stream groups");
    assert!(
        groups[0].streams.is_empty(),
        "season 3 has no kept link and must not guess"
    );

    assert!(fetcher
        .asked()
        .contains(&"https://anime.example.org/stream/series/kitsu%3A7442%3A1.json".to_owned()));
    assert!(fetcher
        .asked()
        .contains(&"https://anime.example.org/stream/series/kitsu%3A8671%3A2.json".to_owned()));
    assert!(!fetcher
        .asked()
        .iter()
        .any(|url| url.contains("kitsu%3A7442%3A3") || url.contains("kitsu%3A8671%3A3")));

    // Subtitles & resume share the same asks_for path
    let played = host
        .dispatch(action(serde_json::json!({
            "type": "play_stream",
            "video": { "type": "series", "id": "tmdb:1429:2:2" },
            "addon": "org.example.anime",
            "title": { "addon": null, "id": "tmdb:1429", "type": "series", "name": "Attack on Titan", "poster": null },
            "stream": { "name": "Sub", "description": null, "playback": { "kind": "direct", "url": "https://stream.example.org/aot-s2e2.mkv" }, "filename": null, "bingeGroup": null }
        })))
        .is_ok();
    assert!(played);
    let asked_before_resume = fetcher.asked().len();
    host.dispatch(action(serde_json::json!({
        "type": "resume",
        "video": { "type": "series", "id": "tmdb:1429:2:2" },
    })))
    .expect("resume resolves stream via kitsu link");
    assert!(fetcher.asked()[asked_before_resume..]
        .contains(&"https://anime.example.org/stream/series/kitsu%3A8671%3A2.json".to_owned()));
}

#[test]
fn arm_unknown_season_opens_tmdb_but_never_guesses_streams() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .serving(ARM_KITSU_12, ARM_ONE_PIECE_BODY)
            .serving(TMDB_TV_37854, TMDB_TV_37854_BODY),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store, fetcher.clone(), clock, Some(TMDB_KEY));

    let title = opened(&mut host, open("org.example.anime", "series", "kitsu:12"));
    assert_eq!(title.id, "tmdb:37854");

    let asked_before = fetcher.asked().len();
    let res = host
        .dispatch(find_streams("series", "tmdb:37854:1:1"))
        .expect("find streams succeeds with empty group");
    let groups = res.streams().expect("stream groups");
    assert_eq!(groups.len(), 1);
    assert!(groups[0].streams.is_empty());
    assert!(
        fetcher.asked()[asked_before..].is_empty(),
        "Addon must not be asked for a guess when season is unknown"
    );
}

#[test]
fn arm_miss_is_kept_for_ttl_and_retried_after_expiry() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .serving(ARM_KITSU_99999, "null")
            .failing(ANIME_META_99999, FetchError::Status { status: 404 })
            .serving(TMDB_TV_1429, TMDB_TV_1429_BODY),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(
        store.clone(),
        fetcher.clone(),
        clock.clone(),
        Some(TMDB_KEY),
    );

    // First open: ARM misses -> falls back to card preview -> miss kept
    let first = opened(
        &mut host,
        open_with_preview(
            "org.example.anime",
            "series",
            "kitsu:99999",
            "Unmapped Anime",
        ),
    );
    assert_eq!(first.id, "kitsu:99999");
    assert_eq!(first.name, "Unmapped Anime");
    assert_eq!(store.persisted_arm_misses().len(), 1);
    assert_eq!(
        fetcher
            .asked()
            .iter()
            .filter(|url| url.as_str() == ARM_KITSU_99999)
            .count(),
        1
    );

    // Second open within TTL: ARM is NOT re-asked
    clock.tick(ARM_MISS_TTL_MILLIS - 1);
    let second = opened(
        &mut host,
        open_with_preview(
            "org.example.anime",
            "series",
            "kitsu:99999",
            "Unmapped Anime",
        ),
    );
    assert_eq!(second.id, "kitsu:99999");
    assert_eq!(
        fetcher
            .asked()
            .iter()
            .filter(|url| url.as_str() == ARM_KITSU_99999)
            .count(),
        1,
        "fresh ARM miss must not be re-asked within TTL"
    );

    // After TTL expires, ARM is re-asked; a hit clears the miss and links to TMDB
    fetcher.update(ARM_KITSU_99999, Ok(ARM_AOT_S2_BODY.to_owned()));
    clock.tick(1);
    let third = opened(
        &mut host,
        open_with_preview(
            "org.example.anime",
            "series",
            "kitsu:99999",
            "Unmapped Anime",
        ),
    );
    assert_eq!(third.id, "tmdb:1429");
    assert!(store.persisted_arm_misses().is_empty());
    assert_eq!(
        fetcher
            .asked()
            .iter()
            .filter(|url| url.as_str() == ARM_KITSU_99999)
            .count(),
        2
    );
}

#[test]
fn arm_outage_is_not_kept_as_a_miss_and_retries_on_next_open() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .failing(ARM_KITSU_8671, FetchError::Status { status: 503 })
            .serving(ANIME_META_8671, ANIME_META_8671_BODY)
            .serving(TMDB_TV_1429, TMDB_TV_1429_BODY),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store.clone(), fetcher.clone(), clock, Some(TMDB_KEY));

    // HTTP 503 outage: falls back to Addon meta, NOT kept as miss, NOT cached as unmapped
    let fallback = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(fallback.id, "kitsu:8671");
    assert!(store.persisted_arm_misses().is_empty());

    // Malformed body: also treated as outage, NOT kept as miss
    fetcher.update(
        ARM_KITSU_8671,
        Ok("<html>502 Bad Gateway</html>".to_owned()),
    );
    let fallback2 = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(fallback2.id, "kitsu:8671");
    assert!(store.persisted_arm_misses().is_empty());

    // ARM recovers: next open retries ARM and resolves TMDB
    fetcher.update(ARM_KITSU_8671, Ok(ARM_AOT_S2_BODY.to_owned()));
    let recovered = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(recovered.id, "tmdb:1429");
    assert_eq!(
        fetcher
            .asked()
            .iter()
            .filter(|url| url.as_str() == ARM_KITSU_8671)
            .count(),
        3
    );
}

#[test]
fn arm_switch_off_makes_no_request_and_kept_links_still_work() {
    let store = Arc::new(InMemoryStore::new().holding_title_links(vec![TitleLink {
        r#type: "series".to_owned(),
        source_id: "kitsu:7442".to_owned(),
        tmdb_id: 1429,
        tmdb_season: Some(1),
    }]));
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .serving(ANIME_META_8671, ANIME_META_8671_BODY)
            .serving(TMDB_TV_1429, TMDB_TV_1429_BODY)
            .serving(
                "https://anime.example.org/stream/series/kitsu%3A7442%3A1.json",
                STREAMS_EMPTY,
            ),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store.clone(), fetcher.clone(), clock, Some(TMDB_KEY));

    assert!(host.snapshot().preferences.arm_enabled);
    let resp = host.dispatch(set_arm(false)).expect("switch off succeeds");
    assert!(!resp.snapshots[0].preferences.arm_enabled);
    assert!(!store.persisted().arm_enabled());

    // Unlinked anime: NO request made to ARM (FixtureFetcher would panic if called)
    let fallback = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(fallback.id, "kitsu:8671");

    // Already-kept link still opens TMDB and spells Streams back to kitsu
    let linked = opened(&mut host, open("org.example.anime", "series", "kitsu:7442"));
    assert_eq!(linked.id, "tmdb:1429");

    host.dispatch(find_streams("series", "tmdb:1429:1:1"))
        .expect("kept link still serves streams");
    assert!(fetcher
        .asked()
        .contains(&"https://anime.example.org/stream/series/kitsu%3A7442%3A1.json".to_owned()));
    assert!(!fetcher
        .asked()
        .iter()
        .any(|url| url.starts_with("https://arm.haglund.dev/")));
}

#[test]
fn arm_uses_myanimelist_for_mal_and_supports_anilist_and_anidb() {
    for (source_id, expected_url) in [
        ("mal:25777", ARM_MAL_25777),
        ("anilist:20958", ARM_ANILIST_20958),
        ("anidb:10944", ARM_ANIDB_10944),
    ] {
        let store = Arc::new(InMemoryStore::new());
        let fetcher = Arc::new(
            FixtureFetcher::new()
                .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
                .serving(expected_url, ARM_AOT_S2_BODY)
                .serving(TMDB_TV_1429, TMDB_TV_1429_BODY),
        );
        let clock = Arc::new(FixtureClock::new().at(1_000_000));
        let mut host = host_over(store, fetcher.clone(), clock, Some(TMDB_KEY));

        let title = opened(&mut host, open("org.example.anime", "series", source_id));
        assert_eq!(title.id, "tmdb:1429");
        assert!(fetcher.asked().contains(&expected_url.to_owned()));
    }
}

#[test]
fn browsing_a_catalog_with_anime_items_never_calls_arm() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .serving(ANIME_CATALOG_TOP, ANIME_CATALOG_TOP_BODY),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store, fetcher.clone(), clock, Some(TMDB_KEY));

    host.dispatch(action(serde_json::json!({
        "type": "browse_catalog",
        "addon": "org.example.anime",
        "catalog": { "type": "series", "id": "top" },
        "extra": []
    })))
    .expect("catalog browse succeeds");

    assert!(
        !fetcher
            .asked()
            .iter()
            .any(|url| url.starts_with("https://arm.haglund.dev/")),
        "browsing a catalog row must never ask ARM"
    );
}

#[test]
fn dual_prefix_addon_falls_back_to_kitsu_when_imdb_is_missing() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .serving(DUAL_PREFIX_ADDON, DUAL_PREFIX_MANIFEST)
            .serving(ARM_KITSU_8671, ARM_AOT_S2_NO_IMDB)
            .serving(TMDB_TV_1429, TMDB_TV_1429_BODY)
            .serving(TMDB_TV_1429_EXT, r#"{"id":1429,"imdb_id":null}"#)
            .serving(
                "https://anime.example.org/stream/series/kitsu%3A8671%3A2.json",
                STREAMS_ONE,
            )
            .serving(
                "https://dual.example.org/stream/series/kitsu%3A8671%3A2.json",
                STREAMS_ONE,
            ),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store, fetcher.clone(), clock, Some(TMDB_KEY));
    host.dispatch(action(serde_json::json!({
        "type": "add_addon",
        "url": DUAL_PREFIX_ADDON,
    })))
    .expect("dual addon adds");

    opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    host.dispatch(find_streams("series", "tmdb:1429:2:2"))
        .expect("find streams");

    assert!(fetcher
        .asked()
        .contains(&"https://dual.example.org/stream/series/kitsu%3A8671%3A2.json".to_owned()));
}

#[test]
fn arm_hit_with_no_tmdb_key_keeps_link_and_respells_fallback_season() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .serving(ARM_KITSU_8671, ARM_AOT_S2_BODY)
            .serving(ANIME_META_8671, ANIME_META_8671_BODY),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store.clone(), fetcher, clock, None);

    let title = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(title.id, "tmdb:1429");
    assert_eq!(title.key, TitleKey::Tmdb { id: 1429 });
    assert_eq!(title.addon, None);
    assert_eq!(title.videos[0].id, "tmdb:1429:2:3");
    assert_eq!(title.videos[0].season, Some(2));
    assert!(store.persisted_title_links().contains(&TitleLink {
        r#type: "series".to_owned(),
        source_id: "kitsu:8671".to_owned(),
        tmdb_id: 1429,
        tmdb_season: Some(2),
    }));
}

#[test]
fn turning_arm_on_or_expiring_a_miss_retries_arm_past_a_cached_addon_copy() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .serving(ANIME_META_8671, ANIME_META_8671_BODY)
            .serving(ARM_KITSU_8671, ARM_AOT_S2_BODY)
            .serving(TMDB_TV_1429, TMDB_TV_1429_BODY),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(
        store.clone(),
        fetcher.clone(),
        clock.clone(),
        Some(TMDB_KEY),
    );

    // Open while ARM is off: Addon meta is fetched and cached as unmapped.
    host.dispatch(action(serde_json::json!({
        "type": "set_arm_enabled",
        "enabled": false,
    })))
    .expect("disable arm");
    let unmapped = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(unmapped.id, "kitsu:8671");
    assert!(
        !fetcher.asked().contains(&ARM_KITSU_8671.to_owned()),
        "ARM is not asked while disabled"
    );

    // Re-enable ARM while the Addon copy is still fresh: next open asks ARM
    // and upgrades to the TMDB Title.
    host.dispatch(action(serde_json::json!({
        "type": "set_arm_enabled",
        "enabled": true,
    })))
    .expect("re-enable arm");
    let linked = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(linked.id, "tmdb:1429");
    assert_eq!(linked.key, TitleKey::Tmdb { id: 1429 });
    assert!(fetcher.asked().contains(&ARM_KITSU_8671.to_owned()));
}

fn season_two_link(store: &InMemoryStore) {
    store
        .write_title_link(&TitleLink {
            r#type: "series".to_owned(),
            source_id: "kitsu:8671".to_owned(),
            tmdb_id: 1429,
            tmdb_season: Some(2),
        })
        .expect("link writes");
}

fn watching_season_two(store: &InMemoryStore) {
    watching(store, "kitsu:8671:1");
}

/// Watch progress under the anime's own id, on the episode `video`.
fn watching(store: &InMemoryStore, video: &str) {
    let title = TitleStub::parse(&TitleCard {
        addon: Some(AddonId::parse("org.example.anime").expect("an Addon id")),
        id: "kitsu:8671".to_owned(),
        r#type: "series".to_owned(),
        name: "Attack on Titan S2".to_owned(),
        poster: None,
        background: None,
        logo: None,
    })
    .expect("stub parses");
    let video = VideoRef::parse("series", video).expect("video parses");
    store
        .write_watch_progress(&WatchProgress::starting(
            video,
            title,
            Some(60.0),
            1_000_000,
        ))
        .expect("progress writes");
}

fn season_two_fetcher() -> Arc<FixtureFetcher> {
    Arc::new(
        FixtureFetcher::new()
            .serving(ANIME_ADDON, ANIME_ADDON_MANIFEST)
            .serving(ANIME_META_8671, ANIME_META_8671_BODY)
            .serving(TMDB_TV_1429, TMDB_TV_1429_BODY),
    )
}

#[test]
fn a_look_hint_for_a_season_linked_anime_reads_the_record_the_open_uses() {
    let store = Arc::new(InMemoryStore::new());
    season_two_link(&store);
    let fetcher = season_two_fetcher();
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store, fetcher.clone(), clock, Some(TMDB_KEY));

    host.dispatch(action(serde_json::json!({
        "type": "look_hint",
        "addon": "org.example.anime",
        "title": { "type": "series", "id": "kitsu:8671" },
    })))
    .expect("a hint is taken");
    assert_eq!(host.drain().ran, 1);

    let asked = fetcher.asked().len();
    let title = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(title.id, "tmdb:1429");
    assert!(
        fetcher.asked()[asked..].is_empty(),
        "the open is answered from the read-ahead: {:?}",
        fetcher.asked()
    );
}

#[test]
fn reading_watch_progress_ahead_for_a_season_linked_anime_reads_tmdb() {
    let store = Arc::new(InMemoryStore::new());
    season_two_link(&store);
    watching_season_two(&store);
    let fetcher = season_two_fetcher();
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store, fetcher.clone(), clock, Some(TMDB_KEY));

    assert_eq!(host.drain().ran, 1);

    assert!(fetcher.asked().contains(&TMDB_TV_1429.to_owned()));
    assert!(
        !fetcher.asked().contains(&ANIME_META_8671.to_owned()),
        "{:?}",
        fetcher.asked()
    );
}

#[test]
fn a_season_link_is_read_ahead_past_a_switched_off_addon() {
    let store = Arc::new(InMemoryStore::new());
    let fetcher = season_two_fetcher();
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store.clone(), fetcher.clone(), clock.clone(), None);
    host.dispatch(action(serde_json::json!({
        "type": "set_addon_enabled",
        "addon": "org.example.anime",
        "enabled": false,
    })))
    .expect("the addon switches off");
    season_two_link(&store);
    watching_season_two(&store);

    // A restart: the read-ahead is queued from what the store holds.
    let mut host = started(store, fetcher.clone(), clock, keyed_secrets());

    assert_eq!(host.drain().ran, 1);
    assert!(fetcher.asked().contains(&TMDB_TV_1429.to_owned()));
}

fn keyed_secrets() -> Arc<InMemorySecretStore> {
    let secrets = Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring));
    secrets
        .write(CredentialKind::TmdbKey, TMDB_KEY)
        .expect("key writes");
    secrets
}

/// A Host started over what an earlier run left.
fn started(
    store: Arc<InMemoryStore>,
    fetcher: Arc<FixtureFetcher>,
    clock: Arc<FixtureClock>,
    secrets: Arc<InMemorySecretStore>,
) -> Host {
    let provider: Arc<dyn Provider> = Arc::new(AddonProvider::new(fetcher.clone()));
    Host::new(
        store,
        fetcher,
        secrets,
        provider,
        Arc::new(FixturePlayer::new()),
        clock,
    )
    .expect("host starts")
}

#[test]
fn a_hint_without_a_tmdb_key_keeps_the_addon_copy_of_a_season_linked_anime() {
    let store = Arc::new(InMemoryStore::new());
    season_two_link(&store);
    let fetcher = season_two_fetcher();
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store, fetcher, clock, None);

    host.dispatch(action(serde_json::json!({
        "type": "look_hint",
        "addon": "org.example.anime",
        "title": { "type": "series", "id": "kitsu:8671" },
    })))
    .expect("a hint is taken");
    host.drain();
    host.dispatch(action(serde_json::json!({
        "type": "set_addon_enabled",
        "addon": "org.example.anime",
        "enabled": false,
    })))
    .expect("the addon switches off");

    let title = opened(&mut host, open("org.example.anime", "series", "kitsu:8671"));
    assert_eq!(title.id, "tmdb:1429");
    assert_eq!(title.videos.len(), 1);
}

#[test]
fn watch_progress_is_read_ahead_from_the_addon_without_a_tmdb_key() {
    let store = Arc::new(InMemoryStore::new());
    season_two_link(&store);
    watching_season_two(&store);
    let fetcher = season_two_fetcher();
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(store, fetcher.clone(), clock, None);

    host.drain();

    assert!(
        fetcher.asked().contains(&ANIME_META_8671.to_owned()),
        "{:?}",
        fetcher.asked()
    );
}

#[test]
fn a_restart_does_not_read_a_watched_season_linked_anime_again() {
    let store = Arc::new(InMemoryStore::new());
    season_two_link(&store);
    // An unnumbered episode is left under its own id by the migration, which
    // moves the rest to the record's.
    watching(&store, "kitsu:8671:special");
    let fetcher = season_two_fetcher();
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = host_over(
        store.clone(),
        fetcher.clone(),
        clock.clone(),
        Some(TMDB_KEY),
    );
    assert_eq!(host.drain().ran, 1);

    let mut host = started(store, fetcher, clock, keyed_secrets());

    assert_eq!(host.drain().ran, 0, "the kept record is still fresh");
}

#[test]
fn a_restart_does_not_read_a_library_season_linked_anime_again() {
    let store = Arc::new(InMemoryStore::new());
    season_two_link(&store);
    let fetcher = season_two_fetcher();
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let secrets = keyed_secrets();
    let stremio = Arc::new(
        FixtureStremio::new()
            .with_account("me@example.org", "hunter2", "AUTHKEY")
            .holding(vec![serde_json::json!({
                "_id": "kitsu:8671",
                "name": "Attack on Titan S2",
                "type": "series",
                "poster": null,
                "posterShape": "poster",
                "removed": false,
                "temp": false,
                "_mtime": "2026-01-01T00:00:00.000Z",
                "state": { "timeOffset": 0 }
            })]),
    );
    // Adds the Addon the Library's Title is read from.
    drop(host_over(
        store.clone(),
        fetcher.clone(),
        clock.clone(),
        None,
    ));
    let mut host = started(
        store.clone(),
        fetcher.clone(),
        clock.clone(),
        secrets.clone(),
    )
    .with_stremio(stremio.clone());
    host.dispatch(action(serde_json::json!({
        "type": "sign_in_stremio",
        "email": "me@example.org",
        "password": "hunter2",
    })))
    .expect("signs in");
    host.sync();
    assert_eq!(host.drain().ran, 1);

    let mut host = started(store, fetcher, clock, secrets).with_stremio(stremio);
    host.pull_remote();

    assert_eq!(host.drain().ran, 0, "the kept record is still fresh");
}

fn kept_film(index: u32, read_at: i64) -> CachedTitle {
    let title = Title {
        addon: None,
        id: format!("tmdb:{index}"),
        key: TitleKey::Tmdb { id: index },
        r#type: "series".to_owned(),
        name: "Kept".to_owned(),
        poster: None,
        background: None,
        logo: None,
        description: None,
        release_info: None,
        runtime: None,
        imdb_rating: None,
        genres: Vec::new(),
        videos: Vec::new(),
        ratings: Vec::new(),
        certification: None,
        tagline: None,
        cast: Vec::new(),
        directors: Vec::new(),
        writers: Vec::new(),
    };
    CachedTitle {
        title,
        read_at,
        source: TitleSource::Tmdb,
        status: None,
        next_episode: None,
    }
}

/// A store whose cache is full, with the anime's record the oldest copy in it.
fn full_store() -> Arc<InMemoryStore> {
    let mut titles = vec![kept_film(1429, 1)];
    titles.extend((0..MAX_CACHED_TITLES as u32).map(|i| kept_film(10_000 + i, 2)));
    let store = Arc::new(InMemoryStore::new().holding_titles(titles));
    season_two_link(&store);
    store
}

fn keeps_the_record(store: &InMemoryStore) -> bool {
    store
        .persisted_titles()
        .iter()
        .any(|held| held.title.key == TitleKey::Tmdb { id: 1429 })
}

#[test]
fn the_trim_keeps_the_record_of_a_season_linked_anime_in_the_library() {
    let store = full_store();
    let stremio = Arc::new(
        FixtureStremio::new()
            .with_account("me@example.org", "hunter2", "AUTHKEY")
            .holding(vec![serde_json::json!({
                "_id": "kitsu:8671",
                "name": "Attack on Titan S2",
                "type": "series",
                "poster": null,
                "posterShape": "poster",
                "removed": false,
                "temp": false,
                "_mtime": "2026-01-01T00:00:00.000Z",
                "state": { "timeOffset": 0 }
            })]),
    );
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host =
        started(store.clone(), season_two_fetcher(), clock, keyed_secrets()).with_stremio(stremio);

    host.dispatch(action(serde_json::json!({
        "type": "sign_in_stremio",
        "email": "me@example.org",
        "password": "hunter2",
    })))
    .expect("signs in");
    host.sync();

    assert_eq!(store.persisted_titles().len(), MAX_CACHED_TITLES);
    assert!(keeps_the_record(&store));
}

#[test]
fn the_trim_keeps_the_record_behind_progress_left_under_an_anime_id() {
    let store = full_store();
    watching(&store, "kitsu:8671:special");
    let fetcher = Arc::new(FixtureFetcher::new().serving(TMDB_TV_37854, TMDB_TV_37854_BODY));
    let clock = Arc::new(FixtureClock::new().at(1_000_000));
    let mut host = started(store.clone(), fetcher, clock, keyed_secrets());

    // The startup pull settles the bound, and a later write trims again.
    host.pull_remote();
    assert!(keeps_the_record(&store), "after the pull");
    opened(&mut host, open("org.example.anime", "series", "tmdb:37854"));
    assert!(keeps_the_record(&store), "after a write");
}
