//! Watch progress is pulled when a Title is opened and when the app comes back
//! to the front (#554, ADR-0061 §4). The account is `FixtureStremio` behind a
//! gate; nothing here reaches a network.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use host_core::{
    Action, Addon, CodeRead, FixtureClock, FixtureFetcher, FixturePlayer, FixtureProvider,
    FixtureStremio, Host, HostDoor, InMemorySecretStore, InMemoryStore, LibraryMeta, Observation,
    Playback, Provider, ResourceRequest, SecretBackend, SignInCode, Store, Stream, StremioApi,
    Subtitle, SyncError, TitleLink, TmdbId, ACTION_VERSION,
};
use serde_json::{json, Value};

const SERIES: &str = "https://series.example.org/manifest.json";
const SERIES_ID: &str = "org.example.series";
const META_URL: &str = "https://series.example.org/meta/series/tt0903747.json";
const SERIES_META: &str = include_str!("fixtures/cinemeta-meta-series.json");
const MOVIE_META_URL: &str = "https://series.example.org/meta/movie/tt0133093.json";
const MOVIE_META: &str = r#"{"meta":{"id":"tt0133093","type":"movie","name":"A Film"}}"#;
const EPISODE: &str = "https://stream.example.org/v/episode.mkv";
const TITLE: &str = "tt0903747";
const VIDEO: &str = "tt0903747:1:2";
const FILM: &str = "tt0133093";

/// 2020-01-01T00:00:00.000Z — when the account was written to.
const REMOTE_AT: i64 = 1_577_836_800_000;
const REMOTE_ISO: &str = "2020-01-01T00:00:00.000Z";
const OLDER: i64 = REMOTE_AT - 1_000_000;
const MINUTE: i64 = 60_000;

/// A failure guard, not an assertion about speed.
const REACHED: Duration = Duration::from_secs(5);

/// Where calls of one kind park while the gate is shut.
#[derive(Default)]
struct Gate {
    state: Mutex<(bool, usize)>,
    cv: Condvar,
}

impl Gate {
    fn shut(&self) {
        self.state.lock().unwrap().0 = true;
    }

    fn open(&self) {
        self.state.lock().unwrap().0 = false;
        self.cv.notify_all();
    }

    fn pass(&self) {
        let mut state = self.state.lock().unwrap();
        state.1 += 1;
        self.cv.notify_all();
        let (_state, waited) = self
            .cv
            .wait_timeout_while(state, REACHED * 2, |state| state.0)
            .unwrap();
        assert!(!waited.timed_out(), "the gate was never opened");
    }

    fn entered(&self) -> usize {
        self.state.lock().unwrap().1
    }

    fn wait_entered(&self, count: usize) {
        let state = self.state.lock().unwrap();
        let (_state, waited) = self
            .cv
            .wait_timeout_while(state, REACHED, |state| state.1 < count)
            .unwrap();
        assert!(!waited.timed_out(), "the gate was never reached");
    }
}

struct Account {
    inner: FixtureStremio,
    library: Gate,
    offline: AtomicBool,
}

impl StremioApi for Account {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.inner.login(email, password)
    }

    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        self.library.pass();
        let answer = self.inner.library(key, ids);
        if self.offline.load(Ordering::SeqCst) {
            return Err(SyncError::Unreachable {
                detail: "offline".to_owned(),
            });
        }
        answer
    }

    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.inner.library_meta(key)
    }

    fn put_library(&self, key: &str, items: &[Value]) -> Result<(), SyncError> {
        self.inner.put_library(key, items)
    }

    fn create_code(&self) -> Result<SignInCode, SyncError> {
        unimplemented!("no test here signs in by code")
    }

    fn read_code(&self, _code: &str) -> Result<CodeRead, SyncError> {
        unimplemented!("no test here signs in by code")
    }

    fn user(&self, key: &str) -> Result<host_core::AccountUser, SyncError> {
        self.inner.user(key)
    }
    fn addon_collection(&self, key: &str) -> Result<Vec<Value>, SyncError> {
        self.inner.addon_collection(key)
    }

    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.inner.set_addon_collection(key, entries)
    }
}

struct Streams {
    inner: FixtureProvider,
    gate: Gate,
}

impl Provider for Streams {
    fn streams(
        &self,
        addon: &Addon,
        requested: &ResourceRequest,
    ) -> Result<Vec<Stream>, host_core::ActionError> {
        self.gate.pass();
        self.inner.streams(addon, requested)
    }

    fn subtitles(
        &self,
        addon: &Addon,
        requested: &ResourceRequest,
    ) -> Result<Vec<Subtitle>, host_core::ActionError> {
        self.inner.subtitles(addon, requested)
    }
}

struct Fixture {
    door: Arc<HostDoor>,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
    account: Arc<Account>,
    provider: Arc<Streams>,
}

fn action(body: Value) -> Action {
    Action::parse(&format!(
        r#"{{"version":{ACTION_VERSION},"action":{body}}}"#
    ))
    .expect("an Action")
}

fn fixture_with(links: Vec<TitleLink>) -> Fixture {
    let player = Arc::new(FixturePlayer::new());
    let clock = Arc::new(FixtureClock::new().at(OLDER));
    let account = Arc::new(Account {
        inner: FixtureStremio::new().with_account("me@example.org", "hunter2", "AUTHKEY"),
        library: Gate::default(),
        offline: AtomicBool::new(false),
    });
    let provider = Arc::new(Streams {
        inner: FixtureProvider::new().offering(
            SERIES_ID,
            vec![Stream {
                name: None,
                description: None,
                playback: Playback::Direct {
                    url: EPISODE.to_owned(),
                },
                filename: None,
                binge_group: None,
                video_size: None,
            }],
        ),
        gate: Gate::default(),
    });
    let manifest = format!(
        r#"{{"id":"{SERIES_ID}","name":"Series","version":"1.0.0",
             "resources":["meta","stream"],"types":["movie","series"],"catalogs":[]}}"#
    );
    let host = Host::new(
        Arc::new(InMemoryStore::new().holding_title_links(links)) as Arc<dyn Store>,
        Arc::new(
            FixtureFetcher::new()
                .serving(SERIES, manifest)
                .serving(META_URL, SERIES_META)
                .serving(MOVIE_META_URL, MOVIE_META),
        ),
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
        provider.clone(),
        player.clone(),
        clock.clone(),
    )
    .expect("a Host starts")
    .with_stremio(account.clone());
    let door = Arc::new(HostDoor::new(host));
    door.dispatch(action(json!({ "type": "add_addon", "url": SERIES })))
        .expect("configuring the Addon");

    Fixture {
        door,
        player,
        clock,
        account,
        provider,
    }
}

impl Fixture {
    fn act(&self, body: Value) {
        self.door
            .dispatch(action(body))
            .expect("an Action is taken");
    }

    fn sign_in(&self) {
        self.act(json!({
            "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2"
        }));
        self.sync();
    }

    /// Run all the account sync waiting, and answer whether a Snapshot came of it.
    fn sync(&self) -> bool {
        let mut published = false;
        loop {
            let synced = self.door.sync();
            published |= synced.snapshot.is_some();
            if synced.ran == 0 {
                return published;
            }
        }
    }

    fn open(&self, r#type: &str, id: &str) {
        self.act(json!({
            "type": "open_title", "addon": SERIES_ID,
            "title": { "type": r#type, "id": id }
        }));
    }

    fn play(&self, r#type: &str, title: &str, video: &str) {
        self.act(json!({
            "type": "play_stream",
            "video": { "type": r#type, "id": video },
            "addon": SERIES_ID,
            "title": { "addon": SERIES_ID, "id": title, "type": r#type,
                       "name": "A Title", "poster": null },
            "stream": { "name": "1080p",
                        "playback": { "kind": "direct", "url": EPISODE } },
        }));
    }

    fn watching(&self, position: f64, at: i64) {
        self.player
            .now_reporting(Observation::playing(position, 2820.0));
        self.clock.set(at);
        self.door.sample();
    }

    /// Watch a Video to 300 s with no account, and stop.
    fn watched_here(&self, r#type: &str, title: &str, video: &str) {
        self.play(r#type, title, video);
        self.watching(300.0, OLDER + 10_000);
        self.act(json!({ "type": "stop_playback" }));
        self.player.now_reporting(Observation::idle());
        self.door.sample();
    }

    /// Signed in, with the sign-in's own pull long past, and the account then
    /// written to by another device.
    fn signed_in_then(&self, items: Vec<Value>) {
        self.sign_in();
        self.account.inner.replace_library(items);
        self.later(2 * MINUTE);
    }

    fn later(&self, millis: i64) {
        self.clock.tick(millis);
    }

    fn position(&self, video: &str) -> Option<f64> {
        self.door
            .snapshot()
            .watch_progress
            .iter()
            .find(|entry| entry.video.id == video)
            .and_then(|entry| entry.position)
    }

    /// The ids of each read of the account since `from`.
    fn reads(&self, from: usize) -> Vec<Option<Vec<String>>> {
        self.account.inner.library_ids().split_off(from)
    }

    fn read_count(&self) -> usize {
        self.account.inner.library_ids().len()
    }

    fn on_a_thread(&self, call: impl FnOnce(&HostDoor) + Send + 'static) -> mpsc::Receiver<()> {
        let door = self.door.clone();
        let (done, finished) = mpsc::channel();
        thread::spawn(move || {
            call(&door);
            let _ = done.send(());
        });
        finished
    }
}

fn fixture() -> Fixture {
    fixture_with(Vec::new())
}

fn item(id: &str, r#type: &str, video: &str, offset_ms: i64) -> Value {
    json!({
        "_id": id, "name": "A Title", "type": r#type,
        "removed": false, "temp": false, "_mtime": REMOTE_ISO,
        "state": { "video_id": video, "timeOffset": offset_ms, "duration": 2_820_000 }
    })
}

fn newer() -> Value {
    item(TITLE, "series", VIDEO, 900_000)
}

#[test]
fn opening_a_title_answers_at_once_and_then_takes_what_is_newer() {
    let f = fixture();
    f.watched_here("series", TITLE, VIDEO);
    f.signed_in_then(vec![newer()]);
    let before = f.read_count();

    f.open("series", TITLE);
    assert_eq!(
        f.read_count(),
        before,
        "opening never waits for the account"
    );
    assert_eq!(f.position(VIDEO), Some(300.0));

    assert!(f.sync(), "what moved is published");
    assert_eq!(f.position(VIDEO), Some(900.0));
    assert_eq!(f.reads(before), [Some(vec![TITLE.to_owned()])]);
}

#[test]
fn a_title_with_nothing_newer_publishes_nothing() {
    let f = fixture();
    f.watched_here("series", TITLE, VIDEO);
    f.signed_in_then(vec![item(TITLE, "series", VIDEO, 300_000)]);

    f.open("series", TITLE);

    assert!(!f.sync());
}

#[test]
fn one_title_is_read_at_most_once_a_minute_and_another_on_its_own() {
    let f = fixture();
    f.signed_in_then(Vec::new());
    let before = f.read_count();

    f.open("series", TITLE);
    f.sync();
    f.later(MINUTE - 1);
    f.open("series", TITLE);
    f.sync();
    assert_eq!(f.read_count(), before + 1);

    f.open("movie", FILM);
    f.sync();
    assert_eq!(f.reads(before).len(), 2, "another Title is its own");

    f.later(1);
    f.open("series", TITLE);
    f.sync();
    assert_eq!(f.read_count(), before + 3);
}

#[test]
fn a_whole_pull_just_done_makes_a_title_pull_unnecessary_for_a_minute() {
    let f = fixture();
    f.sign_in();
    let before = f.read_count();

    f.later(MINUTE - 1);
    f.open("series", TITLE);
    f.sync();
    assert_eq!(f.read_count(), before);

    f.later(1);
    f.open("series", TITLE);
    f.sync();
    assert_eq!(f.read_count(), before + 1);
}

#[test]
fn a_failed_pull_counts_and_is_tried_again_after_a_minute() {
    let f = fixture();
    f.watched_here("series", TITLE, VIDEO);
    f.signed_in_then(vec![newer()]);
    f.account.offline.store(true, Ordering::SeqCst);
    let before = f.read_count();

    f.open("series", TITLE);
    assert!(!f.sync());
    f.account.offline.store(false, Ordering::SeqCst);
    f.open("series", TITLE);
    f.sync();
    assert_eq!(f.read_count(), before + 1, "not asked at every click");

    f.later(MINUTE);
    f.open("series", TITLE);
    assert!(f.sync());
    assert_eq!(f.position(VIDEO), Some(900.0));
}

#[test]
fn a_host_with_no_account_asks_nothing() {
    let f = fixture();

    f.open("series", TITLE);
    f.door.came_back();
    f.sync();

    assert!(f.account.inner.calls().is_empty());
}

#[test]
fn an_item_held_under_tmdbs_id_is_taken() {
    let f = fixture_with(vec![TitleLink::whole("series", TITLE, TmdbId(1396))]);
    f.watched_here("series", TITLE, VIDEO);
    f.signed_in_then(vec![item("tmdb:1396", "series", "tmdb:1396:1:2", 900_000)]);
    let before = f.read_count();

    f.open("series", TITLE);
    f.sync();

    assert_eq!(f.position(VIDEO), Some(900.0));
    let asked = f
        .reads(before)
        .remove(0)
        .expect("one Title, not the Library");
    assert!(asked.contains(&TITLE.to_owned()));
    assert!(asked.contains(&"tmdb:1396".to_owned()));
}

#[test]
fn a_film_and_a_series_sharing_a_tmdb_number_stay_apart() {
    let f = fixture_with(vec![
        TitleLink::whole("series", TITLE, TmdbId(1396)),
        TitleLink::whole("movie", FILM, TmdbId(1396)),
    ]);
    f.watched_here("series", TITLE, VIDEO);
    f.watched_here("movie", FILM, FILM);
    f.signed_in_then(vec![item("tmdb:1396", "movie", "tmdb:1396", 900_000)]);

    f.open("series", TITLE);
    assert!(!f.sync(), "the film's item says nothing of the series");
    assert_eq!(f.position(FILM), Some(300.0));

    f.open("movie", FILM);
    f.sync();
    assert_eq!(f.position(FILM), Some(900.0));
    assert_eq!(f.position(VIDEO), Some(300.0));
}

#[test]
fn the_video_playing_keeps_its_own_position() {
    let f = fixture();
    f.signed_in_then(Vec::new());
    f.play("series", TITLE, VIDEO);
    f.watching(400.0, REMOTE_AT - 100);
    f.sync();
    f.account.inner.replace_library(vec![newer()]);
    f.clock.set(REMOTE_AT + 5 * MINUTE);

    f.open("series", TITLE);
    f.sync();
    assert_eq!(f.position(VIDEO), Some(400.0));

    f.watching(410.0, REMOTE_AT + 6 * MINUTE);
    f.act(json!({ "type": "stop_playback" }));
    assert_eq!(f.position(VIDEO), Some(410.0), "and nothing moves it back");
}

#[test]
fn a_push_owed_for_the_same_title_ends_the_same_in_either_order() {
    // Paused before the account's write, the account keeps its own; after it,
    // the pause is the newer write. A pull changes neither.
    for (paused_at, kept) in [
        (REMOTE_AT - 100, 900_000),
        (REMOTE_AT + 5 * MINUTE, 400_000),
    ] {
        for pull_first in [false, true] {
            let f = fixture();
            f.signed_in_then(Vec::new());
            f.play("series", TITLE, VIDEO);
            f.watching(400.0, REMOTE_AT - 100);
            f.sync();
            f.account.inner.replace_library(vec![newer()]);
            f.clock.set(paused_at);
            if pull_first {
                f.door.came_back();
                f.sync();
            }
            f.act(json!({ "type": "set_paused", "paused": true }));
            f.open("series", TITLE);
            f.sync();
            f.later(2 * MINUTE);
            f.open("series", TITLE);
            f.sync();

            assert_eq!(f.position(VIDEO), Some(400.0), "pull first: {pull_first}");
            let held = f.account.inner.stored();
            assert_eq!(
                held[0]["state"]["timeOffset"], kept,
                "pull first: {pull_first}"
            );
        }
    }
}

#[test]
fn a_pull_of_a_title_signed_out_of_meanwhile_is_dropped() {
    let f = fixture();
    f.watched_here("series", TITLE, VIDEO);
    f.signed_in_then(vec![newer()]);
    f.open("series", TITLE);
    let entered = f.account.library.entered();
    f.account.library.shut();
    let synced = f.on_a_thread(|door| {
        door.sync();
    });
    f.account.library.wait_entered(entered + 1);

    f.act(json!({ "type": "sign_out_stremio" }));
    f.account.library.open();
    synced.recv_timeout(REACHED).expect("the sync ends");

    assert_eq!(f.position(VIDEO), Some(300.0));
}

#[test]
fn signing_in_again_forgets_when_each_was_pulled() {
    let f = fixture();
    f.signed_in_then(Vec::new());
    f.open("series", TITLE);
    f.sync();
    f.act(json!({ "type": "sign_out_stremio" }));
    f.sign_in();
    f.later(MINUTE);
    let before = f.read_count();

    f.open("series", TITLE);
    f.sync();

    assert_eq!(f.read_count(), before + 1);
}

#[test]
fn coming_back_pulls_everything_at_most_once_a_minute() {
    let f = fixture();
    f.watched_here("series", TITLE, VIDEO);
    f.sign_in();
    f.account.inner.replace_library(vec![newer()]);
    let before = f.read_count();

    f.door.came_back();
    f.sync();
    assert_eq!(f.read_count(), before, "the sign-in's pull counts");

    f.later(MINUTE);
    f.door.came_back();
    assert!(f.sync());
    assert_eq!(f.position(VIDEO), Some(900.0));
    assert_eq!(f.reads(before), [None]);

    f.door.came_back();
    f.sync();
    f.later(MINUTE - 1);
    f.door.came_back();
    f.sync();
    assert_eq!(f.read_count(), before + 1);

    f.later(1);
    f.door.came_back();
    assert!(!f.sync(), "nothing moved, nothing published");
    assert_eq!(f.read_count(), before + 2);
}

#[test]
fn a_pull_while_a_resume_is_being_found_does_not_move_where_it_starts() {
    let f = fixture();
    f.watched_here("series", TITLE, VIDEO);
    f.signed_in_then(vec![newer()]);
    let asked = f.provider.gate.entered();
    f.provider.gate.shut();
    let resumed = f.on_a_thread(|door| {
        door.dispatch(action(json!({
            "type": "resume", "video": { "type": "series", "id": VIDEO }
        })))
        .expect("resuming");
    });
    f.provider.gate.wait_entered(asked + 1);

    f.open("series", TITLE);
    f.sync();
    assert_eq!(f.position(VIDEO), Some(900.0), "the pull landed first");
    f.provider.gate.open();
    resumed.recv_timeout(REACHED).expect("the Stream opens");

    assert_eq!(
        f.player.openings().pop(),
        Some((EPISODE.to_owned(), Some(300.0))),
        "what was pressed"
    );
}

// Started on another device (#554, ADR-0061 §4).

fn with(mut item: Value, fields: Value) -> Value {
    for (name, value) in fields.as_object().expect("fields") {
        item[name] = value.clone();
    }
    item
}

/// The cards of Continue watching, by Title and Video.
fn row(f: &Fixture) -> Vec<(String, String)> {
    let row = f.door.snapshot().continue_watching;
    row.iter()
        .map(|card| (card.title.id().to_owned(), card.video.id.clone()))
        .collect()
}

fn card(title: &str, video: &str) -> (String, String) {
    (title.to_owned(), video.to_owned())
}

#[test]
fn what_was_started_on_another_device_joins_continue_watching() {
    let f = fixture();
    f.account.inner.replace_library(vec![with(
        newer(),
        json!({ "poster": "https://p.example.org/a.jpg" }),
    )]);

    f.sign_in();

    assert_eq!(row(&f), [card(TITLE, VIDEO)]);
    let held = f.door.snapshot().continue_watching.remove(0);
    assert_eq!(held.position, Some(900.0));
    assert_eq!(held.duration, Some(2820.0));
    assert_eq!(held.title.name(), "A Title");
    assert_eq!(held.title.poster(), Some("https://p.example.org/a.jpg"));

    f.later(2 * MINUTE);
    f.door.came_back();
    assert!(!f.sync(), "taken once, nothing moves again");
}

#[test]
fn signing_in_and_out_tells_clients_to_read_the_library_again() {
    let f = fixture();
    let before = f.door.snapshot().library_revision;
    f.sign_in();
    let first = f.door.snapshot().library_revision;
    // Over a session still held, as when it has expired.
    f.sign_in();

    let second = f.door.snapshot().library_revision;
    assert!(before < first && first < second);
}

#[test]
fn it_joins_when_its_title_is_opened() {
    let f = fixture();
    f.signed_in_then(vec![newer()]);

    f.open("series", TITLE);
    assert!(f.sync());

    assert_eq!(row(&f), [card(TITLE, VIDEO)]);
}

#[test]
fn it_is_kept_under_the_id_the_host_links_it_to() {
    let f = fixture_with(vec![TitleLink::whole("series", TITLE, TmdbId(1396))]);
    f.account.inner.replace_library(vec![newer()]);

    f.sign_in();

    assert_eq!(row(&f), [card("tmdb:1396", "tmdb:1396:1:2")]);
}

#[test]
fn a_title_held_twice_is_one_card_at_the_newest_place() {
    let f = fixture_with(vec![TitleLink::whole("series", TITLE, TmdbId(1396))]);
    let later = item("tmdb:1396", "series", "tmdb:1396:1:3", 60_000);
    f.account.inner.replace_library(vec![
        newer(),
        with(later, json!({ "_mtime": "2020-01-02T00:00:00.000Z" })),
    ]);

    f.sign_in();

    assert_eq!(row(&f), [card("tmdb:1396", "tmdb:1396:1:3")]);
}

#[test]
fn only_what_stremio_has_in_its_own_row_is_taken() {
    let f = fixture();
    let film = |id: &str, offset: i64| item(id, "movie", id, offset);
    f.account.inner.replace_library(vec![
        with(film("tt0000001", 0), json!({})),
        with(film("tt0000002", 60_000), json!({ "removed": true })),
        with(film("tt0000003", 60_000), json!({ "type": "other" })),
        with(film("tt0000004", 60_000), json!({ "_mtime": "not a time" })),
        with(
            film("tt0000005", 60_000),
            json!({ "removed": true, "temp": true }),
        ),
    ]);

    f.sign_in();

    assert_eq!(row(&f), [card("tt0000005", "tt0000005")]);
}

#[test]
fn only_the_newest_hundred_are_taken() {
    let f = fixture();
    let films = (0..130).map(|n| {
        let id = format!("tt1{n:06}");
        let at = format!("2020-01-01T{:02}:{:02}:00.000Z", n / 60, n % 60);
        with(item(&id, "movie", &id, 60_000), json!({ "_mtime": at }))
    });
    f.account.inner.replace_library(films.collect());

    f.sign_in();

    let row = row(&f);
    assert_eq!(row.len(), 100);
    assert_eq!(row[0].0, "tt1000129");
    assert_eq!(row[99].0, "tt1000030");
}

#[test]
fn a_film_the_account_has_watched_through_stays_off_the_row() {
    let f = fixture();
    let mut film = item(FILM, "movie", FILM, 60_000);
    film["state"]["timesWatched"] = json!(1);
    f.account.inner.replace_library(vec![film]);

    f.sign_in();

    assert!(row(&f).is_empty());
    assert!(f.door.snapshot().watch_progress[0].watched);
}

#[test]
fn a_title_removed_from_the_row_here_is_not_brought_back() {
    let f = fixture();
    f.account.inner.replace_library(vec![newer()]);
    f.sign_in();
    f.act(json!({
        "type": "remove_from_continue_watching",
        "title": { "type": "series", "id": TITLE }
    }));
    // The account never hears of it.
    f.sync();
    f.account.inner.replace_library(vec![newer()]);

    f.later(2 * MINUTE);
    f.door.came_back();
    f.sync();

    assert!(row(&f).is_empty());
}

#[test]
fn a_video_that_began_playing_here_meanwhile_keeps_its_own_position() {
    let f = fixture();
    f.signed_in_then(vec![newer()]);
    f.play("series", TITLE, VIDEO);

    f.open("series", TITLE);
    f.sync();

    assert_ne!(f.position(VIDEO), Some(900.0));
}
