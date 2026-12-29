//! Addons per profile (#597, ADR-0063 §4): the first read, who may manage them,
//! and each profile's own permission to keep them in step. Every address here
//! is invented and carries `MARKER`.

use std::sync::{Arc, Mutex};

use host_core::{
    AccountProfile, AccountUser, Action, ActionError, Addon, CodeRead, CredentialKind, FetchError,
    FixtureClock, FixtureFetcher, FixturePlayer, FixtureProfile, FixtureProvider, FixtureStremio,
    Host, HostDoor, InMemoryAccountCopies, InMemorySecretStore, InMemoryStore, LibraryMeta,
    Manifest, ManifestUrl, Pin, ProfileAuthError, ProfileId, ProfileList, ProfileRecord,
    ProfileSession, Response, SecretStore, SignInCode, Store, StremioApi, SyncError, Synced,
    SyncedList, ACTION_VERSION,
};
use serde_json::{json, Value};

const MARKER: &str = "MARKER-ADDRESS";
const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const KID: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const GUEST: &str = "cccccccccccccccccccccccc";
const MAIN_KEY: &str = "SECRET-MAIN-KEY";

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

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
           "flags": {"official": false, "protected": false}})
}

fn entries(names: &[&str]) -> Vec<Value> {
    names.iter().map(|name| entry(name)).collect()
}

type Hook = Box<dyn FnMut() + Send>;

/// The account, with what a test can change about it.
struct Account {
    inner: Arc<FixtureStremio>,
    /// Every profile's Addon calls reach main's list.
    shared: Mutex<bool>,
    failing_addon_reads: Mutex<bool>,
    /// Run once, as the nth Addon list from now is read.
    hook: Mutex<Option<(usize, Hook)>>,
}

impl Account {
    fn key<'a>(&self, key: &'a str) -> &'a str {
        match *self.shared.lock().unwrap() {
            true => MAIN_KEY,
            false => key,
        }
    }

    fn on_read(&self, nth: usize, hook: impl FnMut() + Send + 'static) {
        *self.hook.lock().unwrap() = Some((nth, Box::new(hook)));
    }
}

impl StremioApi for Account {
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
        let answer = self.inner.addon_collection(self.key(key));
        let hook = {
            let mut held = self.hook.lock().unwrap();
            match held.as_mut() {
                Some((1, _)) => held.take().map(|(_, hook)| hook),
                Some((nth, _)) => {
                    *nth -= 1;
                    None
                }
                None => None,
            }
        };
        if let Some(mut hook) = hook {
            hook();
        }
        match *self.failing_addon_reads.lock().unwrap() {
            true => Err(SyncError::Unreachable {
                detail: "the fixture is down".to_owned(),
            }),
            false => answer,
        }
    }
    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.inner.set_addon_collection(self.key(key), entries)
    }
    fn profiles(&self, key: &str) -> Result<ProfileList, SyncError> {
        self.inner.profiles(key)
    }
    fn authenticate_profile(
        &self,
        main_key: &str,
        profile: ProfileId,
        pin: Option<&Pin>,
    ) -> Result<ProfileSession, ProfileAuthError> {
        self.inner.authenticate_profile(main_key, profile, pin)
    }
}

fn listed(raw: &str, can_manage_addons: bool) -> AccountProfile {
    AccountProfile {
        id: id(raw),
        name: format!("Invented {}", &raw[..1]),
        has_pin: false,
        can_manage_addons,
        main: raw == MAIN,
        picture: None,
    }
}

struct World {
    door: Arc<HostDoor>,
    store: Arc<InMemoryStore>,
    secrets: Arc<InMemorySecretStore>,
    copies: Arc<InMemoryAccountCopies>,
    account: Arc<Account>,
    stremio: Arc<FixtureStremio>,
    fetcher: Arc<FixtureFetcher>,
}

/// How the World starts: which profiles may not manage Addons, and what each
/// side holds.
#[derive(Default)]
struct Setup {
    read_only: Vec<&'static str>,
    main_here: Vec<&'static str>,
    main_there: Vec<&'static str>,
    kid_there: Vec<&'static str>,
    down: Vec<&'static str>,
}

impl World {
    /// A signed-in Host over an account with three profiles and no PIN, nobody
    /// chosen yet.
    fn new(setup: Setup) -> Self {
        let managing = |raw: &str| !setup.read_only.contains(&raw);
        let fixtures = [MAIN, KID, GUEST]
            .map(|raw| match managing(raw) {
                true => FixtureProfile::new(raw),
                false => FixtureProfile::new(raw).read_only(),
            })
            .to_vec();
        let stremio = Arc::new(
            FixtureStremio::new()
                .with_account("ada@example.org", "secret", MAIN_KEY)
                .with_profiles(fixtures)
                .holding_addons(entries(&setup.main_there)),
        );
        stremio.holding_addons_for(id(KID), entries(&setup.kid_there));
        let store = Arc::new(InMemoryStore::new());
        store
            .for_profile(&id(MAIN))
            .write_addons(&setup.main_here.iter().map(|n| addon(n)).collect::<Vec<_>>())
            .unwrap();
        let adopted = (!setup.main_here.is_empty()).then(|| id(MAIN));
        store
            .write_profiles(&ProfileRecord {
                addons_read: adopted.into_iter().collect(),
                account: Some(MAIN.to_owned()),
                owner_known: true,
                local_adopted: true,
                list: [MAIN, KID, GUEST]
                    .map(|raw| listed(raw, managing(raw)))
                    .to_vec(),
                open: Some(id(MAIN)),
                used_here: [id(MAIN)].into(),
                ..ProfileRecord::default()
            })
            .unwrap();
        let secrets = Arc::new(InMemorySecretStore::new());
        secrets
            .write(CredentialKind::StremioAuthKey, MAIN_KEY)
            .unwrap();
        Self::over(
            store,
            secrets,
            Arc::new(InMemoryAccountCopies::new()),
            stremio,
            &setup.down,
        )
    }

    fn over(
        store: Arc<InMemoryStore>,
        secrets: Arc<InMemorySecretStore>,
        copies: Arc<InMemoryAccountCopies>,
        stremio: Arc<FixtureStremio>,
        down: &[&str],
    ) -> Self {
        let mut fetcher = FixtureFetcher::new();
        for name in ["a", "b", "c", "d", "e", "x"] {
            fetcher = match down.contains(&name) {
                true => fetcher.failing(
                    &url(name),
                    FetchError::Unreachable {
                        detail: "down".to_owned(),
                    },
                ),
                false => fetcher.serving(&url(name), manifest(name).to_string()),
            };
        }
        let fetcher = Arc::new(fetcher.serving(&url("elsewhere"), manifest("x").to_string()));
        let account = Arc::new(Account {
            inner: stremio.clone(),
            shared: Mutex::default(),
            failing_addon_reads: Mutex::default(),
            hook: Mutex::default(),
        });
        let host = Host::new(
            store.clone() as Arc<dyn Store>,
            fetcher.clone(),
            secrets.clone(),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixtureClock::new()),
        )
        .expect("a Host starts")
        .with_stremio(account.clone())
        .with_account_copies(copies.clone());
        Self {
            door: Arc::new(HostDoor::new(host)),
            store,
            secrets,
            copies,
            account,
            stremio,
            fetcher,
        }
    }

    fn restarted(&self) -> Self {
        Self::over(
            self.store.clone(),
            self.secrets.clone(),
            self.copies.clone(),
            self.stremio.clone(),
            &[],
        )
    }

    fn dispatch(&self, body: Value) -> Result<Response, ActionError> {
        dispatch(&self.door, body)
    }

    fn sync(&self) {
        drain(&self.door);
    }

    fn take(&self, body: Value) -> Response {
        let response = self.dispatch(body).expect("taken");
        self.sync();
        response
    }

    fn choose(&self, profile: &str) {
        self.take(json!({ "type": "choose_profile", "profile": profile }));
    }

    fn add(&self, name: &str) {
        self.take(json!({ "type": "add_addon", "url": url(name) }));
    }

    fn remove(&self, name: &str) {
        self.take(json!({ "type": "remove_addon", "id": name }));
    }

    fn reorder(&self, name: &str, position: usize) {
        self.take(json!({ "type": "reorder_addon", "id": name, "position": position }));
    }

    fn enable(&self, name: &str, enabled: bool) {
        self.take(json!({ "type": "set_addon_enabled", "addon": name, "enabled": enabled }));
    }

    /// Turn the permission on, as the dialog of whoever is open does.
    fn turn_on(&self) -> Response {
        self.take(turn_on(self.door.snapshot().open_profile))
    }

    /// Turn the permission on for whoever is open, and join where asked.
    fn keep_in_step(&self) {
        self.turn_on();
        self.take(join(self.door.snapshot().open_profile));
        assert!(!self.door.snapshot().addon_sync.choice_owed);
    }

    fn here(&self) -> Vec<String> {
        let snapshot = self.door.snapshot();
        snapshot.addons.iter().map(|a| a.id.to_string()).collect()
    }

    fn kept(&self, profile: &str) -> Vec<String> {
        let store = self.store.for_profile(&id(profile));
        let addons = store.read_addons().unwrap();
        addons.iter().map(|a| a.id().to_string()).collect()
    }

    fn main_there(&self) -> Vec<String> {
        ids(&self.stremio.stored_addons())
    }

    fn kid_there(&self) -> Vec<String> {
        ids(&self.stremio.stored_addons_of(id(KID)))
    }

    fn permission(&self, profile: &str) -> bool {
        let store = self.store.for_profile(&id(profile));
        store.read_preferences().unwrap().addon_sync()
    }

    fn base(&self, profile: &str) -> Option<SyncedList> {
        let store = self.store.for_profile(&id(profile));
        store.read_synced_addons().unwrap()
    }

    fn marked(&self, profile: &str) -> bool {
        let record = self.store.read_profiles().unwrap();
        record.addons_read.contains(&id(profile))
    }

    fn count(&self, call: &str) -> usize {
        self.stremio.calls().iter().filter(|c| *c == call).count()
    }

    fn reads(&self) -> usize {
        self.count("addon_collection")
    }

    fn writes(&self) -> usize {
        self.count("set_addon_collection")
    }
}

fn ids(entries: &[Value]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| entry["manifest"]["id"].as_str().unwrap().to_owned())
        .collect()
}

fn drain(door: &HostDoor) {
    for _ in 0..50 {
        if door.sync().ran == 0 {
            return;
        }
    }
    panic!("the sync queue never empties");
}

fn dispatch(door: &HostDoor, body: Value) -> Result<Response, ActionError> {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    door.dispatch(Action::parse(&envelope).expect("an Action"))
}

fn choose_on(door: &HostDoor, profile: &str) {
    dispatch(
        door,
        json!({ "type": "choose_profile", "profile": profile }),
    )
    .expect("chosen");
}

fn turn_on(profile: Option<ProfileId>) -> Value {
    json!({ "type": "set_addon_sync", "enabled": true, "profile": profile })
}

fn join(profile: Option<ProfileId>) -> Value {
    json!({ "type": "choose_addon_sync", "choice": "join", "shown": [], "profile": profile })
}

fn code(refused: Result<Response, ActionError>) -> &'static str {
    refused.expect_err("refused").kind()
}

#[test]
fn a_first_use_takes_the_accounts_addons_writing_nothing() {
    let w = World::new(Setup {
        kid_there: vec!["a", "b"],
        ..Setup::default()
    });

    w.choose(KID);

    assert_eq!(w.here(), ["a", "b"]);
    assert_eq!(w.kept(KID), ["a", "b"]);
    assert!(w.marked(KID));
    assert!(!w.permission(KID), "no permission was given");
    assert!(!w.door.snapshot().addon_sync.on);
    assert_eq!(w.base(KID), None);
    assert_eq!(w.writes(), 0);
}

#[test]
fn the_accounts_addons_are_taken_once() {
    let w = World::new(Setup {
        kid_there: vec!["a", "b"],
        ..Setup::default()
    });
    w.choose(KID);
    w.remove("a");
    w.remove("b");
    let reads = w.reads();

    w.choose(MAIN);
    w.choose(KID);

    assert_eq!(w.here(), Vec::<String>::new(), "what was removed stays so");
    // Main's first use is one read; the KID's is not repeated.
    assert_eq!(w.reads(), reads + 1);
}

#[test]
fn an_addon_that_does_not_answer_is_taken_as_the_account_holds_it() {
    let w = World::new(Setup {
        kid_there: vec!["a", "b"],
        down: vec!["b"],
        ..Setup::default()
    });

    w.choose(KID);

    assert_eq!(w.here(), ["a", "b"]);
}

#[test]
fn a_failed_first_read_is_tried_at_the_next_opening() {
    let w = World::new(Setup {
        kid_there: vec!["a"],
        ..Setup::default()
    });
    *w.account.failing_addon_reads.lock().unwrap() = true;

    w.choose(KID);

    assert_eq!(w.here(), Vec::<String>::new());
    assert!(!w.marked(KID));
    assert_eq!(w.door.snapshot().addon_sync.failure, None, "nobody asked");

    *w.account.failing_addon_reads.lock().unwrap() = false;
    w.choose(MAIN);
    w.choose(KID);

    assert_eq!(w.here(), ["a"]);
    assert!(w.marked(KID));
}

#[test]
fn an_empty_answer_is_no_read() {
    let w = World::new(Setup::default());

    w.choose(KID);

    assert!(!w.marked(KID));
}

#[test]
fn addons_added_after_a_failed_read_stay_and_the_accounts_are_added() {
    let w = World::new(Setup {
        kid_there: vec!["a", "x"],
        ..Setup::default()
    });
    *w.account.failing_addon_reads.lock().unwrap() = true;
    w.choose(KID);
    w.take(json!({ "type": "add_addon", "url": url("elsewhere") }));
    w.enable("x", false);
    w.add("b");
    *w.account.failing_addon_reads.lock().unwrap() = false;

    w.choose(MAIN);
    w.choose(KID);

    assert_eq!(w.here(), ["x", "b", "a"]);
    assert!(!w.door.snapshot().addons[0].enabled);
    let stored = w.store.for_profile(&id(KID)).read_addons().unwrap();
    assert_eq!(stored[0].manifest_url().as_str(), url("elsewhere"));
    assert!(w.marked(KID));
    assert_eq!(w.writes(), 0);
}

#[test]
fn adopted_addons_are_marked_read_as_they_are_taken() {
    let w = upgraded(&["a"], false);
    *w.account.failing_addon_reads.lock().unwrap() = true;

    w.door.pull_remote();
    w.sync();
    assert!(w.marked(MAIN));
    w.remove("a");
    *w.account.failing_addon_reads.lock().unwrap() = false;
    w.door.pull_remote();
    w.sync();

    assert_eq!(w.kept(MAIN), Vec::<String>::new(), "removed on purpose");
}

#[test]
fn a_first_sign_in_marks_the_local_addons_it_adopts() {
    let w = World::new(Setup {
        main_there: vec!["b"],
        ..Setup::default()
    });
    let store = Arc::new(InMemoryStore::new().holding_addons(vec![addon("a")]));
    let fresh = World::over(
        store,
        Arc::new(InMemorySecretStore::new()),
        w.copies,
        w.stremio,
        &[],
    );

    fresh.take(json!({
        "type": "sign_in_stremio", "email": "ada@example.org", "password": "secret"
    }));

    assert!(fresh.marked(MAIN));
    assert_eq!(fresh.kept(MAIN), ["a"]);
}

#[test]
fn an_addon_added_while_the_first_read_runs_stays() {
    let w = World::new(Setup {
        kid_there: vec!["a", "x"],
        ..Setup::default()
    });
    let door = w.door.clone();
    w.account.on_read(1, move || {
        dispatch(&door, json!({ "type": "add_addon", "url": url("b") })).expect("added");
        dispatch(
            &door,
            json!({ "type": "add_addon", "url": url("elsewhere") }),
        )
        .expect("added");
        dispatch(
            &door,
            json!({ "type": "set_addon_enabled", "addon": "x", "enabled": false }),
        )
        .expect("disabled");
    });

    w.choose(KID);

    assert_eq!(w.here(), ["b", "x", "a"]);
    let x = &w.door.snapshot().addons[1];
    assert!(!x.enabled, "theirs is as they left it");
    let stored = w.store.for_profile(&id(KID)).read_addons().unwrap();
    assert_eq!(stored[1].manifest_url().as_str(), url("elsewhere"));
}

#[test]
fn a_first_read_across_a_switch_reaches_neither_profile() {
    let w = World::new(Setup {
        main_here: vec!["e"],
        kid_there: vec!["a"],
        ..Setup::default()
    });
    let door = w.door.clone();
    w.account.on_read(1, move || choose_on(&door, MAIN));

    w.choose(KID);

    assert_eq!(w.here(), ["e"]);
    assert_eq!(w.kept(KID), Vec::<String>::new());
    assert!(!w.marked(KID));
}

#[test]
fn a_profile_that_may_not_manage_addons_only_enables_and_disables() {
    let w = World::new(Setup {
        read_only: vec![KID],
        kid_there: vec!["a", "b"],
        ..Setup::default()
    });
    w.choose(KID);

    for refused in [
        json!({ "type": "add_addon", "url": url("c") }),
        json!({ "type": "remove_addon", "id": "a" }),
        json!({ "type": "reorder_addon", "id": "b", "position": 0 }),
        turn_on(Some(id(KID))),
    ] {
        assert_eq!(
            code(w.dispatch(refused.clone())),
            "addons_not_allowed",
            "{refused}"
        );
    }
    w.sync();
    assert_eq!(w.here(), ["a", "b"]);
    assert!(!w.fetcher.asked().contains(&url("c")), "nothing is fetched");

    w.enable("a", false);
    assert!(!w.door.snapshot().addons[0].enabled);
    w.enable("a", true);
    w.enable("b", false);
    assert!(!w.door.snapshot().addons[1].enabled);
    assert_eq!(w.writes(), 0);
    assert!(!w.permission(KID));
}

#[test]
fn a_profile_that_may_not_manage_addons_takes_the_list_at_each_opening() {
    let w = World::new(Setup {
        read_only: vec![KID],
        kid_there: vec!["a", "b"],
        ..Setup::default()
    });
    w.choose(KID);
    w.enable("b", false);
    w.stremio
        .holding_addons_for(id(KID), entries(&["c", "b", "d"]));

    w.choose(MAIN);
    w.choose(KID);

    assert_eq!(w.here(), ["c", "b", "d"]);
    assert!(!w.door.snapshot().addons[1].enabled, "disabled stays so");
    assert_eq!(w.writes(), 0);
}

#[test]
fn an_unreadable_list_takes_nothing_from_a_profile_that_may_not_manage() {
    let w = World::new(Setup {
        read_only: vec![KID],
        kid_there: vec!["a"],
        ..Setup::default()
    });
    w.choose(KID);
    w.stremio.holding_addons_for(id(KID), Vec::new());

    w.choose(MAIN);
    w.choose(KID);
    assert_eq!(w.here(), ["a"]);

    *w.account.failing_addon_reads.lock().unwrap() = true;
    w.choose(MAIN);
    w.choose(KID);
    assert_eq!(w.here(), ["a"]);
}

#[test]
fn the_main_profile_may_always_manage_its_addons() {
    let w = World::new(Setup {
        read_only: vec![MAIN],
        main_here: vec!["a"],
        ..Setup::default()
    });

    w.choose(MAIN);

    w.add("b");
    w.reorder("b", 0);
    w.remove("a");
    assert_eq!(w.here(), ["b"]);
    let profiles = w.door.snapshot().profiles;
    assert!(profiles[0].can_manage_addons, "and clients are told so");
}

#[test]
fn a_kept_list_that_says_no_of_main_does_not_lock_it() {
    let w = World::new(Setup {
        read_only: vec![MAIN],
        main_here: vec!["a"],
        ..Setup::default()
    });
    w.stremio.offline(true);

    w.choose(MAIN);
    w.add("b");

    assert_eq!(w.here(), ["a", "b"]);
}

#[test]
fn permission_and_base_are_each_profiles() {
    let w = World::new(Setup {
        main_here: vec!["a"],
        main_there: vec!["a"],
        kid_there: vec!["b"],
        ..Setup::default()
    });
    w.choose(MAIN);
    w.keep_in_step();
    let base = w.base(MAIN).expect("a base");

    w.choose(KID);
    assert!(!w.door.snapshot().addon_sync.on);
    w.add("c");
    assert_eq!(w.writes(), 0);
    assert_eq!(w.main_there(), ["a"]);
    assert_eq!(w.base(KID), None);

    w.choose(MAIN);
    let status = w.door.snapshot().addon_sync;
    assert!(status.on && !status.choice_owed);
    assert_eq!(w.base(MAIN), Some(base));
    assert_eq!(w.here(), ["a"]);
}

#[test]
fn a_choice_owed_and_notices_are_each_profiles() {
    let mut local = entry("e");
    local["transportUrl"] = json!("http://127.0.0.1:1/manifest.json");
    let w = World::new(Setup {
        main_here: vec!["a"],
        main_there: vec!["b"],
        kid_there: vec!["c"],
        ..Setup::default()
    });
    w.choose(KID);
    w.stremio
        .holding_addons_for(id(KID), vec![entry("c"), local]);
    w.keep_in_step();
    let notices = w.door.snapshot().addon_sync.notices;
    assert_eq!(notices.len(), 1);

    w.choose(MAIN);
    assert!(w.door.snapshot().addon_sync.notices.is_empty());
    w.turn_on();
    assert!(w.door.snapshot().addon_sync.choice_owed);

    // Told again before anything is asked of the account.
    choose_on(&w.door, KID);
    let status = w.door.snapshot().addon_sync;
    assert!(!status.choice_owed);
    assert_eq!(status.notices, notices);

    choose_on(&w.door, MAIN);
    assert!(w.door.snapshot().addon_sync.choice_owed);
}

/// Main kept in step, and a switch to the KID as main's list is read the `nth`
/// time.
fn switched_during_a_sync(nth: usize) {
    let w = World::new(Setup {
        main_here: vec!["a"],
        main_there: vec!["a"],
        kid_there: vec!["b"],
        ..Setup::default()
    });
    w.choose(KID);
    w.choose(MAIN);
    w.keep_in_step();
    let writes = w.writes();
    let door = w.door.clone();
    w.account.on_read(nth, move || choose_on(&door, KID));

    w.add("c");

    assert_eq!(w.door.snapshot().open_profile, Some(id(KID)));
    assert_eq!(w.here(), ["b"], "read {nth}");
    assert_eq!(w.kid_there(), ["b"], "read {nth}");
    assert_eq!(w.main_there(), ["a"], "read {nth}");
    assert_eq!(w.writes(), writes, "read {nth}");
    assert_eq!(w.base(KID), None, "read {nth}");
    let status = w.door.snapshot().addon_sync;
    assert!(!status.on && !status.choice_owed && status.failure.is_none());
}

#[test]
fn a_sync_running_across_a_switch_writes_for_neither() {
    // The merge's read, and the one just before the write.
    switched_during_a_sync(1);
    switched_during_a_sync(2);
}

#[test]
fn a_preview_read_across_a_switch_asks_nobody() {
    let w = World::new(Setup {
        main_here: vec!["a"],
        main_there: vec!["c"],
        kid_there: vec!["b"],
        ..Setup::default()
    });
    w.choose(KID);
    w.choose(MAIN);
    let door = w.door.clone();
    w.account.on_read(1, move || choose_on(&door, KID));

    let response = w.turn_on();

    assert!(response.addon_sync_preview().is_none());
    assert!(!w.door.snapshot().addon_sync.choice_owed);
    assert_eq!(w.here(), ["b"]);
    assert_eq!(w.writes(), 0);
}

/// Stremio's lists may be one and the same for every profile (unproven).
#[test]
fn profiles_sharing_one_list_do_not_duplicate_loop_or_undo_each_other() {
    let w = World::new(Setup {
        main_here: vec!["a", "b"],
        main_there: vec!["a", "b"],
        ..Setup::default()
    });
    *w.account.shared.lock().unwrap() = true;
    w.choose(MAIN);
    w.keep_in_step();
    w.choose(KID);
    w.keep_in_step();
    assert_eq!(w.here(), ["a", "b"]);
    let quiet = |w: &World, list: &[&str]| {
        let writes = w.writes();
        for _ in 0..3 {
            for profile in [MAIN, KID] {
                w.choose(profile);
                assert_eq!(w.here(), list, "{profile}");
                assert_eq!(w.main_there(), list);
            }
        }
        assert_eq!(w.writes(), writes, "taking turns writes nothing");
    };
    quiet(&w, &["a", "b"]);

    w.choose(MAIN);
    w.add("c");
    quiet(&w, &["a", "b", "c"]);

    w.choose(KID);
    w.remove("a");
    quiet(&w, &["b", "c"]);

    w.choose(MAIN);
    w.reorder("c", 0);
    quiet(&w, &["c", "b"]);

    w.choose(KID);
    w.reorder("b", 0);
    quiet(&w, &["b", "c"]);
}

/// A profile whose permission is off holds its own copy, which its owner's
/// later "join" may send back; nothing moves without it.
#[test]
fn a_shared_list_is_not_written_by_a_profile_without_permission() {
    let w = World::new(Setup {
        main_here: vec!["a", "b"],
        main_there: vec!["a", "b"],
        ..Setup::default()
    });
    *w.account.shared.lock().unwrap() = true;
    w.choose(KID);
    w.choose(MAIN);
    w.keep_in_step();
    w.remove("a");
    let writes = w.writes();

    w.choose(KID);
    w.choose(MAIN);

    assert_eq!(w.main_there(), ["b"]);
    assert_eq!(w.kept(KID), ["a", "b"]);
    assert_eq!(w.writes(), writes);
}

#[test]
fn each_profile_keeps_its_own_copy_of_the_account_before_writing() {
    let w = World::new(Setup {
        main_there: vec!["a"],
        kid_there: vec!["b"],
        ..Setup::default()
    });
    for profile in [MAIN, KID] {
        w.choose(profile);
        w.keep_in_step();
        w.add("c");
    }

    let copy = |profile: &str| {
        let copy = w.copies.kept(profile).expect("a copy");
        let copy: Value = serde_json::from_slice(&copy).unwrap();
        ids(copy["addons"].as_array().unwrap())
    };
    assert_eq!(copy(MAIN), ["a"]);
    assert_eq!(copy(KID), ["b"]);
}

#[test]
fn signing_out_takes_every_profiles_permission() {
    let w = World::new(Setup {
        main_there: vec!["a"],
        kid_there: vec!["b"],
        ..Setup::default()
    });
    for profile in [MAIN, KID] {
        w.choose(profile);
        w.keep_in_step();
    }

    w.take(json!({ "type": "sign_out_stremio" }));

    for profile in [MAIN, KID] {
        assert!(!w.permission(profile), "{profile}");
        assert_eq!(w.base(profile), None, "{profile}");
    }
}

/// The owner's install as an older Host left it: signed in, the data in the
/// local place, whose it is never asked.
fn upgraded(here: &[&str], keeping: bool) -> World {
    let w = World::new(Setup {
        main_there: vec!["b", "a"],
        ..Setup::default()
    });
    let store = Arc::new(InMemoryStore::new());
    store
        .write_addons(&here.iter().map(|n| addon(n)).collect::<Vec<_>>())
        .unwrap();
    let mut preferences = store.read_preferences().unwrap();
    preferences.set_addon_sync(keeping);
    store.write_preferences(&preferences).unwrap();
    if keeping {
        store
            .write_synced_addons(Some(&SyncedList {
                account: MAIN.to_owned(),
                list: here
                    .iter()
                    .map(|n| Synced {
                        id: addon(n).id().clone(),
                        url: addon(n).manifest_url().clone(),
                    })
                    .collect(),
            }))
            .unwrap();
    }
    World::over(store, w.secrets, w.copies, w.stremio, &[])
}

#[test]
fn the_upgraded_owners_addons_are_as_they_were() {
    let w = upgraded(&["b", "a"], true);

    assert!(w.door.pull_remote().is_some());
    w.sync();

    assert_eq!(w.here(), ["b", "a"]);
    assert!(w.permission(MAIN) && w.marked(MAIN));
    let status = w.door.snapshot().addon_sync;
    assert!(status.on && !status.choice_owed);
    assert_eq!(status.failure, None);
    assert_eq!(w.writes(), 0);
}

#[test]
fn an_upgraded_owner_with_no_addons_is_not_given_the_accounts() {
    let w = upgraded(&[], false);

    w.door.pull_remote();
    w.sync();
    let again = w.restarted();
    again.choose(MAIN);
    assert_eq!(again.door.snapshot().open_profile, Some(id(MAIN)));

    assert_eq!(again.kept(MAIN), Vec::<String>::new());
    assert_eq!(w.reads(), 0);
}

#[test]
fn a_profile_that_lost_the_right_is_never_written_for_though_kept_in_step() {
    let w = World::new(Setup {
        kid_there: vec!["a", "b"],
        ..Setup::default()
    });
    w.choose(KID);
    w.keep_in_step();
    let writes = w.writes();
    w.stremio.set_profiles(vec![
        FixtureProfile::new(MAIN),
        FixtureProfile::new(KID).read_only(),
        FixtureProfile::new(GUEST),
    ]);
    w.stremio.holding_addons_for(id(KID), entries(&["b", "c"]));

    w.choose(MAIN);
    w.choose(KID);

    assert_eq!(w.here(), ["b", "c"]);
    assert_eq!(w.writes(), writes);
    w.take(json!({ "type": "sync_addons" }));
    w.enable("c", false);
    assert_eq!(w.writes(), writes);
}

#[test]
fn a_sign_out_cut_short_still_takes_every_permission() {
    let w = World::new(Setup {
        kid_there: vec!["b"],
        ..Setup::default()
    });
    w.choose(KID);
    w.keep_in_step();
    let mut record = w.store.read_profiles().unwrap();
    record.signing_out = true;
    w.store.write_profiles(&record).unwrap();

    w.restarted();

    assert!(!w.permission(KID));
    assert_eq!(w.base(KID), None);
}

#[test]
fn nothing_told_before_a_sign_out_comes_back_with_the_account() {
    let w = World::new(Setup {
        main_here: vec!["a"],
        kid_there: vec!["c"],
        ..Setup::default()
    });
    w.choose(KID);
    w.take(json!({ "type": "remove_addon", "id": "c" }));
    w.add("a");
    w.turn_on();
    assert!(w.door.snapshot().addon_sync.choice_owed);
    // Main is who a password signs in: the KID's is what is set aside.
    w.choose(MAIN);
    w.take(json!({ "type": "sign_out_stremio" }));
    w.take(json!({
        "type": "sign_in_stremio", "email": "ada@example.org", "password": "secret"
    }));
    choose_on(&w.door, KID);

    let status = w.door.snapshot().addon_sync;
    assert!(!status.on && !status.choice_owed);
}

#[test]
fn a_right_lost_as_a_sync_runs_stops_its_write() {
    let w = World::new(Setup {
        kid_there: vec!["a"],
        ..Setup::default()
    });
    w.choose(KID);
    w.keep_in_step();
    let writes = w.writes();
    let (door, stremio) = (w.door.clone(), w.stremio.clone());
    // The read just before the write.
    w.account.on_read(2, move || {
        stremio.set_profiles(vec![
            FixtureProfile::new(MAIN),
            FixtureProfile::new(KID).read_only(),
            FixtureProfile::new(GUEST),
        ]);
        dispatch(&door, json!({ "type": "profiles_opened" })).expect("read again");
    });

    w.add("b");

    assert_eq!(w.writes(), writes);
    assert_eq!(w.kid_there(), ["a"]);
}

/// MAIN and KID each owe a choice, and MAIN's dialog is still on a screen as
/// the KID comes in front.
#[test]
fn a_choice_drawn_for_another_profile_is_refused() {
    let w = World::new(Setup {
        main_here: vec!["a"],
        main_there: vec!["c"],
        kid_there: vec!["d"],
        ..Setup::default()
    });
    w.choose(KID);
    w.add("b");
    w.turn_on();
    w.choose(MAIN);
    w.turn_on();
    w.choose(KID);
    let writes = w.writes();

    for stale in [
        join(Some(id(MAIN))),
        join(None),
        turn_on(Some(id(MAIN))),
        turn_on(None),
    ] {
        assert_eq!(
            code(w.dispatch(stale.clone())),
            "profile_changed",
            "{stale}"
        );
    }
    w.sync();

    assert_eq!(w.writes(), writes);
    assert_eq!(w.kid_there(), ["d"]);
    assert!(w.door.snapshot().addon_sync.choice_owed);
}

#[test]
fn a_profile_that_may_not_manage_addons_loses_none_of_the_data_it_holds() {
    let w = World::new(Setup {
        read_only: vec![KID],
        kid_there: vec!["a", "b"],
        ..Setup::default()
    });
    w.store
        .for_profile(&id(KID))
        .write_addons(&[addon("x"), addon("a")])
        .unwrap();

    w.choose(KID);

    let enabled = |w: &World| -> Vec<(String, bool)> {
        let addons = w.door.snapshot().addons;
        addons
            .iter()
            .map(|a| (a.id.to_string(), a.enabled))
            .collect()
    };
    let all = [("x", false), ("a", true), ("b", true)].map(|(n, on)| (n.to_owned(), on));
    assert_eq!(enabled(&w), all, "disabled, never erased");

    // And the openings after keep it, while what the account drops goes.
    w.enable("x", true);
    w.stremio.holding_addons_for(id(KID), entries(&["b"]));
    w.choose(MAIN);
    w.choose(KID);

    assert_eq!(w.here(), ["x", "b"]);
    assert_eq!(w.writes(), 0);
}

#[test]
fn an_upgrade_does_not_mark_a_profile_that_may_not_manage_addons() {
    let w = World::new(Setup {
        read_only: vec![KID],
        kid_there: vec!["a"],
        ..Setup::default()
    });
    let store = Arc::new(InMemoryStore::new());
    let secrets = Arc::new(InMemorySecretStore::new());
    let session = w
        .stremio
        .authenticate_profile(MAIN_KEY, id(KID), None)
        .expect("the KID's key");
    secrets
        .write(CredentialKind::StremioAuthKey, &session.auth_key)
        .unwrap();
    let upgraded = World::over(store, secrets, w.copies, w.stremio, &[]);

    upgraded.door.pull_remote();
    upgraded.sync();

    assert_eq!(upgraded.door.snapshot().open_profile, Some(id(KID)));
    assert!(!upgraded.marked(KID));
}

#[test]
fn an_address_that_differs_is_asked_about() {
    let mut elsewhere = entry("x");
    elsewhere["transportUrl"] = json!(url("elsewhere"));
    let w = World::new(Setup {
        main_here: vec!["x"],
        ..Setup::default()
    });
    w.stremio.replace_addons(vec![elsewhere]);
    w.choose(MAIN);

    w.turn_on();

    assert!(w.door.snapshot().addon_sync.choice_owed);
    let stored = w.store.for_profile(&id(MAIN)).read_addons().unwrap();
    assert_eq!(stored[0].manifest_url().as_str(), url("x"));
}

#[test]
fn what_only_this_host_holds_is_asked_about_though_nothing_would_be_sent() {
    let w = World::new(Setup {
        main_here: vec!["a", "b"],
        main_there: vec!["a"],
        ..Setup::default()
    });
    w.stremio.read_only();
    w.choose(MAIN);

    w.turn_on();

    assert!(w.door.snapshot().addon_sync.choice_owed);
}

#[test]
fn a_manifest_of_another_addon_is_not_taken_for_the_entrys() {
    let mut moved = entry("a");
    moved["transportUrl"] = json!(url("elsewhere"));
    let w = World::new(Setup::default());
    w.stremio.holding_addons_for(id(KID), vec![moved]);

    w.choose(KID);

    assert_eq!(w.here(), ["a"]);
}

#[test]
fn an_account_list_that_moves_before_the_write_is_merged_again() {
    let w = World::new(Setup {
        main_there: vec!["a"],
        ..Setup::default()
    });
    w.choose(MAIN);
    w.keep_in_step();
    let stremio = w.stremio.clone();
    w.account.on_read(1, move || {
        stremio.replace_addons(entries(&["a", "d"]));
    });

    w.add("b");

    let mut there = w.main_there();
    there.sort();
    assert_eq!(there, ["a", "b", "d"]);
}

#[test]
fn a_right_lost_mid_sync_leaves_nothing_running() {
    let w = World::new(Setup {
        kid_there: vec!["a"],
        ..Setup::default()
    });
    w.choose(KID);
    w.keep_in_step();
    let (door, stremio) = (w.door.clone(), w.stremio.clone());
    w.account.on_read(2, move || {
        stremio.set_profiles(vec![
            FixtureProfile::new(MAIN),
            FixtureProfile::new(KID).read_only(),
            FixtureProfile::new(GUEST),
        ]);
        dispatch(&door, json!({ "type": "profiles_opened" })).expect("read again");
    });

    w.add("b");

    assert!(!w.door.snapshot().addon_sync.running);
}
