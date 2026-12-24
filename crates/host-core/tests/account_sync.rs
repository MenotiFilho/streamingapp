//! Account sync runs off the change lock (#455): the account can stall, and the
//! Host still answers, merges against what is live, and drops what belongs to
//! another account.
//!
//! The account is gated rather than slow, so "while a sync is in flight" is a
//! fact each test waits for. Every wait is bounded.

use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use host_core::{
    Action, CodeRead, FixtureClock, FixtureFetcher, FixturePlayer, FixtureProvider, FixtureStremio,
    Host, HostDoor, InMemorySecretStore, InMemoryStore, LibraryMeta, Observation, Playback,
    SecretBackend, SignInCode, Store, Stream, StremioApi, SyncError, ACTION_VERSION,
};
use serde_json::{json, Value};

const SERIES: &str = "https://series.example.org/manifest.json";
const SERIES_ID: &str = "org.example.series";
const EPISODE: &str = "https://stream.example.org/v/episode.mkv";
const TITLE: &str = "tt0903747";
const VIDEO: &str = "tt0903747:1:2";

/// 2020-01-01T00:00:00.000Z — the account's write time.
const REMOTE_AT: i64 = 1_577_836_800_000;
const REMOTE_ISO: &str = "2020-01-01T00:00:00.000Z";
const OLDER: i64 = REMOTE_AT - 1_000_000;

/// A failure guard, not an assertion about speed.
const REACHED: Duration = Duration::from_secs(5);

/// Where account calls of one kind park while the gate is shut.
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

    fn wait_entered(&self, count: usize) {
        let state = self.state.lock().unwrap();
        let (_state, waited) = self
            .cv
            .wait_timeout_while(state, REACHED, |state| state.1 < count)
            .unwrap();
        assert!(!waited.timed_out(), "the account was never asked");
    }
}

struct Account {
    inner: FixtureStremio,
    library: Gate,
    put: Gate,
}

impl StremioApi for Account {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.inner.login(email, password)
    }

    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        self.library.pass();
        self.inner.library(key, ids)
    }

    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.inner.library_meta(key)
    }

    fn put_library(&self, key: &str, items: &[Value]) -> Result<(), SyncError> {
        self.put.pass();
        self.inner.put_library(key, items)
    }

    fn create_code(&self) -> Result<SignInCode, SyncError> {
        unimplemented!("no test here signs in by code")
    }

    fn read_code(&self, _code: &str) -> Result<CodeRead, SyncError> {
        unimplemented!("no test here signs in by code")
    }

    fn user(&self, _: &str) -> Result<host_core::AccountUser, SyncError> {
        unimplemented!("not used here")
    }

    fn addon_collection(&self, key: &str) -> Result<Vec<Value>, SyncError> {
        self.inner.addon_collection(key)
    }

    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.inner.set_addon_collection(key, entries)
    }
}

struct Fixture {
    door: Arc<HostDoor>,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
    account: Arc<Account>,
}

fn action(body: Value) -> Action {
    Action::parse(&format!(
        r#"{{"version":{ACTION_VERSION},"action":{body}}}"#
    ))
    .expect("an Action")
}

fn fixture(items: Vec<Value>) -> Fixture {
    let player = Arc::new(FixturePlayer::new());
    let clock = Arc::new(FixtureClock::new().at(OLDER));
    let account = Arc::new(Account {
        inner: FixtureStremio::new()
            .with_account("me@example.org", "hunter2", "AUTHKEY")
            .holding(items),
        library: Gate::default(),
        put: Gate::default(),
    });
    let manifest = format!(
        r#"{{"id":"{SERIES_ID}","name":"Series","version":"1.0.0",
             "resources":["stream"],"types":["movie","series"],"catalogs":[]}}"#
    );
    let host = Host::new(
        Arc::new(InMemoryStore::new()) as Arc<dyn Store>,
        Arc::new(FixtureFetcher::new().serving(SERIES, manifest)),
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
        Arc::new(FixtureProvider::new().offering(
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
        )),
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
    }

    fn play(&self, video: &str) {
        self.act(json!({
            "type": "play_stream",
            "video": { "type": "series", "id": video },
            "addon": SERIES_ID,
            "title": { "addon": SERIES_ID, "id": TITLE, "type": "series",
                       "name": "A Series", "poster": null },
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

    fn pause(&self) {
        self.act(json!({ "type": "set_paused", "paused": true }));
    }

    fn position(&self, video: &str) -> Option<f64> {
        self.door
            .snapshot()
            .watch_progress
            .iter()
            .find(|entry| entry.video.id == video)
            .and_then(|entry| entry.position)
    }

    /// Run the call on its own thread and give it a bounded time to answer.
    fn answers<T: Send + 'static>(
        &self,
        what: &str,
        call: impl FnOnce(&HostDoor) -> T + Send + 'static,
    ) -> T {
        let door = self.door.clone();
        let (done, answered) = mpsc::channel();
        thread::spawn(move || {
            let _ = done.send(call(&door));
        });
        answered
            .recv_timeout(REACHED)
            .unwrap_or_else(|_| panic!("{what} waited for the account"))
    }
}

fn remote(video: &str, offset_ms: i64) -> Value {
    json!({
        "_id": TITLE, "name": "A Series", "type": "series",
        "removed": false, "temp": false, "_mtime": REMOTE_ISO,
        "state": { "video_id": video, "timeOffset": offset_ms, "duration": 2_820_000 }
    })
}

#[test]
fn a_blocked_account_does_not_hold_the_pause_the_sample_or_the_snapshot() {
    let f = fixture(Vec::new());
    f.sign_in();
    f.play(VIDEO);
    f.watching(400.0, OLDER + 10_000);
    f.account.library.shut();

    let response = f.answers("the pause", |door| {
        door.dispatch(action(json!({ "type": "set_paused", "paused": true })))
            .expect("pausing")
    });
    assert_eq!(response.snapshots.len(), 1);
    f.answers("a sample", |door| door.sample());
    f.answers("a snapshot", |door| door.snapshot());

    f.account.library.open();
}

/// Run the sync on its own thread, as the shell does.
fn syncing(f: &Fixture) -> thread::JoinHandle<()> {
    let door = f.door.clone();
    thread::spawn(move || while door.sync().ran > 0 {})
}

fn drain_sync(f: &Fixture) {
    while f.door.sync().ran > 0 {}
}

fn held_offset(f: &Fixture) -> Option<i64> {
    f.account
        .inner
        .stored()
        .first()
        .and_then(|item| item["state"]["timeOffset"].as_i64())
}

#[test]
fn signing_in_answers_before_the_library_and_publishes_it_when_it_lands() {
    let f = fixture(vec![remote(VIDEO, 900_000)]);
    f.play(VIDEO);
    f.watching(300.0, OLDER + 10);
    f.act(json!({ "type": "stop_playback" }));
    f.account.library.shut();

    f.answers("the sign-in", |door| {
        door.dispatch(action(json!({
            "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2"
        })))
        .expect("signing in")
    });
    assert_eq!(f.position(VIDEO), Some(300.0));

    f.account.library.open();
    let synced = f.door.sync();
    assert!(synced.snapshot.is_some(), "what came in is published");
    assert_eq!(f.position(VIDEO), Some(900.0));
}

#[test]
fn a_video_started_and_played_during_a_pull_is_kept() {
    pull_with_a_video_started_meanwhile(false);
}

#[test]
fn a_video_started_during_a_pull_and_stopped_again_is_kept() {
    pull_with_a_video_started_meanwhile(true);
}

fn pull_with_a_video_started_meanwhile(stopped: bool) {
    let f = fixture(vec![remote(VIDEO, 900_000)]);
    f.play("tt0903747:1:1");
    f.watching(100.0, OLDER + 10);
    f.act(json!({ "type": "stop_playback" }));
    f.sign_in();
    f.account.library.shut();
    // The pull alone: a push queued meanwhile is a sync of its own.
    let door = f.door.clone();
    let pull = thread::spawn(move || door.sync());
    f.account.library.wait_entered(1);

    // Another device's clock runs ahead: the account's write reads as newer
    // than anything played here.
    f.play(VIDEO);
    f.watching(400.0, OLDER + 20);
    if stopped {
        f.act(json!({ "type": "stop_playback" }));
    }
    f.account.library.open();
    pull.join().expect("the pull");

    assert_eq!(f.position(VIDEO), Some(400.0));
}

#[test]
fn a_pull_for_an_account_signed_out_of_meanwhile_is_dropped() {
    let f = fixture(vec![remote("tt0903747:1:3", 900_000)]);
    f.play(VIDEO);
    f.watching(300.0, OLDER + 10);
    f.act(json!({ "type": "stop_playback" }));
    f.sign_in();
    f.account.library.shut();
    let sync = syncing(&f);
    f.account.library.wait_entered(1);

    f.act(json!({ "type": "sign_out_stremio" }));
    f.account.library.open();
    sync.join().expect("the sync thread");

    assert_eq!(f.position("tt0903747:1:3"), None);
}

#[test]
fn a_push_for_an_account_left_meanwhile_writes_nothing() {
    let f = fixture(Vec::new());
    f.sign_in();
    drain_sync(&f);
    f.play(VIDEO);
    f.watching(300.0, OLDER + 10);
    f.account.library.shut();
    f.pause();
    let sync = syncing(&f);
    f.account.library.wait_entered(2);

    f.act(json!({ "type": "sign_out_stremio" }));
    f.sign_in();
    f.account.library.open();
    sync.join().expect("the sync thread");

    assert!(!f.account.inner.calls().contains(&"put_library".to_owned()));
}

#[test]
fn a_newer_push_arriving_while_one_runs_is_not_swallowed() {
    let f = fixture(Vec::new());
    f.sign_in();
    drain_sync(&f);
    f.play(VIDEO);
    f.watching(300.0, OLDER + 10);
    f.account.put.shut();
    f.pause();
    let sync = syncing(&f);
    f.account.put.wait_entered(1);

    f.watching(500.0, OLDER + 20);
    f.pause();
    f.account.put.open();
    sync.join().expect("the sync thread");
    drain_sync(&f);

    assert_eq!(held_offset(&f), Some(500_000));
}

#[test]
fn a_failed_sync_changes_nothing_and_the_next_one_runs() {
    let f = fixture(vec![remote(VIDEO, 900_000)]);
    f.play(VIDEO);
    f.watching(300.0, OLDER + 10);
    f.act(json!({ "type": "stop_playback" }));
    f.account.inner.failing_library();
    f.sign_in();

    let synced = f.door.sync();
    assert_eq!(synced.ran, 1);
    assert!(synced.snapshot.is_none());
    assert_eq!(f.position(VIDEO), Some(300.0));

    f.play(VIDEO);
    f.pause();
    assert_eq!(f.door.sync().ran, 1, "the queue goes on");
}

#[test]
fn leaving_finishes_the_push_a_stop_queued() {
    let f = fixture(Vec::new());
    f.sign_in();
    drain_sync(&f);
    f.play(VIDEO);
    f.watching(300.0, OLDER + 10);
    f.act(json!({ "type": "stop_playback" }));

    assert!(f.door.shutdown_within(REACHED));
    assert_eq!(held_offset(&f), Some(300_000));
}

#[test]
fn leaving_waits_only_so_long_for_the_account() {
    let f = fixture(Vec::new());
    f.sign_in();
    drain_sync(&f);
    f.play(VIDEO);
    f.watching(300.0, OLDER + 10);
    f.account.library.shut();

    let told = f.answers("leaving", |door| {
        door.shutdown_within(Duration::from_millis(50))
    });

    assert!(!told);
    f.account.library.open();
}
