//! Every account call uses the right key (#593, ADR-0063 §3): a Host whose
//! store says an additional profile is in use. Only the account is a fake.

use std::sync::{Arc, Mutex};

use host_core::{
    AccountProfile, AccountUser, Action, Answer, CachedTitle, CodeRead, CredentialKind,
    FixtureClock, FixtureFetcher, FixturePlayer, FixtureProfile, FixtureProvider, FixtureStremio,
    Host, HostDoor, InMemoryAccountCopies, InMemorySecretStore, InMemoryStore, LibraryMeta,
    Observation, PlaybackState, ProfileId, ProfileRecord, Response, SecretStore, SignInCode, Store,
    StremioApi, SyncError, Title, TitleCard, TitleKey, TitleSource, TitleStub, VideoRef,
    WatchProgress, ACTION_VERSION, MAX_CACHED_TITLES,
};
use serde_json::{json, Value};

const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const EXTRA: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const MAIN_KEY: &str = "fixture-main-key";
const ADDON: &str = "https://series.example.org/manifest.json";
const ADDON_ID: &str = "org.example.series";
const EPISODE: &str = "https://stream.example.org/v/one.mkv";
const AT: i64 = 1_600_000_000_000;
const ISO: &str = "2020-01-01T00:00:00.000Z";

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

fn action(body: Value) -> Action {
    Action::parse(&json!({ "version": ACTION_VERSION, "action": body }).to_string())
        .expect("an Action")
}

fn manifest(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","name":"{id}","version":"1.0.0",
             "resources":["meta","stream"],"types":["movie","series"],"catalogs":[]}}"#
    )
}

fn entry(name: &str) -> Value {
    json!({"manifest": serde_json::from_str::<Value>(&manifest(&format!("org.example.{name}"))).unwrap(),
           "transportUrl": format!("https://{name}.example.org/manifest.json"),
           "transportName": "", "flags": {"official": false, "protected": false}})
}

fn item(id: &str, name: &str) -> Value {
    json!({"_id": id, "name": name, "type": "movie", "removed": false, "temp": false,
           "_mtime": ISO, "state": {"timeOffset": 0, "duration": 0}})
}

fn record(open: &str) -> ProfileRecord {
    let listed = |raw: &str, main| AccountProfile {
        id: id(raw),
        name: "Invented".to_owned(),
        has_pin: false,
        can_manage_addons: true,
        main,
        picture: None,
    };
    ProfileRecord {
        account: Some(MAIN.to_owned()),
        owner_known: true,
        // One entry: two or more would start with nobody chosen, and choosing
        // is #596's.
        list: vec![listed(EXTRA, false)],
        open: Some(id(open)),
        ..ProfileRecord::default()
    }
}

fn account() -> FixtureStremio {
    FixtureStremio::new()
        .with_account("ada@example.org", "secret", MAIN_KEY)
        .with_profiles(vec![FixtureProfile::new(MAIN), FixtureProfile::new(EXTRA)])
        .holding(vec![item("tt9000001", "Main's Film")])
        .holding_addons(vec![entry("theirs")])
}

struct Fixture {
    host: Host,
    store: Arc<InMemoryStore>,
    stremio: Arc<FixtureStremio>,
    secrets: Arc<InMemorySecretStore>,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
    extra_key: String,
    /// How many keys the account had seen when the setup was done.
    seen: usize,
}

struct Seed {
    store: InMemoryStore,
    stremio: FixtureStremio,
    extra_key: bool,
}

impl Seed {
    fn new() -> Self {
        let stremio = account();
        stremio.holding_for(id(EXTRA), vec![item("tt9000002", "Extra's Film")]);
        stremio.holding_addons_for(id(EXTRA), vec![entry("mine")]);
        let store = InMemoryStore::new();
        store.write_profiles(&record(EXTRA)).unwrap();
        Self {
            store,
            stremio,
            extra_key: true,
        }
    }

    fn build(self) -> Fixture {
        let stremio = Arc::new(self.stremio);
        let store = Arc::new(self.store);
        let secrets = Arc::new(InMemorySecretStore::new());
        secrets
            .write(CredentialKind::StremioAuthKey, MAIN_KEY)
            .unwrap();
        let extra_key = stremio
            .authenticate_profile(MAIN_KEY, id(EXTRA), None)
            .expect("entering the extra profile")
            .auth_key;
        if self.extra_key {
            secrets
                .write(CredentialKind::ProfileAuthKey(id(EXTRA)), &extra_key)
                .unwrap();
        }
        let seen = stremio.keys_seen().len();
        let player = Arc::new(FixturePlayer::new());
        let clock = Arc::new(FixtureClock::new().at(AT));
        let host = Host::new(
            store.clone(),
            Arc::new(
                FixtureFetcher::new()
                    .serving(ADDON, manifest(ADDON_ID))
                    .serving(
                        "https://added.example.org/manifest.json",
                        manifest("org.example.added"),
                    )
                    .serving(
                        "https://mine.example.org/manifest.json",
                        manifest("org.example.mine"),
                    )
                    .serving(
                        "https://theirs.example.org/manifest.json",
                        manifest("org.example.theirs"),
                    )
                    .serving(
                        "https://series.example.org/meta/movie/tt9000002.json",
                        r#"{"meta":{"id":"tt9000002","type":"movie","name":"Extra's Film"}}"#,
                    ),
            ),
            secrets.clone(),
            Arc::new(FixtureProvider::new()),
            player.clone(),
            clock.clone(),
        )
        .expect("a Host starts")
        .with_stremio(stremio.clone())
        .with_account_copies(Arc::new(InMemoryAccountCopies::new()));
        Fixture {
            host,
            store,
            stremio,
            secrets,
            player,
            clock,
            extra_key,
            seen,
        }
    }
}

impl Fixture {
    fn take(&mut self, body: Value) -> Response {
        let response = self.host.dispatch(action(body)).expect("taken");
        self.host.sync();
        response
    }

    /// The keys the Host has sent since it started.
    fn sent(&self) -> Vec<String> {
        self.stremio.keys_seen().split_off(self.seen)
    }

    /// Let the start's own list read go, which main's key may make.
    fn settle(&mut self) {
        self.host.sync();
        self.seen = self.stremio.keys_seen().len();
    }

    fn only_the_extras_key(&self) {
        let sent = self.sent();
        assert!(!sent.is_empty(), "the account was never asked");
        assert!(
            sent.iter().all(|key| *key == self.extra_key),
            "a key that is not the profile's was sent"
        );
    }

    fn play(&mut self) {
        self.take(json!({
            "type": "play_stream",
            "video": { "type": "movie", "id": "tt0000009" },
            "addon": ADDON_ID,
            "title": { "addon": null, "id": "tt0000009", "type": "movie",
                       "name": "A Film", "poster": null },
            "stream": { "name": "1080p", "playback": { "kind": "direct", "url": EPISODE } },
        }));
        self.player
            .now_reporting(Observation::playing(600.0, 3600.0));
        self.clock.set(AT + 10_000);
        self.host.sample();
        self.host.sync();
    }

    fn extra_item(&self, wanted: &str) -> Option<Value> {
        let held = self.stremio.stored_of(id(EXTRA));
        held.into_iter().find(|item| item["_id"] == wanted)
    }

    /// The push reached the extra's Library and nobody else's.
    fn pushed_to_the_extra_alone(&self) {
        assert!(self.extra_item("tt0000009").is_some(), "nothing was pushed");
        assert!(self
            .stremio
            .stored()
            .iter()
            .all(|item| item["_id"] != "tt0000009"));
        self.only_the_extras_key();
    }
}

fn names(response: &Response) -> Vec<String> {
    match &response.answer {
        Some(Answer::Library(library)) => library
            .entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect(),
        other => panic!("not a Library answer: {other:?}"),
    }
}

fn watched(video: &str, at: i64) -> WatchProgress {
    let stub = TitleStub::parse(&TitleCard {
        addon: None,
        id: video.to_owned(),
        r#type: "movie".to_owned(),
        name: "Kept".to_owned(),
        poster: None,
        background: None,
        logo: None,
    })
    .unwrap();
    let video = VideoRef::parse("movie", video).unwrap();
    let mut entry = WatchProgress::starting(video, stub, Some(600.0), at);
    entry.duration = Some(3600.0);
    entry
}

#[test]
fn the_library_question_uses_the_profiles_key() {
    let mut f = Seed::new().build();

    let response = f.take(json!({ "type": "library" }));

    assert_eq!(names(&response), ["Extra's Film"]);
    f.only_the_extras_key();
}

#[test]
fn saving_to_the_library_uses_the_profiles_key() {
    let mut f = Seed::new().build();

    f.take(json!({ "type": "save_to_library", "title": {
        "addon": null, "id": "tt0000009", "type": "movie", "name": "A Film", "poster": null }}));

    f.pushed_to_the_extra_alone();
}

#[test]
fn removing_from_the_library_uses_the_profiles_key() {
    let mut f = Seed::new().build();

    f.take(json!({ "type": "remove_from_library",
                   "title": { "type": "movie", "id": "tt9000002" } }));

    let item = f.extra_item("tt9000002").expect("the extra's item");
    assert_eq!(item["removed"], true);
    f.only_the_extras_key();
}

#[test]
fn the_account_answer_is_the_profiles() {
    let mut f = Seed::new().build();

    f.take(json!({ "type": "stremio_account" }));

    f.only_the_extras_key();
}

#[test]
fn an_opened_title_is_pulled_with_the_profiles_key() {
    let mut f = Seed::new().build();
    f.take(json!({ "type": "add_addon", "url": ADDON }));

    let _ = f
        .host
        .dispatch(action(json!({ "type": "open_title", "addon": ADDON_ID,
        "title": { "type": "movie", "id": "tt9000002" } })));
    f.host.sync();

    assert!(f.stremio.calls().contains(&"library".to_owned()));
    f.only_the_extras_key();
}

#[test]
fn the_whole_pull_uses_the_profiles_key_and_fills_its_rows() {
    let mut seed = Seed::new();
    let mut theirs = item("tt9000002", "Extra's Film");
    theirs["state"] =
        json!({ "video_id": "tt9000002", "timeOffset": 90_000, "duration": 3_600_000 });
    seed.stremio = account();
    seed.stremio.holding_for(id(EXTRA), vec![theirs]);
    let mut f = seed.build();

    f.host.pull_remote();

    f.only_the_extras_key();
    let rows = f
        .store
        .for_profile(&id(EXTRA))
        .read_watch_progress()
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert!(f
        .store
        .for_profile(&ProfileId::local())
        .read_watch_progress()
        .unwrap()
        .is_empty());
}

#[test]
fn a_pause_pushes_with_the_profiles_key() {
    let mut f = Seed::new().build();
    f.play();

    f.take(json!({ "type": "set_paused", "paused": true }));

    f.pushed_to_the_extra_alone();
}

#[test]
fn a_stop_pushes_with_the_profiles_key() {
    let mut f = Seed::new().build();
    f.play();

    f.take(json!({ "type": "stop_playback" }));

    f.pushed_to_the_extra_alone();
}

#[test]
fn an_ended_stream_pushes_with_the_profiles_key() {
    let mut f = Seed::new().build();
    f.play();

    f.player.now_reporting(Observation {
        state: PlaybackState::Ended,
        ..Observation::playing(3600.0, 3600.0)
    });
    f.clock.set(AT + 20_000);
    f.host.sample();
    f.host.sync();

    f.pushed_to_the_extra_alone();
}

#[test]
fn leaving_pushes_with_the_profiles_key() {
    let mut f = Seed::new().build();
    f.play();

    assert!(f.host.shutdown());

    f.pushed_to_the_extra_alone();
}

#[test]
fn leaving_through_the_door_pushes_with_the_profiles_key() {
    let mut f = Seed::new().build();
    f.play();
    let (stremio, extra) = (f.stremio.clone(), f.extra_key.clone());

    assert!(HostDoor::new(f.host).shutdown());

    assert!(stremio
        .stored_of(id(EXTRA))
        .iter()
        .any(|item| item["_id"] == "tt0000009"));
    assert!(stremio
        .keys_seen()
        .split_off(f.seen)
        .iter()
        .all(|key| *key == extra));
}

#[test]
fn an_edited_row_pushes_with_the_profiles_key() {
    let seed = Seed::new();
    seed.store
        .for_profile(&id(EXTRA))
        .write_watch_progress(&watched("tt0000009", AT - 1))
        .unwrap();
    let mut f = seed.build();

    f.take(json!({ "type": "mark_watched", "title": { "type": "movie", "id": "tt0000009" } }));

    f.pushed_to_the_extra_alone();
}

/// Turn Addon sync on, choose where asked, and add an Addon.
fn sync_addons(f: &mut Fixture) {
    f.take(json!({ "type": "set_addon_sync", "enabled": true }));
    f.take(json!({ "type": "add_addon", "url": "https://added.example.org/manifest.json" }));
}

fn addresses(entries: &[Value]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|entry| entry["transportUrl"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn addon_sync_reads_and_writes_with_the_profiles_key() {
    let mut f = Seed::new().build();

    sync_addons(&mut f);

    let theirs = addresses(&f.stremio.stored_addons_of(id(EXTRA)));
    assert!(theirs.contains(&"https://added.example.org/manifest.json".to_owned()));
    assert_eq!(
        addresses(&f.stremio.stored_addons()),
        ["https://theirs.example.org/manifest.json"]
    );
    assert!(f
        .stremio
        .calls()
        .contains(&"set_addon_collection".to_owned()));
    f.only_the_extras_key();
}

/// Everything that reaches the account, once each.
fn everything(f: &mut Fixture) {
    let _ = f.host.dispatch(action(json!({ "type": "library" })));
    let _ = f
        .host
        .dispatch(action(json!({ "type": "stremio_account" })));
    let _ = f
        .host
        .dispatch(action(json!({ "type": "save_to_library", "title": {
        "addon": null, "id": "tt0000009", "type": "movie", "name": "A Film", "poster": null }})));
    let _ = f
        .host
        .dispatch(action(json!({ "type": "remove_from_library",
        "title": { "type": "movie", "id": "tt9000002" } })));
    f.play();
    f.take(json!({ "type": "set_paused", "paused": true }));
    f.host.pull_remote();
    let _ = f
        .host
        .dispatch(action(json!({ "type": "set_addon_sync", "enabled": true })));
    f.host.sync();
    f.host.shutdown();
}

#[test]
fn a_missing_key_sends_nothing_with_another() {
    let mut seed = Seed::new();
    seed.extra_key = false;
    let mut f = seed.build();
    f.settle();

    everything(&mut f);

    assert_eq!(f.sent(), Vec::<String>::new());
}

#[test]
fn a_refused_key_is_not_replaced_and_not_retried() {
    let mut f = Seed::new().build();
    f.settle();
    f.stremio.revoking_keys_of(id(EXTRA));
    f.play();

    f.take(json!({ "type": "set_paused", "paused": true }));
    f.host.sync();

    assert_eq!(f.sent(), [f.extra_key.clone()], "one try, one key");
    everything(&mut f);
    f.only_the_extras_key();
}

#[test]
fn main_and_the_local_place_use_the_signed_in_key() {
    for open in [MAIN, "local"] {
        let seed = Seed::new();
        seed.store.write_profiles(&record(open)).unwrap();
        let mut f = seed.build();

        let response = f.take(json!({ "type": "library" }));

        assert_eq!(names(&response), ["Main's Film"]);
        assert!(f.sent().iter().all(|key| key == MAIN_KEY));
    }
}

#[test]
fn a_profiles_key_alone_counts_as_signed_in() {
    let f = Seed::new().build();
    let f = {
        f.secrets.remove(CredentialKind::StremioAuthKey).unwrap();
        Host::new(
            f.store.clone(),
            Arc::new(FixtureFetcher::new()),
            f.secrets.clone(),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixtureClock::new()),
        )
        .unwrap()
    };

    assert!(f.snapshot().protection.stremio_held);
}

fn cached(n: usize) -> CachedTitle {
    CachedTitle {
        title: Title {
            addon: None,
            id: format!("tt{n:07}"),
            key: TitleKey::Tmdb { id: n as u32 },
            r#type: "movie".to_owned(),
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
        },
        source: TitleSource::Addon,
        // The older the smaller: the first is the first to go.
        read_at: AT - (MAX_CACHED_TITLES as i64 + 10) + n as i64,
        status: None,
        next_episode: None,
    }
}

#[test]
fn eviction_keeps_the_titles_of_every_profiles_watch_progress_after_a_restart() {
    let mut seed = Seed::new();
    seed.store = seed
        .store
        .holding_titles((1..=MAX_CACHED_TITLES + 3).map(cached).collect());
    // Main's and the local place's, neither of them in use.
    seed.store
        .for_profile(&id(MAIN))
        .write_watch_progress(&watched("tt0000001", AT))
        .unwrap();
    seed.store
        .for_profile(&ProfileId::local())
        .write_watch_progress(&watched("tt0000002", AT))
        .unwrap();
    let mut f = seed.build();

    f.host.pull_remote();

    let kept: Vec<String> = f
        .store
        .persisted_titles()
        .into_iter()
        .map(|held| held.title.id)
        .collect();
    assert_eq!(kept.len(), MAX_CACHED_TITLES);
    for wanted in ["tt0000001", "tt0000002"] {
        assert!(kept.contains(&wanted.to_owned()), "{wanted} was evicted");
    }
}

#[test]
fn a_title_kept_later_evicts_none_of_another_profiles_watch_progress() {
    let mut seed = Seed::new();
    seed.store = seed
        .store
        .holding_titles((1..=MAX_CACHED_TITLES).map(cached).collect());
    seed.store
        .for_profile(&id(MAIN))
        .write_watch_progress(&watched("tt0000001", AT))
        .unwrap();
    let mut f = seed.build();
    f.host.pull_remote();
    f.take(json!({ "type": "add_addon", "url": ADDON }));

    f.take(json!({ "type": "open_title", "addon": ADDON_ID,
        "title": { "type": "movie", "id": "tt9000002" } }));

    let kept: Vec<String> = f
        .store
        .persisted_titles()
        .into_iter()
        .map(|held| held.title.id)
        .collect();
    assert!(kept.contains(&"tt9000002".to_owned()));
    assert!(
        !kept.contains(&"tt0000002".to_owned()),
        "nothing was evicted"
    );
    assert!(kept.contains(&"tt0000001".to_owned()), "main's was evicted");
}

#[test]
fn a_data_file_is_taken_into_the_profile_in_use() {
    let mut f = Seed::new().build();
    f.take(json!({ "type": "add_addon", "url": ADDON }));
    let file = f.host.export_data(None).unwrap().0;
    f.take(json!({ "type": "remove_addon", "id": ADDON_ID }));

    f.host.import_data(file.as_bytes(), |_| Ok(())).unwrap();

    assert_eq!(
        f.store.for_profile(&id(EXTRA)).read_addons().unwrap().len(),
        1
    );
    assert!(f
        .store
        .for_profile(&ProfileId::local())
        .read_addons()
        .unwrap()
        .is_empty());
}

/// A `StremioApi` that runs what it was given during the next full Library read.
struct During {
    rest: FixtureStremio,
    meanwhile: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl StremioApi for During {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.rest.login(email, password)
    }
    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        let items = self.rest.library(key, ids);
        let meanwhile = self.meanwhile.lock().unwrap().take();
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        items
    }
    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.rest.library_meta(key)
    }
    fn put_library(&self, key: &str, items: &[Value]) -> Result<(), SyncError> {
        self.rest.put_library(key, items)
    }
    fn create_code(&self) -> Result<SignInCode, SyncError> {
        self.rest.create_code()
    }
    fn read_code(&self, code: &str) -> Result<CodeRead, SyncError> {
        self.rest.read_code(code)
    }
    fn user(&self, key: &str) -> Result<AccountUser, SyncError> {
        self.rest.user(key)
    }
    fn addon_collection(&self, key: &str) -> Result<Vec<Value>, SyncError> {
        self.rest.addon_collection(key)
    }
    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.rest.set_addon_collection(key, entries)
    }
}

#[test]
fn a_library_answer_from_the_account_before_does_not_come_back() {
    let stremio = Arc::new(During {
        rest: account(),
        meanwhile: Mutex::new(None),
    });
    let secrets = Arc::new(InMemorySecretStore::new());
    secrets
        .write(CredentialKind::StremioAuthKey, MAIN_KEY)
        .unwrap();
    let host = Host::new(
        Arc::new(InMemoryStore::new()),
        Arc::new(FixtureFetcher::new()),
        secrets,
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .unwrap()
    .with_stremio(stremio.clone());
    let door = Arc::new(HostDoor::new(host));
    let signing_out = Arc::clone(&door);
    *stremio.meanwhile.lock().unwrap() = Some(Box::new(move || {
        signing_out
            .dispatch(action(json!({ "type": "sign_out_stremio" })))
            .expect("signing out");
    }));

    let during = door.dispatch(action(json!({ "type": "library" }))).unwrap();
    assert_eq!(names(&during), Vec::<String>::new());

    // The next account's read fails, so only the cache can speak.
    door.dispatch(action(json!({ "type": "sign_in_stremio",
        "email": "ada@example.org", "password": "secret" })))
        .expect("signing in");
    stremio.rest.failing_library();
    let after = door.dispatch(action(json!({ "type": "library" }))).unwrap();
    assert_eq!(names(&after), Vec::<String>::new());
}

/// A `Fetcher` that runs what it was given during the next fetch.
struct FetchDuring {
    meanwhile: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl host_core::Fetcher for FetchDuring {
    fn fetch_with_headers(
        &self,
        _url: &str,
        _headers: &[(&str, &str)],
    ) -> Result<String, host_core::FetchError> {
        let meanwhile = self.meanwhile.lock().unwrap().take();
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        Ok(manifest("org.example.added"))
    }
}

#[test]
fn an_addon_asked_for_under_the_account_before_is_not_added() {
    let fetcher = Arc::new(FetchDuring {
        meanwhile: Mutex::new(None),
    });
    let store = Arc::new(InMemoryStore::new());
    let host = Host::new(
        store.clone(),
        fetcher.clone(),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .unwrap()
    .with_stremio(Arc::new(account()));
    let door = Arc::new(HostDoor::new(host));
    let signing_in = Arc::clone(&door);
    *fetcher.meanwhile.lock().unwrap() = Some(Box::new(move || {
        signing_in
            .dispatch(action(json!({ "type": "sign_in_stremio",
                "email": "ada@example.org", "password": "secret" })))
            .expect("signing in");
    }));

    let refused = door
        .dispatch(action(json!({ "type": "add_addon",
            "url": "https://added.example.org/manifest.json" })))
        .expect_err("not added");

    assert_eq!(
        refused,
        host_core::ActionError::Fetch {
            detail: "the account changed; it was not added, add it again".to_owned()
        }
    );

    assert!(door.snapshot().addons.is_empty());
    assert!(store.persisted_addons().is_empty());
}
