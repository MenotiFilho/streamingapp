//! Ticket #418 acceptance tests: migrate old Continue watching and Watch
//! progress entries to TMDB in the background, atomically, off the change lock.

use std::sync::{Arc, Barrier, Mutex};

use host_core::{
    Action, AddonId, AddonProvider, FetchError, Fetcher, FixtureClock, FixturePlayer,
    FixtureStremio, Host, HostDoor, InMemorySecretStore, InMemoryStore, SecretStore, TitleCard,
    TitleLink, TitleStub, TmdbId, VideoRef, WatchProgress, ACTION_VERSION,
};
use serde_json::json;

const TMDB_KEY: &str = "0123456789abcdef0123456789abcdef";

const TMDB_FIND_MATRIX: &str = concat!(
    "https://api.themoviedb.org/3/find/tt0133093",
    "?external_source=imdb_id&api_key=0123456789abcdef0123456789abcdef",
);
const TMDB_FIND_BB: &str = concat!(
    "https://api.themoviedb.org/3/find/tt0903747",
    "?external_source=imdb_id&api_key=0123456789abcdef0123456789abcdef",
);
const TMDB_KEY_PING: &str =
    "https://api.themoviedb.org/3/configuration?api_key=0123456789abcdef0123456789abcdef";

const ARM_KITSU_8671: &str = "https://arm.haglund.dev/api/v2/ids?source=kitsu&id=8671";
const ARM_KITSU_12: &str = "https://arm.haglund.dev/api/v2/ids?source=kitsu&id=12";
const ARM_KITSU_99999: &str = "https://arm.haglund.dev/api/v2/ids?source=kitsu&id=99999";

const FIND_MATRIX_BODY: &str = r#"{"movie_results":[{"id":603}],"tv_results":[]}"#;
const FIND_BB_BODY: &str = r#"{"movie_results":[],"tv_results":[{"id":1396}]}"#;
const ARM_AOT_S2_BODY: &str = r#"{"kitsu":8671,"myanimelist":25777,"imdb":"tt2560140","media":"TV","themoviedb":1429,"themoviedb-season":2}"#;
const ARM_ONE_PIECE_BODY: &str =
    r#"{"kitsu":12,"media":"TV","themoviedb":37854,"themoviedb-season":null}"#;

fn addon(id: &str) -> AddonId {
    AddonId::parse(id).expect("valid addon id")
}

fn stub(addon_id: Option<&str>, r#type: &str, id: &str, name: &str) -> TitleStub {
    TitleStub::parse(&TitleCard {
        addon: addon_id.map(addon),
        id: id.to_owned(),
        r#type: r#type.to_owned(),
        name: name.to_owned(),
        poster: Some("https://images.example.org/p.jpg".to_owned()),
        background: Some("https://images.example.org/b.jpg".to_owned()),
        logo: Some("https://images.example.org/l.png".to_owned()),
    })
    .expect("valid stub")
}

fn watch_entry(
    title: TitleStub,
    video_id: &str,
    position: f64,
    duration: f64,
    watched: bool,
    updated_at: i64,
) -> WatchProgress {
    WatchProgress {
        video: VideoRef::parse(title.r#type(), video_id).expect("valid video ref"),
        title,
        position: Some(position),
        duration: Some(duration),
        watched,
        stream_addon: None,
        binge_group: None,
        dismissed: false,
        updated_at,
    }
}

fn set_tmdb_key(host: &mut Host) {
    let action = Action::parse(&format!(
        r#"{{"version":{ACTION_VERSION},"action":{{"type":"set_tmdb_key","key":"{TMDB_KEY}"}}}}"#
    ))
    .expect("valid action");
    host.dispatch(action).expect("save tmdb key");
}

fn set_arm_enabled(host: &mut Host, enabled: bool) {
    let action = Action::parse(&format!(
        r#"{{"version":{ACTION_VERSION},"action":{{"type":"set_arm_enabled","enabled":{enabled}}}}}"#
    ))
    .expect("valid action");
    host.dispatch(action).expect("set arm enabled");
}

fn remote_item(
    id: &str,
    r#type: &str,
    video_id: &str,
    offset: u64,
    duration: u64,
    mtime: &str,
) -> serde_json::Value {
    json!({
        "_id": id,
        "name": "Breaking Bad",
        "type": r#type,
        "removed": false,
        "temp": false,
        "_ctime": mtime,
        "_mtime": mtime,
        "state": {
            "lastWatched": mtime,
            "timeWatched": offset,
            "timeOffset": offset,
            "overallTimeWatched": offset,
            "timesWatched": 0,
            "flaggedWatched": 0,
            "duration": duration,
            "video_id": video_id,
            "watched": serde_json::Value::Null,
            "noNotif": false
        }
    })
}

fn build_host(
    store: Arc<InMemoryStore>,
    fetcher: Arc<dyn Fetcher>,
    secrets: Arc<InMemorySecretStore>,
) -> Host {
    let provider = Arc::new(AddonProvider::new(fetcher.clone()));
    Host::new(
        store,
        fetcher,
        secrets,
        provider,
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("build host")
}

/// A simple test fetcher whose answers can be flipped (e.g. outage -> healthy)
/// and that records every URL asked.
struct DynamicFetcher {
    responses: Mutex<Vec<(String, Result<String, FetchError>)>>,
    asked: Mutex<Vec<String>>,
}

impl DynamicFetcher {
    fn new() -> Self {
        Self {
            responses: Mutex::new(Vec::new()),
            asked: Mutex::new(Vec::new()),
        }
    }

    fn set(&self, url: &str, body: Result<&str, FetchError>) {
        let mut responses = self.responses.lock().expect("lock");
        responses.retain(|(u, _)| u != url);
        responses.push((url.to_owned(), body.map(str::to_owned)));
    }

    fn asked_count(&self, url: &str) -> usize {
        self.asked
            .lock()
            .expect("lock")
            .iter()
            .filter(|u| u.as_str() == url)
            .count()
    }
}

impl Fetcher for DynamicFetcher {
    fn fetch_with_headers(
        &self,
        url: &str,
        _headers: &[(&str, &str)],
    ) -> Result<String, FetchError> {
        self.asked.lock().expect("lock").push(url.to_owned());
        let responses = self.responses.lock().expect("lock");
        match responses.iter().find(|(u, _)| u == url) {
            Some((_, res)) => res.clone(),
            None => Err(FetchError::Status { status: 404 }),
        }
    }
}

#[test]
fn multi_entry_migration_publishes_one_snapshot_and_second_run_does_nothing() {
    let store = Arc::new(InMemoryStore::new().holding_watch(vec![
        watch_entry(
            stub(
                Some("com.linvo.cinemeta"),
                "movie",
                "tt0133093",
                "The Matrix",
            ),
            "tt0133093",
            500.0,
            8160.0,
            false,
            1_000,
        ),
        watch_entry(
            stub(
                Some("com.linvo.cinemeta"),
                "series",
                "tt0903747",
                "Breaking Bad",
            ),
            "tt0903747:1:1",
            400.0,
            2820.0,
            false,
            2_000,
        ),
        watch_entry(
            stub(
                Some("org.anime"),
                "series",
                "kitsu:8671",
                "Attack on Titan S2",
            ),
            "kitsu:8671:3",
            300.0,
            1440.0,
            false,
            3_000,
        ),
        watch_entry(
            stub(Some("org.custom"), "series", "custom:99", "Custom Show"),
            "custom:99:1:1",
            100.0,
            1000.0,
            false,
            4_000,
        ),
    ]));
    let fetcher = Arc::new(DynamicFetcher::new());
    fetcher.set(TMDB_FIND_MATRIX, Ok(FIND_MATRIX_BODY));
    fetcher.set(TMDB_FIND_BB, Ok(FIND_BB_BODY));
    fetcher.set(ARM_KITSU_8671, Ok(ARM_AOT_S2_BODY));
    let secrets = Arc::new(InMemorySecretStore::new());
    secrets.write_tmdb_for_test(TMDB_KEY);

    let door = HostDoor::new(build_host(store.clone(), fetcher.clone(), secrets));
    let before_rev = door.snapshot().revision;

    let drained = door.drain();
    let _ = drained.ran;
    let snap = drained
        .snapshot
        .expect("migrating multiple Continue watching entries publishes one Snapshot");
    assert_eq!(
        snap.revision,
        before_rev + 1,
        "one Snapshot for the whole multi-entry migration pass"
    );

    let persisted = store.persisted_watch();
    assert_eq!(persisted.len(), 4);
    assert!(persisted
        .iter()
        .any(|e| e.video.id == "tmdb:603" && e.title.addon().is_none()));
    assert!(persisted
        .iter()
        .any(|e| e.video.id == "tmdb:1396:1:1" && e.title.addon().is_none()));
    assert!(persisted
        .iter()
        .any(|e| e.video.id == "tmdb:1429:2:3" && e.title.addon().is_none()));
    assert!(persisted.iter().any(|e| e.video.id == "custom:99:1:1"));
    assert!(!persisted.iter().any(|e| e.video.id == "tt0133093"));
    assert!(!persisted.iter().any(|e| e.video.id == "tt0903747:1:1"));
    assert!(!persisted.iter().any(|e| e.video.id == "kitsu:8671:3"));

    // Second run changes nothing, asks nothing, and publishes no Snapshot.
    let find_calls = fetcher.asked_count(TMDB_FIND_BB);
    let arm_calls = fetcher.asked_count(ARM_KITSU_8671);
    let second = door.drain();
    assert!(second.snapshot.is_none());
    assert!(door.migrate_watch().is_none());
    assert_eq!(fetcher.asked_count(TMDB_FIND_BB), find_calls);
    assert_eq!(fetcher.asked_count(ARM_KITSU_8671), arm_calls);
    assert_eq!(door.snapshot().revision, before_rev + 1);
}

#[test]
fn migration_without_continue_watching_change_publishes_no_snapshot() {
    let store = Arc::new(
        InMemoryStore::new()
            .holding_title_links(vec![TitleLink::whole("movie", "tt0133093", TmdbId(603))])
            .holding_watch(vec![
                // Finished movie: never appears on Continue watching.
                watch_entry(
                    stub(
                        Some("com.linvo.cinemeta"),
                        "movie",
                        "tt0133093",
                        "The Matrix",
                    ),
                    "tt0133093",
                    8160.0,
                    8160.0,
                    true,
                    1_000,
                ),
            ]),
    );
    let fetcher = Arc::new(DynamicFetcher::new());
    let secrets = Arc::new(InMemorySecretStore::new());
    let door = HostDoor::new(build_host(store.clone(), fetcher, secrets));
    let before_rev = door.snapshot().revision;
    assert!(door.snapshot().continue_watching.is_empty());

    let snap = door.migrate_watch();
    assert!(
        snap.is_none(),
        "no Snapshot when Continue watching did not change"
    );
    assert_eq!(door.snapshot().revision, before_rev);

    // The underlying store row was still migrated cleanly.
    let persisted = store.persisted_watch();
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0].video.id, "tmdb:603");
}

#[test]
fn migrating_duplicate_legacy_series_card_collapses_continue_watching_and_publishes_one_snapshot() {
    let store = Arc::new(
        InMemoryStore::new()
            .holding_title_links(vec![TitleLink::whole("series", "tt0903747", TmdbId(1396))])
            .holding_watch(vec![
                watch_entry(
                    stub(
                        Some("com.linvo.cinemeta"),
                        "series",
                        "tt0903747",
                        "Breaking Bad",
                    ),
                    "tt0903747:1:1",
                    2820.0,
                    2820.0,
                    true,
                    2_000,
                ),
                watch_entry(
                    stub(None, "series", "tmdb:1396", "Breaking Bad"),
                    "tmdb:1396:1:2",
                    500.0,
                    2820.0,
                    false,
                    3_000,
                ),
            ]),
    );
    let fetcher = Arc::new(DynamicFetcher::new());
    let secrets = Arc::new(InMemorySecretStore::new());
    let door = HostDoor::new(build_host(store.clone(), fetcher, secrets));
    assert_eq!(door.snapshot().continue_watching.len(), 2);

    let snap = door
        .migrate_watch()
        .expect("collapsing duplicate Continue watching cards publishes one Snapshot");
    assert_eq!(snap.continue_watching.len(), 1);
    assert_eq!(snap.continue_watching[0].title.id(), "tmdb:1396");
    assert_eq!(snap.continue_watching[0].video.id, "tmdb:1396:1:2");

    let persisted = store.persisted_watch();
    assert!(persisted.iter().any(|e| e.video.id == "tmdb:1396:1:1"));
    assert!(persisted.iter().any(|e| e.video.id == "tmdb:1396:1:2"));
    assert!(!persisted.iter().any(|e| e.video.id == "tt0903747:1:1"));
}

#[test]
fn offline_outage_leaves_entries_unchanged_and_retries_when_services_return() {
    let store = Arc::new(InMemoryStore::new().holding_watch(vec![
        watch_entry(
            stub(
                Some("com.linvo.cinemeta"),
                "movie",
                "tt0133093",
                "The Matrix",
            ),
            "tt0133093",
            500.0,
            8160.0,
            false,
            1_000,
        ),
        watch_entry(
            stub(
                Some("org.anime"),
                "series",
                "kitsu:8671",
                "Attack on Titan S2",
            ),
            "kitsu:8671:3",
            300.0,
            1440.0,
            false,
            2_000,
        ),
    ]));
    let fetcher = Arc::new(DynamicFetcher::new());
    fetcher.set(
        TMDB_FIND_MATRIX,
        Err(FetchError::Unreachable {
            detail: "offline".to_owned(),
        }),
    );
    fetcher.set(
        ARM_KITSU_8671,
        Err(FetchError::Unreachable {
            detail: "offline".to_owned(),
        }),
    );
    let secrets = Arc::new(InMemorySecretStore::new());
    secrets.write_tmdb_for_test(TMDB_KEY);

    let mut host = build_host(store.clone(), fetcher.clone(), secrets);
    assert!(host.migrate_watch().is_none());
    assert!(store
        .persisted_watch()
        .iter()
        .any(|e| e.video.id == "tt0133093"));
    assert!(store
        .persisted_watch()
        .iter()
        .any(|e| e.video.id == "kitsu:8671:3"));
    assert!(
        store.persisted_arm_misses().is_empty(),
        "an outage must never be recorded as an ARM miss"
    );

    // Services return -> next migration pass succeeds.
    fetcher.set(TMDB_FIND_MATRIX, Ok(FIND_MATRIX_BODY));
    fetcher.set(ARM_KITSU_8671, Ok(ARM_AOT_S2_BODY));
    let snap = host
        .migrate_watch()
        .expect("retry after outage migrates both entries");
    assert!(snap
        .continue_watching
        .iter()
        .any(|c| c.title.id() == "tmdb:603"));
    assert!(snap
        .continue_watching
        .iter()
        .any(|c| c.title.id() == "tmdb:1429" && c.video.id == "tmdb:1429:2:3"));
}

#[test]
fn definitive_arm_miss_and_unknown_season_stay_unchanged() {
    let store = Arc::new(InMemoryStore::new().holding_watch(vec![
        watch_entry(
            stub(Some("org.anime"), "series", "kitsu:99999", "Unmapped Anime"),
            "kitsu:99999:1",
            100.0,
            1440.0,
            false,
            1_000,
        ),
        watch_entry(
            stub(Some("org.anime"), "series", "kitsu:12", "One Piece"),
            "kitsu:12:500",
            200.0,
            1440.0,
            false,
            2_000,
        ),
    ]));
    let fetcher = Arc::new(DynamicFetcher::new());
    fetcher.set(ARM_KITSU_99999, Ok("null"));
    fetcher.set(ARM_KITSU_12, Ok(ARM_ONE_PIECE_BODY));
    let secrets = Arc::new(InMemorySecretStore::new());
    let mut host = build_host(store.clone(), fetcher.clone(), secrets);

    assert!(host.migrate_watch().is_none());
    assert_eq!(store.persisted_arm_misses().len(), 1);
    assert_eq!(store.persisted_arm_misses()[0].source_id, "kitsu:99999");
    assert!(store
        .persisted_watch()
        .iter()
        .any(|e| e.video.id == "kitsu:12:500"));

    // Second pass honours the fresh miss and kept unknown-season link.
    assert!(host.migrate_watch().is_none());
    assert_eq!(fetcher.asked_count(ARM_KITSU_99999), 1);
    assert_eq!(fetcher.asked_count(ARM_KITSU_12), 1);
}

#[test]
fn arm_disabled_and_missing_tmdb_key_wait_until_enabled() {
    let store = Arc::new(InMemoryStore::new().holding_watch(vec![
        watch_entry(
            stub(
                Some("com.linvo.cinemeta"),
                "movie",
                "tt0133093",
                "The Matrix",
            ),
            "tt0133093",
            500.0,
            8160.0,
            false,
            1_000,
        ),
        watch_entry(
            stub(
                Some("org.anime"),
                "series",
                "kitsu:8671",
                "Attack on Titan S2",
            ),
            "kitsu:8671:3",
            300.0,
            1440.0,
            false,
            2_000,
        ),
    ]));
    let fetcher = Arc::new(DynamicFetcher::new());
    fetcher.set(TMDB_KEY_PING, Ok("{}"));
    fetcher.set(TMDB_FIND_MATRIX, Ok(FIND_MATRIX_BODY));
    fetcher.set(ARM_KITSU_8671, Ok(ARM_AOT_S2_BODY));
    let secrets = Arc::new(InMemorySecretStore::new());
    let mut host = build_host(store.clone(), fetcher.clone(), secrets);

    set_arm_enabled(&mut host, false);
    assert!(host.drain().snapshot.is_none());
    assert_eq!(fetcher.asked_count(TMDB_FIND_MATRIX), 0);
    assert_eq!(fetcher.asked_count(ARM_KITSU_8671), 0);

    set_tmdb_key(&mut host);
    let snap = host
        .drain()
        .snapshot
        .expect("saving TMDB key schedules migration");
    assert!(snap
        .continue_watching
        .iter()
        .any(|c| c.title.id() == "tmdb:603"));
    assert!(snap
        .continue_watching
        .iter()
        .any(|c| c.title.id() == "kitsu:8671"));

    set_arm_enabled(&mut host, true);
    let snap2 = host
        .drain()
        .snapshot
        .expect("re-enabling ARM schedules migration");
    assert!(snap2
        .continue_watching
        .iter()
        .any(|c| c.title.id() == "tmdb:1429" && c.video.id == "tmdb:1429:2:3"));
}

#[test]
fn failing_store_leaves_in_memory_state_untouched() {
    let store = Arc::new(
        InMemoryStore::new()
            .holding_title_links(vec![TitleLink::whole("movie", "tt0133093", TmdbId(603))])
            .holding_watch(vec![watch_entry(
                stub(
                    Some("com.linvo.cinemeta"),
                    "movie",
                    "tt0133093",
                    "The Matrix",
                ),
                "tt0133093",
                500.0,
                8160.0,
                false,
                1_000,
            )]),
    );
    store.failing_writes();
    let fetcher = Arc::new(DynamicFetcher::new());
    let secrets = Arc::new(InMemorySecretStore::new());
    let mut host = build_host(store, fetcher, secrets);

    assert!(host.migrate_watch().is_none());
    assert_eq!(host.snapshot().continue_watching[0].title.id(), "tt0133093");
    assert_eq!(host.snapshot().watch_progress[0].video.id, "tt0133093");
}

/// Fetcher that blocks on TMDB `/find` using two barriers so the test can run
/// `door.pull_remote()` deterministically while migration is off the change lock.
struct BlockingFindFetcher {
    entered: Arc<Barrier>,
    release: Arc<Barrier>,
}

impl Fetcher for BlockingFindFetcher {
    fn fetch_with_headers(
        &self,
        url: &str,
        _headers: &[(&str, &str)],
    ) -> Result<String, FetchError> {
        if url == TMDB_FIND_BB {
            self.entered.wait();
            self.release.wait();
            return Ok(FIND_BB_BODY.to_owned());
        }
        Err(FetchError::Status { status: 404 })
    }
}

#[test]
fn pull_during_and_after_migration_preserves_newer_progress_and_never_restores_old_ids() {
    let store = Arc::new(InMemoryStore::new().holding_watch(vec![watch_entry(
        stub(
            Some("com.linvo.cinemeta"),
            "series",
            "tt0903747",
            "Breaking Bad",
        ),
        "tt0903747:1:1",
        100.0,
        2820.0,
        false,
        1_000,
    )]));
    let entered = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let fetcher = Arc::new(BlockingFindFetcher {
        entered: entered.clone(),
        release: release.clone(),
    });
    let secrets = Arc::new(InMemorySecretStore::new());
    secrets.write_tmdb_for_test(TMDB_KEY);
    let _ = secrets.write(host_core::CredentialKind::StremioAuthKey, "AUTHKEY");
    let stremio = Arc::new(
        FixtureStremio::new()
            .with_account("me@example.org", "pw", "AUTHKEY")
            .holding(vec![remote_item(
                "tt0903747",
                "series",
                "tt0903747:1:1",
                900_000,
                2_820_000,
                "1970-01-01T00:00:05.000Z",
            )]),
    );
    let door = Arc::new(HostDoor::new(
        build_host(store.clone(), fetcher, secrets).with_stremio(stremio.clone()),
    ));

    let door_bg = door.clone();
    let handle = std::thread::spawn(move || door_bg.migrate_watch());

    // Wait until migration is inside TMDB `/find`, holding NO change lock.
    entered.wait();
    let pulled = door.pull_remote();
    assert!(
        pulled.is_some(),
        "pull_remote completes while migration is fetching off the change lock"
    );
    release.wait();

    let migrated = handle
        .join()
        .expect("migration thread joins")
        .expect("migration publishes one Snapshot");
    assert_eq!(migrated.continue_watching.len(), 1);
    assert_eq!(migrated.continue_watching[0].title.id(), "tmdb:1396");
    assert_eq!(migrated.continue_watching[0].video.id, "tmdb:1396:1:1");
    assert_eq!(
        migrated.continue_watching[0].position,
        Some(900.0),
        "newer remote progress pulled during migration must survive"
    );
    assert!(!store
        .persisted_watch()
        .iter()
        .any(|e| e.video.id == "tt0903747:1:1"));

    // A later pull with the account still holding tt0903747 updates tmdb:1396:1:1
    // and never resurrects the old tt0903747 id.
    stremio.replace_library(vec![remote_item(
        "tt0903747",
        "series",
        "tt0903747:1:1",
        1_200_000,
        2_820_000,
        "1970-01-01T00:00:10.000Z",
    )]);
    let after = door
        .pull_remote()
        .expect("later pull updates migrated TMDB entry");
    assert_eq!(after.continue_watching.len(), 1);
    assert_eq!(after.continue_watching[0].title.id(), "tmdb:1396");
    assert_eq!(after.continue_watching[0].video.id, "tmdb:1396:1:1");
    assert_eq!(after.continue_watching[0].position, Some(1_200.0));
    assert!(!store
        .persisted_watch()
        .iter()
        .any(|e| e.video.id == "tt0903747:1:1"));
}

// Local helper trait so tests can seed a TMDB key without making a network ping.
trait SeedTmdb {
    fn write_tmdb_for_test(&self, key: &str);
}

impl SeedTmdb for InMemorySecretStore {
    fn write_tmdb_for_test(&self, key: &str) {
        let _ = SecretStore::write(self, host_core::CredentialKind::TmdbKey, key);
    }
}
