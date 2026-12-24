//! Saving a Title to the Library and removing it (#552, ADR-0061), driven the
//! way a client drives it. The account is `FixtureStremio`; nothing here reaches
//! a network.

use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use host_core::{
    Action, ActionError, CodeRead, FixtureClock, FixtureFetcher, FixturePlayer, FixtureProvider,
    FixtureStremio, Host, HostDoor, InMemorySecretStore, InMemoryStore, LibraryEntry, LibraryMeta,
    RemoteItem, Response, SecretBackend, SignInCode, Store, StremioApi, SyncError, TitleCard,
    TitleLink, TitleStub, TmdbId, VideoRef, WatchProgress, ACTION_VERSION,
};
use serde_json::{json, Value};

const KEY: &str = "AUTHKEY";
const NOW: i64 = 1_700_000_000_000;
const FILM: &str = "tt0133093";
const TMDB_FILM: &str = "tmdb:603";
const OLD: &str = "2020-01-01T00:00:00.000Z";
const LATER: &str = "2021-01-01T00:00:00.000Z";

/// What a test does while the Host is inside an account call.
type Hook = Box<dyn FnOnce() + Send>;

/// `FixtureStremio`, with a moment to act in the middle of a call: the hook runs
/// once, after the answer was taken and before the Host gets it.
struct Account {
    inner: FixtureStremio,
    on_library: Mutex<Option<Hook>>,
    on_meta: Mutex<Option<Hook>>,
}

fn run(hook: &Mutex<Option<Hook>>) {
    let taken = hook.lock().expect("not poisoned").take();
    if let Some(hook) = taken {
        hook();
    }
}

impl StremioApi for Account {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.inner.login(email, password)
    }
    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        let answer = self.inner.library(key, ids);
        run(&self.on_library);
        answer
    }
    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        let answer = self.inner.library_meta(key);
        run(&self.on_meta);
        answer
    }
    fn put_library(&self, key: &str, items: &[Value]) -> Result<(), SyncError> {
        self.inner.put_library(key, items)
    }
    fn create_code(&self) -> Result<SignInCode, SyncError> {
        self.inner.create_code()
    }
    fn read_code(&self, code: &str) -> Result<CodeRead, SyncError> {
        self.inner.read_code(code)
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

struct Fixture {
    door: Arc<HostDoor>,
    account: Arc<Account>,
    clock: Arc<FixtureClock>,
}

struct Setup {
    items: Vec<Value>,
    links: Vec<TitleLink>,
    watch: Vec<WatchProgress>,
    signed_in: bool,
}

fn setup(items: Vec<Value>) -> Setup {
    Setup {
        items,
        links: Vec::new(),
        watch: Vec::new(),
        signed_in: true,
    }
}

impl Setup {
    fn linked(mut self) -> Self {
        self.links = vec![TitleLink::whole(
            "movie",
            FILM,
            TmdbId::parse("603").unwrap(),
        )];
        self
    }

    fn watched(mut self, watch: WatchProgress) -> Self {
        self.watch.push(watch);
        self
    }

    fn signed_out(mut self) -> Self {
        self.signed_in = false;
        self
    }

    fn start(self) -> Fixture {
        let account = Arc::new(Account {
            inner: FixtureStremio::new()
                .with_account("me@example.org", "hunter2", KEY)
                .holding(self.items),
            on_library: Mutex::default(),
            on_meta: Mutex::default(),
        });
        let clock = Arc::new(FixtureClock::new().at(NOW));
        let host = Host::new(
            Arc::new(
                InMemoryStore::new()
                    .holding_title_links(self.links)
                    .holding_watch(self.watch),
            ) as Arc<dyn Store>,
            Arc::new(FixtureFetcher::new()),
            Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            clock.clone(),
        )
        .expect("a Host starts")
        .with_stremio(account.clone());
        let fixture = Fixture {
            door: Arc::new(HostDoor::new(host)),
            account,
            clock,
        };
        if self.signed_in {
            // The pull signing in queues is left waiting, so that a test decides
            // what reaches the account.
            fixture
                .dispatch(json!({
                    "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2"
                }))
                .expect("signing in");
        }
        fixture
    }
}

fn dispatch(door: &HostDoor, body: Value) -> Result<Response, ActionError> {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    door.dispatch(Action::parse(&envelope).unwrap_or_else(|error| panic!("{envelope}: {error}")))
}

fn save_body(id: &str) -> Value {
    json!({ "type": "save_to_library", "title": {
        "addon": null, "id": id, "type": "movie", "name": "A Film",
        "poster": "https://images.example.org/film.jpg"
    }})
}

fn remove_body(id: &str) -> Value {
    json!({ "type": "remove_from_library", "title": { "type": "movie", "id": id } })
}

impl Fixture {
    fn dispatch(&self, body: Value) -> Result<Response, ActionError> {
        dispatch(&self.door, body)
    }

    fn save(&self, id: &str) -> Result<Response, ActionError> {
        self.dispatch(save_body(id))
    }

    fn remove(&self, id: &str) -> Result<Response, ActionError> {
        self.dispatch(remove_body(id))
    }

    fn stored(&self, id: &str) -> Value {
        self.account
            .inner
            .stored()
            .into_iter()
            .find(|item| item["_id"] == id)
            .unwrap_or_else(|| panic!("no item {id}"))
    }

    fn puts(&self) -> usize {
        self.calls("put_library")
    }

    fn calls(&self, name: &str) -> usize {
        self.account
            .inner
            .calls()
            .iter()
            .filter(|call| *call == name)
            .count()
    }

    fn library(&self) -> Vec<LibraryEntry> {
        let response = self
            .dispatch(json!({ "type": "library" }))
            .expect("the Library");
        response.library().expect("a Library").entries.clone()
    }

    fn library_ids(&self) -> Vec<String> {
        self.library().into_iter().map(|entry| entry.id).collect()
    }

    fn position(&self, video: &str) -> Option<f64> {
        self.door
            .snapshot()
            .watch_progress
            .iter()
            .find(|entry| entry.video.id == video)
            .and_then(|entry| entry.position)
    }

    fn pull(&self) {
        self.door.pull_remote();
    }
}

fn item(id: &str, kind: &str, mtime: &str, removed: bool, offset_ms: i64) -> Value {
    json!({
        "_id": id, "name": "Held", "type": kind, "removed": removed, "temp": removed,
        "_mtime": mtime, "somethingNew": { "kept": true },
        "state": {
            "video_id": id, "timeOffset": offset_ms, "duration": 6_000_000,
            "watched": null, "timesWatched": 3, "unknownState": 7
        }
    })
}

fn watched_film(id: &str, position: Option<f64>, at: i64) -> WatchProgress {
    let stub = TitleStub::parse(&TitleCard {
        addon: None,
        id: id.to_owned(),
        r#type: "movie".to_owned(),
        name: "A Film".to_owned(),
        poster: None,
        background: None,
        logo: None,
    })
    .expect("a Title");
    let video = VideoRef::parse("movie", id).expect("a Video");
    let mut entry = WatchProgress::starting(video, stub, position, at);
    entry.duration = Some(6000.0);
    entry
}

fn millis(iso: &Value) -> i64 {
    RemoteItem::parse(json!({ "_id": "x", "_mtime": iso }))
        .unwrap()
        .mtime()
        .expect("a time")
}

#[test]
fn a_new_title_is_created_saved_under_the_imdb_id() {
    let f = setup(Vec::new()).start();

    let before = f.door.snapshot().library_revision;
    let response = f.save(FILM).expect("saved");

    assert!(response.answer.is_none());
    assert_eq!(
        response.snapshots.last().unwrap().library_revision,
        before + 1
    );
    let held = f.stored(FILM);
    assert_eq!(held["removed"], false);
    assert_eq!(held["temp"], false);
    assert_eq!(held["name"], "A Film");
    assert_eq!(held["type"], "movie");
    assert_eq!(held["poster"], "https://images.example.org/film.jpg");
    assert_eq!(millis(&held["_mtime"]), NOW);
    assert_eq!(millis(&held["_ctime"]), NOW);
    assert_eq!(millis(&held["state"]["lastWatched"]), NOW);
    assert_eq!(held["state"]["timeOffset"], 0);
    assert_eq!(held["state"]["watched"], Value::Null);
}

#[test]
fn a_new_item_carries_the_hosts_own_progress() {
    let f = setup(Vec::new())
        .watched(watched_film(FILM, Some(100.0), NOW - 1000))
        .start();

    f.save(FILM).expect("saved");

    let held = f.stored(FILM);
    assert_eq!(held["state"]["timeOffset"], 100_000);
    assert_eq!(held["state"]["video_id"], FILM);
    assert_eq!(held["removed"], false);
    assert_eq!(held["temp"], false);
}

#[test]
fn saving_a_removed_item_keeps_everything_but_the_two_flags_and_the_time() {
    let before = item(FILM, "movie", OLD, true, 5_000);
    let f = setup(vec![before.clone()]).start();

    f.save(FILM).expect("saved");

    let mut wanted = before;
    wanted["removed"] = json!(false);
    wanted["temp"] = json!(false);
    wanted["_mtime"] = f.stored(FILM)["_mtime"].clone();
    assert_eq!(f.stored(FILM), wanted);
    assert_eq!(millis(&wanted["_mtime"]), NOW);
}

#[test]
fn saving_what_is_saved_writes_nothing_and_succeeds() {
    let f = setup(vec![item(FILM, "movie", OLD, false, 0)]).start();
    f.save(FILM).expect("saved");
    assert_eq!(f.puts(), 0);
}

#[test]
fn a_title_held_by_its_tmdb_id_is_written_there_and_nothing_is_created() {
    let f = setup(vec![item(TMDB_FILM, "movie", OLD, true, 0)])
        .linked()
        .start();

    f.save(FILM).expect("saved");

    assert_eq!(f.account.inner.stored().len(), 1);
    assert_eq!(f.stored(TMDB_FILM)["removed"], false);
}

#[test]
fn saving_a_title_held_twice_writes_the_one_touched_last() {
    let f = setup(vec![
        item(FILM, "movie", OLD, true, 0),
        item(TMDB_FILM, "movie", LATER, true, 0),
    ])
    .linked()
    .start();

    f.save(FILM).expect("saved");

    assert_eq!(f.stored(TMDB_FILM)["removed"], false);
    assert_eq!(f.stored(FILM)["removed"], true);
}

#[test]
fn removing_takes_the_title_off_every_item_and_keeps_position_and_watched() {
    let f = setup(vec![
        item(FILM, "movie", OLD, false, 4_000),
        item(TMDB_FILM, "movie", LATER, false, 8_000),
    ])
    .linked()
    .start();

    let before = f.door.snapshot().library_revision;
    let response = f.remove(FILM).expect("removed");

    assert_eq!(
        response.snapshots.last().unwrap().library_revision,
        before + 1
    );
    for (id, offset) in [(FILM, 4_000), (TMDB_FILM, 8_000)] {
        let held = f.stored(id);
        assert_eq!(held["removed"], true);
        assert_eq!(held["temp"], false);
        assert_eq!(held["state"]["timeOffset"], offset);
        assert_eq!(held["state"]["timesWatched"], 3);
        assert_eq!(held["state"]["unknownState"], 7);
        assert_eq!(held["somethingNew"]["kept"], true);
    }
    // The one touched last still is.
    assert!(millis(&f.stored(TMDB_FILM)["_mtime"]) > millis(&f.stored(FILM)["_mtime"]));
}

#[test]
fn removing_what_is_not_held_or_already_removed_writes_nothing() {
    let f = setup(vec![item(TMDB_FILM, "movie", OLD, true, 0)])
        .linked()
        .start();

    f.remove(FILM).expect("already removed");
    f.remove("tt0000001").expect("not held");

    assert_eq!(f.puts(), 0);
}

#[test]
fn an_item_of_another_type_under_the_id_is_never_overwritten() {
    let series = item(FILM, "series", OLD, false, 0);
    let f = setup(vec![series.clone()]).start();

    let refused = f.save(FILM).expect_err("refused");

    assert_eq!(refused.kind(), "unsaveable_title");
    assert_eq!(f.puts(), 0);
    assert_eq!(f.stored(FILM), series);
    f.remove(FILM).expect("nothing of this Title is held");
    assert_eq!(f.puts(), 0);
}

#[test]
fn a_title_with_no_id_to_save_under_is_refused_in_words_of_its_own() {
    let f = setup(Vec::new()).start();

    let refused = f.save(TMDB_FILM).expect_err("no IMDb id, nothing held");

    assert_eq!(
        serde_json::to_value(&refused).unwrap(),
        json!({ "kind": "unsaveable_title", "title": { "type": "movie", "id": TMDB_FILM } })
    );
    assert_eq!(f.puts(), 0);
}

#[test]
fn an_addons_own_id_is_saved_under_that_id() {
    let f = setup(Vec::new()).start();
    f.save("local:abc").expect("saved");
    assert_eq!(f.stored("local:abc")["removed"], false);
}

#[test]
fn an_account_that_cannot_be_reached_or_refuses_the_session_fails_the_write() {
    let offline = setup(Vec::new()).start();
    offline.account.inner.failing_library();
    let expired = setup(Vec::new()).start();
    expired.account.inner.expiring_session();

    for (f, words) in [(offline, "reached"), (expired, "Session does not exist")] {
        let before = f.door.snapshot().library_revision;
        for refused in [f.save(FILM), f.remove(FILM)] {
            let refused = refused.expect_err("nothing is queued");
            assert_eq!(refused.kind(), "library");
            assert!(refused.to_string().contains(words), "{refused}");
        }
        assert_eq!(f.puts(), 0);
        assert_eq!(f.door.snapshot().library_revision, before);
    }
}

#[test]
fn without_an_account_there_is_nothing_to_write_to() {
    let f = setup(Vec::new()).signed_out().start();
    for refused in [f.save(FILM), f.remove(FILM)] {
        assert_eq!(refused.expect_err("no account").kind(), "sync_unavailable");
    }
    assert!(f.account.inner.calls().is_empty());
}

#[test]
fn a_host_built_without_stremio_says_so() {
    let host = Host::new(
        Arc::new(InMemoryStore::new()),
        Arc::new(FixtureFetcher::new()),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host starts");
    let refused = dispatch(&HostDoor::new(host), save_body(FILM)).expect_err("no Stremio");
    assert_eq!(refused.kind(), "sync_unavailable");
}

#[test]
fn signing_out_while_it_runs_drops_the_result() {
    let f = setup(Vec::new()).start();
    let door = f.door.clone();
    *f.account.on_library.lock().unwrap() = Some(Box::new(move || {
        // Reaching the Host here at all shows the change lock is free.
        dispatch(&door, json!({ "type": "sign_out_stremio" })).expect("signed out");
    }));

    let response = f.save(FILM).expect("dropped, not failed");

    assert!(response.snapshots.is_empty());
    assert_eq!(f.puts(), 0);
}

#[test]
fn the_library_read_right_after_has_the_change() {
    let f = setup(vec![item("tt0000001", "movie", OLD, false, 0)]).start();
    assert_eq!(f.library_ids(), ["tt0000001"]);

    f.save(FILM).expect("saved");
    assert_eq!(f.library_ids(), [FILM, "tt0000001"]);

    f.remove("tt0000001").expect("removed");
    assert_eq!(f.library_ids(), [FILM]);
}

#[test]
fn a_read_already_in_flight_does_not_put_the_old_list_back() {
    for warm in [false, true] {
        let f = setup(vec![item("tt0000001", "movie", OLD, false, 0)]).start();
        if warm {
            f.library();
            // Something moved, so the next read fetches a document.
            f.account.inner.replace_library(vec![
                item("tt0000001", "movie", LATER, false, 0),
                item("tt0000002", "movie", OLD, false, 0),
            ]);
        }
        let door = f.door.clone();
        *f.account.on_meta.lock().unwrap() = Some(Box::new(move || {
            dispatch(&door, save_body(FILM)).expect("saved meanwhile");
            dispatch(&door, remove_body("tt0000001")).expect("removed meanwhile");
        }));

        let answered = f.library_ids();

        assert!(answered.contains(&FILM.to_owned()), "{warm}: {answered:?}");
        assert!(!answered.contains(&"tt0000001".to_owned()), "{warm}");
        assert_eq!(f.library_ids(), answered, "{warm}");
    }
}

#[test]
fn a_push_of_progress_at_the_same_moment_loses_neither_write() {
    let mut finished = watched_film(FILM, Some(100.0), NOW - 1000);
    finished.duration = Some(6000.0);
    let f = setup(vec![item(FILM, "movie", OLD, true, 0)])
        .watched(finished)
        .start();
    f.clock.set(NOW + 10);
    f.dispatch(json!({ "type": "mark_watched", "title": { "type": "movie", "id": FILM } }))
        .expect("marked, a push owed");
    // The account does not yet hold it watched.
    f.account.inner.replace_library(vec![{
        let mut held = item(FILM, "movie", OLD, true, 0);
        held["state"]["timesWatched"] = json!(0);
        held
    }]);

    let (inside, entered) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    *f.account.on_library.lock().unwrap() = Some(Box::new(move || {
        inside.send(()).unwrap();
        released.recv().unwrap();
    }));
    let door = f.door.clone();
    let saving = thread::spawn(move || dispatch(&door, save_body(FILM)));
    entered.recv().unwrap();
    // The change lock is free while the account is asked.
    let _ = f.door.snapshot();
    let door = f.door.clone();
    let pushing = thread::spawn(move || door.sync());
    thread::sleep(Duration::from_millis(100));
    release.send(()).unwrap();
    saving.join().unwrap().expect("saved");
    pushing.join().unwrap();

    let held = f.stored(FILM);
    assert_eq!(held["removed"], false, "the push did not undo the save");
    assert_eq!(held["temp"], false);
    assert_eq!(
        held["state"]["timesWatched"], 1,
        "the save did not undo the push"
    );
}

#[test]
fn saving_does_not_let_an_older_account_position_win_over_a_newer_local_one() {
    for removing in [false, true] {
        // Watched here after the account's last write, and not yet pushed.
        let f = setup(vec![item(FILM, "movie", OLD, !removing, 4_000)])
            .watched(watched_film(FILM, Some(900.0), NOW - 1000))
            .start();

        if removing {
            f.remove(FILM).expect("removed");
        } else {
            f.save(FILM).expect("saved");
        }
        assert_eq!(f.stored(FILM)["state"]["timeOffset"], 900_000);
        f.pull();
        assert_eq!(f.position(FILM), Some(900.0), "{removing}");
    }
}

#[test]
fn saving_leaves_a_newer_account_position_and_the_pull_takes_it() {
    let f = setup(vec![item(FILM, "movie", LATER, true, 4_000)])
        .watched(watched_film(FILM, Some(900.0), 1_000))
        .start();

    f.save(FILM).expect("saved");

    assert_eq!(f.stored(FILM)["state"]["timeOffset"], 4_000);
    f.pull();
    assert_eq!(f.position(FILM), Some(4.0));
}

#[test]
fn a_row_of_the_library_says_the_other_ids_its_title_is_known_by() {
    let f = setup(vec![item(TMDB_FILM, "movie", OLD, false, 0)])
        .linked()
        .start();

    assert_eq!(f.library()[0].aliases, [FILM]);
}
