//! Keeping the Addons in step with the account (#550, ADR-0060), through the
//! door: an Action in, Snapshots and the account's list out. Every address here
//! is invented and carries `MARKER`.

use std::sync::{Arc, Mutex};

use host_core::{
    AccountUser, Action, ActionError, Addon, AddonSyncSnapshot, CodeRead, FetchError, Fetcher,
    FixtureClock, FixtureFetcher, FixturePlayer, FixtureProvider, FixtureStremio, Host, HostDoor,
    InMemoryAccountCopies, InMemorySecretStore, InMemoryStore, LibraryMeta, Manifest, ManifestUrl,
    NoticeReason, Response, SignInCode, Store, StremioApi, SyncError, ACTION_VERSION,
};
use serde_json::{json, Value};

const MARKER: &str = "MARKER-ADDRESS";

fn url(name: &str) -> String {
    format!("https://{MARKER}.example.org/{name}/manifest.json")
}

fn manifest(name: &str) -> Value {
    json!({"id": name, "name": name.to_uppercase(), "version": "1.0.0",
           "resources": ["stream"], "types": ["movie"], "catalogs": []})
}

fn addon(name: &str) -> Addon {
    Addon::new(
        ManifestUrl::parse(&url(name)).expect("a manifest URL"),
        Manifest::parse(&manifest(name).to_string()).expect("a manifest"),
    )
}

fn entry(name: &str) -> Value {
    json!({"manifest": manifest(name), "transportUrl": url(name), "transportName": "",
           "flags": {"official": false, "protected": false}, "unread": name})
}

fn entries(names: &[&str]) -> Vec<Value> {
    names.iter().map(|name| entry(name)).collect()
}

/// Counts what is fetched, over the fixtures.
struct Counting {
    inner: FixtureFetcher,
    asked: Mutex<Vec<String>>,
    down: Mutex<Vec<String>>,
}

impl Counting {
    fn new() -> Self {
        let mut inner = FixtureFetcher::new();
        for name in ["a", "b", "c", "d", "e", "z"] {
            inner = inner.serving(&url(name), manifest(name).to_string());
        }
        Self {
            inner,
            asked: Mutex::default(),
            down: Mutex::default(),
        }
    }

    fn take_down(&self, name: &str) {
        self.down.lock().unwrap().push(url(name));
    }

    fn asked_for(&self, name: &str) -> usize {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|asked| **asked == url(name)).count()
    }
}

impl Fetcher for Counting {
    fn fetch_with_headers(&self, at: &str, headers: &[(&str, &str)]) -> Result<String, FetchError> {
        self.asked.lock().unwrap().push(at.to_owned());
        if self.down.lock().unwrap().iter().any(|down| down == at) {
            return Err(FetchError::Unreachable {
                detail: format!("{at} did not answer"),
            });
        }
        self.inner.fetch_with_headers(at, headers)
    }
}

type Hook = Box<dyn FnMut(usize) + Send>;

/// The account, with something to run as its list is read: the Host's lock is
/// free then.
struct Hooked {
    inner: Arc<FixtureStremio>,
    reads: Mutex<usize>,
    on_read: Mutex<Option<Hook>>,
}

impl StremioApi for Hooked {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.inner.login(email, password)
    }
    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        self.inner.library(key, ids)
    }
    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.inner.library_meta(key)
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
    fn user(&self, key: &str) -> Result<AccountUser, SyncError> {
        self.inner.user(key)
    }
    fn addon_collection(&self, key: &str) -> Result<Vec<Value>, SyncError> {
        let answer = self.inner.addon_collection(key);
        let nth = {
            let mut reads = self.reads.lock().unwrap();
            *reads += 1;
            *reads
        };
        let hook = self.on_read.lock().unwrap().take();
        if let Some(mut hook) = hook {
            hook(nth);
            let mut held = self.on_read.lock().unwrap();
            held.get_or_insert(hook);
        }
        answer
    }
    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.inner.set_addon_collection(key, entries)
    }
    fn profiles(&self, key: &str) -> Result<host_core::ProfileList, SyncError> {
        self.inner.profiles(key)
    }
}

struct Fixture {
    door: Arc<HostDoor>,
    store: Arc<InMemoryStore>,
    secrets: Arc<InMemorySecretStore>,
    copies: Arc<InMemoryAccountCopies>,
    fetcher: Arc<Counting>,
    clock: Arc<FixtureClock>,
    account: Arc<FixtureStremio>,
    hooked: Arc<Hooked>,
}

impl Fixture {
    /// A signed-in Host holding `here`, over an account holding `there`.
    fn new(here: &[&str], there: &[&str]) -> Self {
        let account = Arc::new(
            FixtureStremio::new()
                .with_account("me@example.org", "hunter2", "SECRET-AUTH-KEY")
                .holding_addons(entries(there)),
        );
        let store = Arc::new(
            InMemoryStore::new().holding_addons(here.iter().map(|name| addon(name)).collect()),
        );
        let fixture = Self::over(
            store,
            Arc::new(InMemorySecretStore::new()),
            Arc::new(InMemoryAccountCopies::new()),
            account,
        );
        fixture.sign_in();
        fixture.sync();
        fixture
    }

    fn over(
        store: Arc<InMemoryStore>,
        secrets: Arc<InMemorySecretStore>,
        copies: Arc<InMemoryAccountCopies>,
        account: Arc<FixtureStremio>,
    ) -> Self {
        let fetcher = Arc::new(Counting::new());
        let clock = Arc::new(FixtureClock::new());
        let hooked = Arc::new(Hooked {
            inner: account.clone(),
            reads: Mutex::default(),
            on_read: Mutex::default(),
        });
        let host = Host::new(
            store.clone() as Arc<dyn Store>,
            fetcher.clone(),
            secrets.clone(),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            clock.clone(),
        )
        .expect("a Host starts")
        .with_stremio(hooked.clone())
        .with_account_copies(copies.clone());
        Self {
            door: Arc::new(HostDoor::new(host)),
            store,
            secrets,
            copies,
            fetcher,
            clock,
            account,
            hooked,
        }
    }

    fn restarted(&self) -> Self {
        Self::over(
            self.store.clone(),
            self.secrets.clone(),
            self.copies.clone(),
            self.account.clone(),
        )
    }

    fn dispatch(&self, body: Value) -> Result<Response, ActionError> {
        dispatch(&self.door, body)
    }

    fn sign_in(&self) {
        self.dispatch(json!({
            "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2"
        }))
        .expect("a sign-in");
    }

    fn turn_on(&self) -> Response {
        self.dispatch(json!({ "type": "set_addon_sync", "enabled": true }))
            .expect("turned on")
    }

    /// Turn it on and run what that leaves waiting.
    fn start(&self) -> Response {
        let response = self.turn_on();
        self.sync();
        response
    }

    fn choose(&self, choice: &str, shown: &[&str]) {
        self.dispatch(json!({ "type": "choose_addon_sync", "choice": choice, "shown": shown }))
            .expect("a choice");
        self.sync();
    }

    fn sync_now(&self) {
        self.dispatch(json!({ "type": "sync_addons" }))
            .expect("asked");
        self.sync();
    }

    fn sync(&self) {
        for _ in 0..50 {
            if self.door.sync().ran == 0 {
                return;
            }
        }
        panic!("the sync queue never empties");
    }

    fn status(&self) -> AddonSyncSnapshot {
        self.door.snapshot().addon_sync
    }

    fn here(&self) -> Vec<String> {
        let snapshot = self.door.snapshot();
        snapshot.addons.iter().map(|a| a.id.to_string()).collect()
    }

    fn there(&self) -> Vec<String> {
        self.account
            .stored_addons()
            .iter()
            .map(|entry| entry["manifest"]["id"].as_str().unwrap().to_owned())
            .collect()
    }

    fn writes(&self) -> usize {
        self.count("set_addon_collection")
    }

    fn count(&self, call: &str) -> usize {
        self.account.calls().iter().filter(|c| *c == call).count()
    }

    fn on_read(&self, hook: impl FnMut(usize) + Send + 'static) {
        *self.hooked.reads.lock().unwrap() = 0;
        *self.hooked.on_read.lock().unwrap() = Some(Box::new(hook));
    }

    fn add(&self, name: &str) {
        self.dispatch(json!({ "type": "add_addon", "url": url(name) }))
            .expect("added");
        self.sync();
    }

    fn remove(&self, name: &str) {
        self.dispatch(json!({ "type": "remove_addon", "id": name }))
            .expect("removed");
        self.sync();
    }

    fn reorder(&self, name: &str, position: usize) {
        self.dispatch(json!({ "type": "reorder_addon", "id": name, "position": position }))
            .expect("moved");
        self.sync();
    }

    /// On, and with the first sync done.
    fn in_step(names: &[&str]) -> Self {
        let f = Self::new(names, names);
        f.start();
        f.choose("join", &[]);
        assert!(!f.status().choice_owed);
        assert!(f.status().last_synced.is_some());
        f
    }
}

fn dispatch(door: &HostDoor, body: Value) -> Result<Response, ActionError> {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    door.dispatch(Action::parse(&envelope).expect("an Action"))
}

fn names(list: &[host_core::Named]) -> Vec<String> {
    list.iter().map(|named| named.id.to_string()).collect()
}

#[test]
fn off_makes_no_call_about_addons() {
    let f = Fixture::new(&["a", "b"], &["c"]);
    f.add("d");
    f.reorder("d", 0);
    f.remove("a");
    f.dispatch(json!({ "type": "addons_opened" })).unwrap();
    f.sync_now();
    f.choose("join", &[]);
    f.door.pull_remote();

    assert!(!f.status().on, "off for whoever is signed in already");
    assert_eq!(f.count("user"), 1, "only the sign-in's own");
    for call in ["addon_collection", "set_addon_collection"] {
        assert_eq!(f.count(call), 0, "{call}");
    }
}

#[test]
fn turning_it_on_needs_an_account() {
    let f = Fixture::new(&[], &["a"]);
    f.dispatch(json!({ "type": "sign_out_stremio" })).unwrap();

    let refused = f.dispatch(json!({ "type": "set_addon_sync", "enabled": true }));

    assert!(matches!(refused, Err(ActionError::Sync { .. })));
    assert!(!f.status().on);
}

#[test]
fn a_host_with_none_takes_the_accounts() {
    let f = Fixture::new(&[], &["a", "b"]);

    let response = f.start();

    assert!(response.addon_sync_preview().is_none(), "nothing to ask");
    assert_eq!(f.here(), ["a", "b"]);
    assert_eq!(f.writes(), 0);
    let status = f.status();
    assert!(status.on && !status.choice_owed && !status.running);
    assert_eq!(status.failure, None);
    assert!(status.last_synced.is_some());
}

#[test]
fn both_sides_holding_answers_a_preview_and_moves_nothing_before_the_choice() {
    let f = Fixture::new(&["a", "b"], &["b", "c"]);

    let response = f.start();

    let preview = response.addon_sync_preview().expect("a preview");
    assert_eq!(names(&preview.coming_in), ["c"]);
    assert_eq!(names(&preview.going_out), ["a"]);
    assert_eq!(names(&preview.only_here), ["a"]);
    f.sync_now();
    f.add("d");
    f.dispatch(json!({ "type": "addons_opened" })).unwrap();
    f.door.pull_remote();
    assert!(f.status().choice_owed && !f.status().running);
    assert_eq!(f.writes(), 0);
    assert_eq!(f.here(), ["a", "b", "d"]);
    assert_eq!(f.store.read_synced_addons(), Ok(None));
}

#[test]
fn join_holds_what_either_side_did() {
    let f = Fixture::new(&["a", "b"], &["b", "c"]);
    f.start();

    f.choose("join", &["a"]);

    let mut here = f.here();
    let mut there = f.there();
    assert_eq!(here, there);
    here.sort();
    there.sort();
    assert_eq!(here, ["a", "b", "c"]);
    assert!(!f.status().choice_owed);
    let stored = f.account.stored_addons();
    let b = stored.iter().find(|e| e["manifest"]["id"] == "b").unwrap();
    assert_eq!(b["unread"], "b", "as it came");
}

#[test]
fn a_choice_that_could_not_be_carried_out_is_owed_again() {
    let f = Fixture::new(&["a"], &["c"]);
    f.start();
    f.account.refusing_addon_writes(true);

    f.choose("join", &[]);

    assert!(f.status().choice_owed && f.status().failure.is_some());
    assert_eq!(f.store.read_synced_addons(), Ok(None));
    f.account.refusing_addon_writes(false);
    f.choose("join", &[]);
    assert!(!f.status().choice_owed);
    assert_eq!(f.there().len(), 2);
    assert_eq!(f.here().len(), 2);
}

#[test]
fn a_choice_outlives_an_addon_added_while_it_is_carried_out() {
    let f = Fixture::new(&["a"], &["c"]);
    f.start();
    let door = f.door.clone();
    f.on_read(move |nth| {
        if nth == 1 {
            dispatch(&door, json!({ "type": "add_addon", "url": url("d") })).expect("added");
        }
    });

    f.choose("join", &["a"]);

    assert!(!f.status().choice_owed && !f.status().running);
    let mut here = f.here();
    assert_eq!(f.there(), here);
    here.sort();
    assert_eq!(here, ["a", "c", "d"]);
}

#[test]
fn use_the_accounts_removes_what_was_shown() {
    let f = Fixture::new(&["a", "b"], &["b", "c"]);
    f.start();

    f.choose("use_account", &["a"]);

    assert_eq!(f.here(), ["b", "c"]);
    assert_eq!(f.there(), ["b", "c"]);
    assert_eq!(f.writes(), 0);
}

#[test]
fn use_the_accounts_asks_again_rather_than_remove_what_was_not_shown() {
    let f = Fixture::new(&["a"], &["c"]);
    f.start();
    f.add("d");

    f.choose("use_account", &["a"]);

    assert_eq!(f.here(), ["a", "d"]);
    assert!(f.status().choice_owed);
    let again = f.turn_on();
    let preview = again.addon_sync_preview().expect("asked again");
    assert_eq!(names(&preview.only_here), ["a", "d"]);
    f.choose("use_account", &["a", "d"]);
    assert_eq!(f.here(), ["c"]);
}

#[test]
fn what_is_done_here_reaches_the_account() {
    let f = Fixture::in_step(&["a", "b"]);

    f.add("c");
    assert_eq!(f.there(), ["a", "b", "c"]);
    f.reorder("c", 0);
    assert_eq!(f.there(), ["c", "a", "b"]);
    f.remove("a");
    assert_eq!(f.there(), ["c", "b"]);
}

#[test]
fn what_is_done_in_the_account_reaches_here() {
    let f = Fixture::in_step(&["a", "b"]);

    f.account.replace_addons(entries(&["a", "b", "c"]));
    f.sync_now();
    assert_eq!(f.here(), ["a", "b", "c"]);
    f.account.replace_addons(entries(&["c", "a", "b"]));
    f.sync_now();
    assert_eq!(f.here(), ["c", "a", "b"]);
    f.account.replace_addons(entries(&["c", "b"]));
    f.sync_now();
    assert_eq!(f.here(), ["c", "b"]);
    assert_eq!(f.writes(), 0);
}

#[test]
fn an_account_that_cannot_be_read_changes_nothing() {
    for break_it in [
        |account: &FixtureStremio| {
            account.failing_library();
        },
        |account: &FixtureStremio| {
            account.expiring_session();
        },
        |account: &FixtureStremio| {
            account.answering_no_addons();
        },
    ] {
        let f = Fixture::in_step(&["a", "b"]);
        let writes = f.writes();
        break_it(&f.account);

        f.sync_now();

        assert_eq!(f.here(), ["a", "b"]);
        assert_eq!(f.writes(), writes);
        assert!(f.status().failure.is_some());
    }
}

#[test]
fn a_write_that_fails_loses_nothing_and_the_next_sync_converges() {
    let f = Fixture::in_step(&["a", "b"]);
    f.account.refusing_addon_writes(true);
    f.account.replace_addons(entries(&["b", "c"]));
    f.add("d");

    assert!(f.status().failure.is_some());
    assert!(f.here().contains(&"c".to_owned()));
    assert!(!f.here().contains(&"a".to_owned()));
    assert_eq!(f.there(), ["b", "c"]);

    // The Host goes away before the account was told.
    let f = f.restarted();
    f.account.refusing_addon_writes(false);
    f.door.pull_remote();

    assert_eq!(f.there(), f.here());
    let mut here = f.here();
    here.sort();
    assert_eq!(here, ["b", "c", "d"]);
    assert_eq!(f.status().failure, None);
}

#[test]
fn what_the_account_takes_back_after_a_failed_write_is_taken_in() {
    let f = Fixture::in_step(&["a", "b"]);
    f.account.refusing_addon_writes(true);
    f.account.replace_addons(entries(&["b"]));
    f.add("d");
    assert_eq!(f.here(), ["b", "d"]);

    f.account.replace_addons(entries(&["a", "b"]));
    f.account.refusing_addon_writes(false);
    f.sync_now();

    assert!(f.there().contains(&"a".to_owned()), "not removed again");
    assert!(f.here().contains(&"a".to_owned()));
}

#[test]
fn a_list_that_moves_before_the_write_is_merged_again() {
    let f = Fixture::in_step(&["a"]);
    let account = f.account.clone();
    f.on_read(move |nth| {
        if nth == 1 {
            account.replace_addons(entries(&["a", "c"]));
        }
    });

    f.add("d");

    let mut there = f.there();
    there.sort();
    assert_eq!(there, ["a", "c", "d"]);
    assert_eq!(f.here(), f.there());
}

#[test]
fn a_list_that_never_stops_moving_is_given_up_on() {
    let f = Fixture::in_step(&["a"]);
    let writes = f.writes();
    let account = f.account.clone();
    let reads = Arc::new(Mutex::new(0));
    let seen = reads.clone();
    f.on_read(move |nth| {
        *seen.lock().unwrap() = nth;
        let mut list = entries(&["a"]);
        list[0]["moved"] = json!(nth);
        account.replace_addons(list);
    });

    f.add("d");

    assert_eq!(*reads.lock().unwrap(), 8, "one merge and three more");
    assert_eq!(f.writes(), writes);
    assert!(f.status().failure.is_some());
}

#[test]
fn an_addon_removed_while_the_network_is_asked_stays_removed() {
    let f = Fixture::in_step(&["a", "b"]);
    f.account.replace_addons(entries(&["a", "b", "c"]));
    let door = f.door.clone();
    f.on_read(move |nth| {
        if nth == 1 {
            dispatch(&door, json!({ "type": "remove_addon", "id": "a" })).expect("removed");
        }
    });

    f.sync_now();

    assert_eq!(f.here(), ["b", "c"]);
    assert_eq!(f.there(), ["b", "c"]);
}

#[test]
fn a_reorder_made_while_the_network_is_asked_is_not_written_over() {
    let f = Fixture::in_step(&["a", "b"]);
    f.account.replace_addons(entries(&["c", "a", "b"]));
    let door = f.door.clone();
    f.on_read(move |nth| {
        if nth == 1 {
            let moved = json!({ "type": "reorder_addon", "id": "b", "position": 0 });
            dispatch(&door, moved).expect("moved");
        }
    });

    f.sync_now();

    let here = f.here();
    let at = |id: &str| here.iter().position(|held| held == id).unwrap();
    assert!(at("b") < at("a"), "{here:?}");
    assert_eq!(f.there(), here);
}

#[test]
fn signing_out_while_a_sync_runs_drops_its_result() {
    let f = Fixture::in_step(&["a", "b"]);
    let writes = f.writes();
    f.account.replace_addons(entries(&["c"]));
    let door = f.door.clone();
    f.on_read(move |nth| {
        if nth == 1 {
            dispatch(&door, json!({ "type": "sign_out_stremio" })).expect("signed out");
        }
    });

    f.sync_now();

    assert_eq!(f.here(), ["a", "b"]);
    assert_eq!(f.writes(), writes);
    assert!(!f.status().on && !f.status().running);
    assert_eq!(f.store.read_synced_addons(), Ok(None));
    f.sign_in();
    f.sync();
    assert!(!f.status().on, "off for whoever signs in next");
}

#[test]
fn turning_it_off_forgets_the_last_sync() {
    let f = Fixture::in_step(&["a"]);

    f.dispatch(json!({ "type": "set_addon_sync", "enabled": false }))
        .unwrap();

    assert!(!f.status().on);
    assert_eq!(f.status().last_synced, None);
    assert_eq!(f.store.read_synced_addons(), Ok(None));
}

#[test]
fn another_account_starts_with_no_addons_and_sends_none() {
    let f = Fixture::in_step(&["a", "b"]);
    let writes = f.writes();
    f.account.as_user("user-2").replace_addons(entries(&["c"]));

    f.sign_in();
    f.sync();

    assert!(!f.status().on, "the permission was the other account's");
    // Nothing of the other account's, and this one's read once (#597).
    assert_eq!(f.here(), ["c"]);
    assert_eq!(f.there(), ["c"]);
    assert_eq!(f.writes(), writes);
}

#[test]
fn an_addon_that_cannot_be_fetched_stays_in_the_account_and_is_asked_once() {
    let f = Fixture::in_step(&["a"]);
    f.fetcher.take_down("z");
    f.account.replace_addons(entries(&["a", "z"]));

    f.sync_now();

    assert_eq!(f.fetcher.asked_for("z"), 1);
    assert_eq!(f.there(), ["a", "z"]);
    assert_eq!(f.here(), ["a"]);
    let notices = f.status().notices;
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].reason, NoticeReason::NotFetched);
    assert_eq!(notices[0].name, "Z");
    f.sync_now();
    assert_eq!(f.there(), ["a", "z"], "not read as removed here");
}

#[test]
fn an_addon_that_cannot_be_fetched_to_be_sent_holds_the_whole_write() {
    let f = Fixture::in_step(&["a"]);
    let writes = f.writes();
    let d = f.dispatch(json!({ "type": "add_addon", "url": url("d") }));
    d.unwrap();
    f.fetcher.take_down("d");

    f.sync();

    assert_eq!(f.writes(), writes);
    assert_eq!(f.there(), ["a"]);
    assert!(f.status().failure.is_some());
    assert_eq!(f.status().notices[0].reason, NoticeReason::NotFetched);
    assert_eq!(f.here(), ["a", "d"]);
}

#[test]
fn a_profile_that_may_not_change_addons_is_only_read() {
    let f = Fixture::new(&[], &["a"]);
    f.account.read_only();
    f.start();

    f.add("d");

    assert_eq!(f.writes(), 0);
    assert_eq!(f.here(), ["a", "d"]);
    assert_eq!(f.there(), ["a"]);
    assert_eq!(f.copies.kept("user-1"), None);
}

#[test]
fn a_protected_addon_removed_here_is_disabled_and_kept() {
    let f = Fixture::new(&[], &["a", "b"]);
    let mut list = entries(&["a", "b"]);
    list[0]["flags"]["protected"] = json!(true);
    f.account.replace_addons(list);
    f.start();

    f.remove("a");

    assert_eq!(f.there(), ["a", "b"]);
    let snapshot = f.door.snapshot();
    let a = snapshot
        .addons
        .iter()
        .find(|x| x.id.as_str() == "a")
        .unwrap();
    assert!(!a.enabled);
}

#[test]
fn an_emptied_list_is_never_written() {
    let f = Fixture::in_step(&["a"]);
    let writes = f.writes();

    f.remove("a");

    assert_eq!(f.writes(), writes);
    assert_eq!(f.there(), ["a"]);
    assert!(f.status().failure.is_some());
}

#[test]
fn the_accounts_list_is_kept_once_before_the_first_write() {
    let f = Fixture::in_step(&["a"]);
    assert_eq!(f.copies.kept("user-1"), None, "nothing written yet");

    f.add("b");
    let first = f.copies.kept("user-1").expect("a copy");
    f.add("c");

    assert_eq!(f.copies.kept("user-1"), Some(first.clone()));
    let kept: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(kept["addons"], json!(entries(&["a"])));
}

#[test]
fn a_copy_that_cannot_be_kept_stops_the_write() {
    let f = Fixture::in_step(&["a"]);
    let writes = f.writes();
    f.copies.failing();

    f.add("b");

    assert_eq!(f.writes(), writes);
    assert!(f.status().failure.is_some());
}

#[test]
fn an_import_forgets_the_list_and_keeps_the_permission() {
    let f = Fixture::in_step(&["a"]);
    let writes = f.writes();
    let exporter = Fixture::new(&["b"], &[]);
    let (file, _) = exporter.door.export_data(None).expect("a file");
    let written: Value = serde_json::from_slice(file.as_bytes()).unwrap();
    assert!(written["preferences"].get("addonSync").is_none());

    f.door
        .import_data(file.as_bytes(), |_| Ok(()))
        .expect("imported");
    f.sync();

    let status = f.status();
    assert!(status.on && status.choice_owed);
    assert_eq!(f.here(), ["b"]);
    assert_eq!(f.there(), ["a"]);
    assert_eq!(f.writes(), writes);
    assert_eq!(f.store.read_synced_addons(), Ok(None));
}

#[test]
fn a_restart_keeps_the_permission_and_the_last_sync() {
    let f = Fixture::in_step(&["a"]);
    f.account.replace_addons(entries(&["a", "c"]));

    let again = f.restarted();
    assert!(again.status().on);
    again.door.pull_remote();

    assert_eq!(again.here(), ["a", "c"]);
}

#[test]
fn a_restart_before_the_choice_owes_it_again() {
    let f = Fixture::new(&["a"], &["c"]);
    f.start();

    let again = f.restarted();
    again.door.pull_remote();

    assert!(again.status().choice_owed);
    assert_eq!(again.here(), ["a"]);
    assert_eq!(again.writes(), 0);
}

#[test]
fn opening_addons_pulls_at_most_once_a_minute() {
    let f = Fixture::in_step(&["a"]);
    let reads = f.count("addon_collection");
    let open = || {
        f.dispatch(json!({ "type": "addons_opened" })).unwrap();
        f.sync();
    };

    open();
    f.clock.tick(59_999);
    open();
    assert_eq!(f.count("addon_collection"), reads + 1);
    f.clock.tick(1);
    open();
    assert_eq!(f.count("addon_collection"), reads + 2);
}

#[test]
fn enabling_and_disabling_ask_for_nothing() {
    let f = Fixture::in_step(&["a"]);
    let calls = f.account.calls().len();

    f.dispatch(json!({ "type": "set_addon_enabled", "addon": "a", "enabled": false }))
        .unwrap();
    f.sync();

    assert_eq!(f.account.calls().len(), calls);
}

/// Every line logged, whole.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<String>>);

struct Fields<'a>(&'a mut String);

impl tracing::field::Visit for Fields<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write;
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
}

impl tracing::Subscriber for Lines {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        event.record(&mut Fields(&mut self.0.lock().unwrap()));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[test]
fn no_address_reaches_a_snapshot_an_answer_a_log_line_an_error_or_debug() {
    // Global, not scoped: a callsite another test's thread reached first would
    // stay switched off for a scoped one.
    let lines = Lines::default();
    tracing::subscriber::set_global_default(lines.clone()).expect("the only subscriber");
    let mut seen = String::new();
    let mut walk = |f: &Fixture, response: Option<Result<Response, ActionError>>| {
        let snapshot = f.door.snapshot();
        seen += &serde_json::to_string(&snapshot).unwrap();
        seen += &format!("{snapshot:?}");
        match response {
            Some(Ok(response)) => {
                seen += &serde_json::to_string(&response).unwrap();
                seen += &format!("{response:?}");
            }
            Some(Err(error)) => seen += &format!("{error} {error:?}"),
            None => {}
        }
    };

    let f = Fixture::new(&["a"], &["b", "z"]);
    f.fetcher.take_down("z");
    let response = f.dispatch(json!({ "type": "set_addon_sync", "enabled": true }));
    walk(&f, Some(response));
    f.choose("join", &[]);
    walk(&f, None);
    f.account.refusing_addon_writes(true);
    f.add("d");
    walk(&f, None);
    f.account.failing_library();
    f.sync_now();
    walk(&f, None);
    seen += &format!(
        "{:?} {:?}",
        f.store.read_synced_addons(),
        f.account.user("SECRET-AUTH-KEY")
    );

    assert!(!seen.contains(MARKER), "{seen}");
    let lines = lines.0.lock().unwrap();
    assert!(lines.contains("in step"), "{lines}");
    assert!(!lines.contains(MARKER), "{lines}");
}
