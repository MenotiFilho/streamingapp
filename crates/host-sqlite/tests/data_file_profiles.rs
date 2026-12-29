//! The Data file with Account profiles (#599, ADR-0063 §5), over the real
//! store. Only the account and the secret store are fakes. Every name, key and
//! PIN is invented.

use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use host_core::{
    AccountProfile, AccountUser, Action, Addon, CodeRead, CredentialKind, DataFile, DataFileError,
    ExportReport, ExportSession, FixtureClock, FixtureFetcher, FixturePlayer, FixtureProfile,
    FixtureProvider, FixtureStremio, Host, HostDoor, ImportJournal, Imported,
    InMemoryAccountCopies, InMemorySecretStore, LanguageList, LibraryMeta, Manifest, ManifestUrl,
    Moment, Pin, Preferences, ProfileAuthError, ProfileId, ProfileList, ProfileRecord,
    ProfileSession, SecretBackend, SecretError, SecretStore, SignInCode, SinceBoot, Snapshot,
    Store, StremioApi, SyncError, TitleCard, TitleStub, VideoRef, WatchProgress, ACTION_VERSION,
};
use host_sqlite::SqliteStore;
use serde_json::{json, Value};

const M: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const A: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const B: &str = "cccccccccccccccccccccccc";
const O: &str = "dddddddddddddddddddddddd";
const P: &str = "eeeeeeeeeeeeeeeeeeeeeeee";
const M_KEY: &str = "fixture-m-key";
const M_NEW_KEY: &str = "fixture-m-key-newer";
const O_KEY: &str = "fixture-o-key";
const TMDB: &str = "fixture-tmdb";
const M_PIN: &str = "1111";
const A_PIN: &str = "2222";
const WRONG: &str = "9999";
const AT: i64 = 1_600_000_000_000;
const LOCAL: &str = "local";

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

fn action(body: Value) -> Action {
    Action::parse(&json!({ "version": ACTION_VERSION, "action": body }).to_string())
        .expect("an Action")
}

// --- The account ---

struct Accounts {
    m: FixtureStremio,
    o: FixtureStremio,
    offline: AtomicBool,
    /// Stremio answers, and its profile list cannot be read.
    unlisted: AtomicBool,
    /// Every PIN sent, with whose it was tried against.
    pins: Mutex<Vec<(ProfileId, String)>>,
    /// Done while the next PIN's answer is on its way.
    meanwhile: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// Done while the next profile list is on its way.
    during_list: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Accounts {
    fn new(m: Vec<FixtureProfile>) -> Self {
        Self {
            m: FixtureStremio::new()
                .with_account("ada@example.org", "secret", M_KEY)
                .with_profiles(m),
            o: FixtureStremio::new()
                .with_account("bob@example.org", "secret", O_KEY)
                .with_profiles(vec![FixtureProfile::new(O), FixtureProfile::new(P)]),
            offline: AtomicBool::new(false),
            unlisted: AtomicBool::new(false),
            pins: Mutex::default(),
            meanwhile: Mutex::default(),
            during_list: Mutex::default(),
        }
    }

    fn up(&self) -> Result<(), SyncError> {
        match self.offline.load(Ordering::SeqCst) {
            true => Err(SyncError::Unreachable {
                detail: "offline".to_owned(),
            }),
            false => Ok(()),
        }
    }

    fn of(&self, key: &str) -> Result<&FixtureStremio, SyncError> {
        self.up()?;
        Ok(if key == O_KEY { &self.o } else { &self.m })
    }

    fn pins(&self) -> Vec<(ProfileId, String)> {
        self.pins.lock().unwrap().clone()
    }
}

impl StremioApi for Accounts {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.up()?;
        match email.starts_with("bob") {
            true => self.o.login(email, password),
            false => self.m.login(email, password),
        }
    }
    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        self.of(key)?.library(key, ids)
    }
    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.of(key)?.library_meta(key)
    }
    fn put_library(&self, key: &str, items: &[Value]) -> Result<(), SyncError> {
        self.of(key)?.put_library(key, items)
    }
    fn create_code(&self) -> Result<SignInCode, SyncError> {
        self.m.create_code()
    }
    fn read_code(&self, code: &str) -> Result<CodeRead, SyncError> {
        self.m.read_code(code)
    }
    fn user(&self, key: &str) -> Result<AccountUser, SyncError> {
        // A newer sign-in of main's: the same person.
        let key = if key == M_NEW_KEY { M_KEY } else { key };
        self.of(key)?.user(key)
    }
    fn addon_collection(&self, key: &str) -> Result<Vec<Value>, SyncError> {
        self.of(key)?.addon_collection(key)
    }
    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.of(key)?.set_addon_collection(key, entries)
    }
    fn profiles(&self, key: &str) -> Result<ProfileList, SyncError> {
        let key = if key == M_NEW_KEY { M_KEY } else { key };
        let during = self.during_list.lock().unwrap().take();
        if let Some(during) = during {
            during();
        }
        if self.unlisted.load(Ordering::SeqCst) {
            self.up()?;
            return Err(SyncError::Malformed {
                detail: "an odd list".to_owned(),
            });
        }
        self.of(key)?.profiles(key)
    }
    fn authenticate_profile(
        &self,
        main_key: &str,
        profile: ProfileId,
        pin: Option<&Pin>,
    ) -> Result<ProfileSession, ProfileAuthError> {
        if let Some(pin) = pin {
            self.pins
                .lock()
                .unwrap()
                .push((profile, pin.expose().to_owned()));
        }
        let meanwhile = self.meanwhile.lock().unwrap().take();
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        self.of(main_key)
            .map_err(|_| ProfileAuthError::Unreachable)?
            .authenticate_profile(main_key, profile, pin)
    }
}

// --- The secret store, which can die or refuse at any write ---

struct Keys {
    held: Arc<InMemorySecretStore>,
    /// Writes left before the process dies.
    life: AtomicI64,
    /// The one write, counted from here, that is refused.
    refuse: AtomicI64,
    /// Every write is refused once this many have gone.
    stuck: AtomicI64,
}

impl Keys {
    fn new(held: Arc<InMemorySecretStore>) -> Self {
        Self {
            held,
            life: AtomicI64::new(i64::MAX),
            refuse: AtomicI64::new(-1),
            stuck: AtomicI64::new(i64::MAX),
        }
    }

    fn step(&self) -> Result<(), ()> {
        assert!(
            self.life.fetch_sub(1, Ordering::SeqCst) > 0,
            "the process died"
        );
        if self.stuck.fetch_sub(1, Ordering::SeqCst) <= 0 {
            return Err(());
        }
        match self.refuse.fetch_sub(1, Ordering::SeqCst) {
            0 => Err(()),
            _ => Ok(()),
        }
    }
}

impl SecretStore for Keys {
    fn backend(&self) -> SecretBackend {
        self.held.backend()
    }
    fn write(&self, kind: CredentialKind, value: &str) -> Result<(), SecretError> {
        self.step().map_err(|()| SecretError::Write {
            detail: "refused".to_owned(),
        })?;
        self.held.write(kind, value)
    }
    fn read(&self, kind: CredentialKind) -> Result<Option<String>, SecretError> {
        self.held.read(kind)
    }
    fn remove(&self, kind: CredentialKind) -> Result<(), SecretError> {
        self.step().map_err(|()| SecretError::Remove {
            detail: "refused".to_owned(),
        })?;
        self.held.remove(kind)
    }
}

// --- A machine ---

struct Machine {
    directory: tempfile::TempDir,
    secrets: Arc<InMemorySecretStore>,
    keys: Arc<Keys>,
    stremio: Arc<Accounts>,
}

fn account_profiles(main_pin: bool) -> Vec<FixtureProfile> {
    let main = FixtureProfile::new(M);
    vec![
        if main_pin { main.pin(M_PIN) } else { main },
        FixtureProfile::new(A).named("Marina").pin(A_PIN),
        FixtureProfile::new(B).named("Kids"),
    ]
}

fn listed(raw: &str, name: &str, has_pin: bool) -> AccountProfile {
    AccountProfile {
        id: id(raw),
        name: name.to_owned(),
        has_pin,
        can_manage_addons: true,
        main: raw == M || raw == O,
        picture: None,
    }
}

fn three(main_pin: bool) -> Vec<AccountProfile> {
    vec![
        listed(M, "", main_pin),
        listed(A, "Marina", true),
        listed(B, "Kids", false),
    ]
}

fn signed_record(list: Vec<AccountProfile>) -> ProfileRecord {
    let ids: BTreeSet<ProfileId> = list.iter().map(|one| one.id).collect();
    ProfileRecord {
        account: Some(list[0].id.as_str().to_owned()),
        owner_known: true,
        local_adopted: true,
        open: Some(list[0].id),
        used_here: ids.clone(),
        addons_read: ids,
        list,
        ..ProfileRecord::default()
    }
}

fn addon(name: &str) -> Addon {
    Addon::new(
        ManifestUrl::parse(&format!("https://{name}.example.org/manifest.json")).unwrap(),
        Manifest::parse(&format!(
            r#"{{"id":"org.example.{name}","name":"{name}","version":"1.0.0",
                "resources":["meta","stream"],"types":["movie"],"catalogs":[]}}"#
        ))
        .unwrap(),
    )
}

fn watched(video: &str, position: f64, at: i64) -> WatchProgress {
    let stub = TitleStub::parse(&TitleCard {
        addon: None,
        id: video.to_owned(),
        r#type: "movie".to_owned(),
        name: "A Film".to_owned(),
        poster: None,
        background: None,
        logo: None,
    })
    .unwrap();
    let video = VideoRef::parse("movie", video).unwrap();
    let mut entry = WatchProgress::starting(video, stub, Some(position), at);
    entry.duration = Some(6000.0);
    entry
}

/// A profile's set of data, each told apart by `mark`.
#[derive(Debug, Clone, PartialEq)]
struct Held {
    language: String,
    addons: Vec<String>,
    /// Video and position.
    watch: Vec<(String, i64)>,
}

fn held(language: &str, addons: &[&str], watch: &[(&str, i64)]) -> Held {
    Held {
        language: language.to_owned(),
        addons: addons
            .iter()
            .map(|name| format!("org.example.{name}"))
            .collect(),
        watch: watch.iter().map(|(v, p)| ((*v).to_owned(), *p)).collect(),
    }
}

impl Machine {
    fn new(main_pin: bool) -> Self {
        let secrets = Arc::new(InMemorySecretStore::new());
        Self {
            directory: tempfile::tempdir().unwrap(),
            keys: Arc::new(Keys::new(secrets.clone())),
            secrets,
            stremio: Arc::new(Accounts::new(account_profiles(main_pin))),
        }
    }

    fn store(&self) -> SqliteStore {
        SqliteStore::open(self.directory.path().join("host.db")).expect("opens")
    }

    fn fill(&self, profile: &str, language: &str, name: &str, watch: &[(&str, f64, i64)]) {
        let store = self.store().for_profile(&id(profile));
        let mut preferences = Preferences::new();
        preferences.set_subtitle_languages(LanguageList::parse(&[language]).unwrap());
        store.write_preferences(&preferences).unwrap();
        store.write_addons(&[addon(name)]).unwrap();
        for (video, position, at) in watch {
            store
                .write_watch_progress(&watched(video, *position, *at))
                .unwrap();
        }
    }

    fn record(&self, record: &ProfileRecord) {
        self.store().write_profiles(record).unwrap();
    }

    fn key(&self, kind: CredentialKind, value: &str) {
        self.secrets.write(kind, value).unwrap();
    }

    fn held_key(&self, kind: CredentialKind) -> Option<String> {
        self.secrets.read(kind).unwrap()
    }

    fn start(&self) -> Door {
        self.start_on(Arc::new(FixtureClock::new().at(AT)))
    }

    fn start_on(&self, clock: Arc<FixtureClock>) -> Door {
        let host = Host::new(
            Arc::new(self.store()),
            Arc::new(FixtureFetcher::new().serving(
                "https://api.themoviedb.org/3/configuration?api_key=fixture-tmdb-typed",
                "{}",
            )),
            self.keys.clone(),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            clock,
        )
        .expect("a Host starts")
        .with_stremio(self.stremio.clone())
        .with_account_copies(Arc::new(InMemoryAccountCopies::new()))
        .with_version("9.9.9");
        Door(HostDoor::new(host))
    }

    fn data(&self, profile: &str) -> Held {
        let store = self.store().for_profile(&id(profile));
        let preferences = store.read_preferences().unwrap();
        let mut watch: Vec<(String, i64)> = store
            .read_watch_progress()
            .unwrap()
            .into_iter()
            .map(|entry| (entry.video.id, entry.position.unwrap_or_default() as i64))
            .collect();
        watch.sort();
        Held {
            language: preferences
                .subtitle_languages()
                .iter()
                .map(ToString::to_string)
                .collect(),
            addons: store
                .read_addons()
                .unwrap()
                .iter()
                .map(|addon| addon.id().as_str().to_owned())
                .collect(),
            watch,
        }
    }

    fn read_record(&self) -> ProfileRecord {
        self.store().read_profiles().unwrap()
    }

    /// Everything an import may touch.
    fn everything(&self) -> (Vec<(String, Held)>, Vec<Option<String>>, ProfileRecord) {
        let data = self
            .store()
            .read_profile_ids()
            .unwrap()
            .into_iter()
            .map(|one| (one.as_str().to_owned(), self.data(one.as_str())))
            .collect();
        let mut slots = vec![CredentialKind::TmdbKey, CredentialKind::StremioAuthKey];
        for raw in [M, A, B, O, P] {
            slots.push(CredentialKind::ProfileAuthKey(id(raw)));
        }
        let keys = slots.into_iter().map(|slot| self.held_key(slot)).collect();
        (data, keys, self.read_record())
    }

    fn no_backup_is_left(&self) {
        let mut slots = vec![
            CredentialKind::TmdbKeyBeforeImport,
            CredentialKind::StremioAuthKeyBeforeImport,
        ];
        for raw in [M, A, B, O, P] {
            slots.push(CredentialKind::ProfileAuthKeyBeforeImport(id(raw)));
        }
        for slot in slots {
            assert_eq!(self.held_key(slot), None, "{slot:?} is left");
        }
    }
}

struct Door(HostDoor);

impl Door {
    fn take(&self, body: Value) {
        self.0.dispatch(action(body)).expect("taken");
        self.sync();
    }

    fn sync(&self) {
        while self.0.sync().ran > 0 {}
    }

    fn choose(&self, profile: &str, pin: Option<&str>) {
        let mut body = json!({ "type": "choose_profile", "profile": profile });
        if let Some(pin) = pin {
            body["pin"] = json!(pin);
        }
        self.take(body);
    }

    fn sign_in(&self, email: &str) {
        self.take(json!({ "type": "sign_in_stremio", "email": email, "password": "secret" }));
    }

    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn open(&self) -> Option<ProfileId> {
        self.snapshot().open_profile
    }

    /// Export with the sign-in, giving these PINs.
    fn export_with_sign_in(&self, pins: &[(&str, &str)]) -> (Vec<u8>, ExportReport) {
        let mut session = self.0.begin_export().expect("the export begins");
        for (profile, pin) in pins {
            self.0
                .check_export_pin(&mut session, id(profile), Pin::new(*pin))
                .expect("the PIN is accepted");
        }
        self.write(Some(&session))
    }

    fn export(&self) -> (Vec<u8>, ExportReport) {
        self.write(None)
    }

    fn write(&self, session: Option<&ExportSession>) -> (Vec<u8>, ExportReport) {
        let (file, report) = self.0.export_data(session).expect("the file is written");
        (file.as_bytes().to_vec(), report)
    }

    fn import(&self, file: &[u8]) -> Imported {
        self.import_keeping(file).0
    }

    /// Also the copy of before.
    fn import_keeping(&self, file: &[u8]) -> (Imported, Vec<u8>) {
        let mut copy = Vec::new();
        let imported = self
            .0
            .import_data(file, |exported| {
                copy = exported.as_bytes().to_vec();
                Ok(())
            })
            .expect("the file is taken");
        (imported, copy)
    }
}

fn json_of(file: &[u8]) -> Value {
    serde_json::from_slice(file).unwrap()
}

/// The ids of the profiles a named file holds the data of.
fn named(file: &[u8]) -> Vec<String> {
    let mut ids: Vec<String> = json_of(file)["profiles"]
        .as_array()
        .expect("a named file")
        .iter()
        .map(|one| one["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

fn credentials(file: &[u8]) -> Value {
    json_of(file)["credentials"].clone()
}

/// The machine the files are exported from: three profiles, signed in on main.
fn source(main_pin: bool) -> Machine {
    let machine = Machine::new(main_pin);
    machine.fill(M, "pt", "m-file", &[("tt0000001", 100.0, 3_000)]);
    machine.fill(A, "fr", "a-file", &[("tt0000002", 200.0, 3_000)]);
    machine.fill(B, "it", "b-file", &[("tt0000003", 300.0, 3_000)]);
    machine.record(&signed_record(three(main_pin)));
    machine.key(CredentialKind::StremioAuthKey, M_KEY);
    machine.key(CredentialKind::TmdbKey, TMDB);
    machine
}

/// The source with main chosen.
fn chosen(machine: &Machine, main_pin: bool) -> Door {
    let door = machine.start();
    door.choose(M, main_pin.then_some(M_PIN));
    assert_eq!(door.open(), Some(id(M)));
    door
}

fn all_given(main_pin: bool) -> Vec<u8> {
    let machine = source(main_pin);
    let door = chosen(&machine, main_pin);
    let mut pins = vec![(A, A_PIN)];
    if main_pin {
        pins.push((M, M_PIN));
    }
    door.export_with_sign_in(&pins).0
}

/// Main's PIN not given: Marina's and the Kids' data, and no sign-in.
fn without_main_key() -> Vec<u8> {
    let machine = source(true);
    let door = chosen(&machine, true);
    door.export_with_sign_in(&[(A, A_PIN)]).0
}

/// A Host that holds only the Kids' key.
fn extra_marked() -> Vec<u8> {
    let machine = source(false);
    machine
        .secrets
        .remove(CredentialKind::StremioAuthKey)
        .unwrap();
    machine.key(CredentialKind::ProfileAuthKey(id(B)), "fixture-b-key");
    let mut record = signed_record(vec![listed(B, "Kids", false)]);
    record.account = Some(M.to_owned());
    record.list = three(false);
    record.open = Some(id(B));
    machine.record(&record);
    let door = machine.start();
    door.choose(B, None);
    let (file, _) = door.export_with_sign_in(&[]);
    file
}

fn format_one(key: Option<&str>) -> Vec<u8> {
    let manifest: Value = serde_json::to_value(addon("old-file").manifest()).unwrap();
    let mut file = json!({
        "kind": "streamingapp/data", "format": 1, "appVersion": "0.1.1", "exportedAt": 1,
        "preferences": { "subtitleLanguages": ["es"] },
        "addons": [{ "url": "https://old-file.example.org/manifest.json",
                     "manifest": manifest, "enabled": true }],
        "watchProgress": [watched("tt0000009", 900.0, 4_000)],
        "titleLinks": [],
    });
    if let Some(key) = key {
        file["credentials"] = json!({ "stremioAuthKey": key });
    }
    serde_json::to_vec(&file).unwrap()
}

fn old() -> Held {
    held("es", &["old-file"], &[("tt0000009", 900)])
}

fn of_file(profile: &str) -> Held {
    match profile {
        M => held("pt", &["m-file"], &[("tt0000001", 100)]),
        A => held("fr", &["a-file"], &[("tt0000002", 200)]),
        _ => held("it", &["b-file"], &[("tt0000003", 300)]),
    }
}

/// The same account on another machine, with data of its own.
fn same_account() -> Machine {
    let machine = Machine::new(false);
    machine.fill(
        M,
        "de",
        "m-here",
        &[("tt0000001", 1.0, 1_000), ("tt0000011", 11.0, 1_000)],
    );
    machine.fill(A, "de", "a-here", &[("tt0000002", 999.0, 9_000)]);
    machine.fill(B, "de", "b-here", &[("tt0000013", 13.0, 1_000)]);
    machine.record(&signed_record(three(false)));
    machine.key(CredentialKind::StremioAuthKey, M_KEY);
    machine
}

fn other_account() -> Machine {
    let machine = Machine::new(false);
    machine.fill(O, "ja", "o-here", &[("tt0000021", 21.0, 1_000)]);
    machine.fill(P, "ko", "p-here", &[("tt0000022", 22.0, 1_000)]);
    machine.record(&signed_record(vec![
        listed(O, "", false),
        listed(P, "Guest", false),
    ]));
    machine.key(CredentialKind::StremioAuthKey, O_KEY);
    machine.key(CredentialKind::ProfileAuthKey(id(P)), "fixture-p-key");
    machine
}

/// The same account after a sign-out with three profiles: all hidden.
fn signed_out() -> Machine {
    let machine = same_account();
    let door = chosen(&machine, false);
    door.take(json!({ "type": "sign_out_stremio" }));
    assert_eq!(door.open(), None);
    assert!(!door.snapshot().protection.stremio_held);
    drop(door);
    machine
}

/// A machine with its own data and no account.
fn clean_with_local() -> Machine {
    let machine = Machine::new(false);
    machine.fill(
        LOCAL,
        "nl",
        "local-here",
        &[("tt0000031", 31.0, 1_000), ("tt0000001", 7.0, 500)],
    );
    machine
}

fn assert_asks(door: &Door) {
    let snapshot = door.snapshot();
    assert_eq!(snapshot.open_profile, None);
    assert!(snapshot.protection.stremio_held);
    assert_eq!(snapshot.profiles.len(), 3);
    assert!(snapshot.watch_progress.is_empty() && snapshot.addons.is_empty());
}

// --- Export ---

#[test]
fn export_with_every_pin_holds_every_profile_and_mains_key_only() {
    let machine = source(true);
    machine.key(CredentialKind::ProfileAuthKey(id(A)), "fixture-a-key");
    let door = chosen(&machine, true);
    let session = door.0.begin_export().unwrap();
    let asked: Vec<(ProfileId, bool)> = session
        .questions()
        .iter()
        .map(|one| (one.id, one.main))
        .collect();
    assert_eq!(asked, [(id(M), true), (id(A), false)]);
    let before = machine.stremio.pins().len();

    let (file, report) = door.export_with_sign_in(&[(M, M_PIN), (A, A_PIN)]);

    assert_eq!(named(&file), [M, A, B]);
    assert_eq!(json_of(&file)["format"], 2);
    assert_eq!(json_of(&file)["account"], M);
    assert_eq!(
        credentials(&file),
        json!({ "tmdbKey": TMDB, "stremioAuthKey": M_KEY })
    );
    assert_eq!(report, ExportReport::default());
    // Each PIN once, and none in the file.
    assert_eq!(machine.stremio.pins().len() - before, 2);
    let text = String::from_utf8(file).unwrap();
    assert!(!text.contains(M_PIN) && !text.contains(A_PIN) && !text.contains("fixture-a-key"));
    assert!(!text.contains("fixture-profile-key"));
    assert_eq!(door.open(), Some(id(M)));
}

#[test]
fn a_wrong_or_missing_pin_leaves_that_profile_out_and_names_it() {
    let machine = source(true);
    let door = chosen(&machine, true);
    let mut session = door.0.begin_export().unwrap();
    door.0
        .check_export_pin(&mut session, id(M), Pin::new(M_PIN))
        .unwrap();
    let before = machine.stremio.pins().len();

    let refused = door
        .0
        .check_export_pin(&mut session, id(A), Pin::new(WRONG))
        .unwrap_err();

    assert_eq!(refused, DataFileError::PinNotAccepted);
    assert!(!format!("{refused:?} {refused}").contains(WRONG));
    assert_eq!(
        machine.stremio.pins().len() - before,
        1,
        "one try per press"
    );
    let (file, report) = door.write(Some(&session));
    assert_eq!(named(&file), [M, B]);
    assert_eq!(report.left_out, ["Marina"]);
    assert!(!report.sign_in_left_out);
}

#[test]
fn without_mains_pin_there_is_no_sign_in_and_the_others_still_go() {
    let machine = source(true);
    let door = chosen(&machine, true);

    let (file, report) = door.export_with_sign_in(&[(A, A_PIN)]);

    assert_eq!(named(&file), [A, B]);
    assert_eq!(json_of(&file)["account"], M);
    assert_eq!(credentials(&file), json!({ "tmdbKey": TMDB }));
    assert!(report.sign_in_left_out);
    assert_eq!(report.left_out, [""]);
}

#[test]
fn a_pin_already_accepted_is_not_sent_again() {
    let machine = source(false);
    let door = chosen(&machine, false);
    let mut session = door.0.begin_export().unwrap();
    for _ in 0..2 {
        door.0
            .check_export_pin(&mut session, id(A), Pin::new(A_PIN))
            .unwrap();
    }
    assert_eq!(machine.stremio.pins().len(), 1);
}

#[test]
fn without_the_sign_in_it_holds_the_profile_in_use_and_no_key_offline() {
    let machine = source(true);
    let door = chosen(&machine, true);
    machine.stremio.offline.store(true, Ordering::SeqCst);

    let (file, report) = door.export();

    let file = json_of(&file);
    assert_eq!(file["format"], 2);
    assert!(file.get("profiles").is_none() && file.get("account").is_none());
    assert!(file.get("credentials").is_none());
    assert_eq!(file["addons"][0]["manifest"]["id"], "org.example.m-file");
    // The others on this machine are named, so that nobody takes them for saved.
    assert_eq!(report.left_out, ["Marina", "Kids"]);
}

#[test]
fn an_account_of_one_profile_is_named_with_its_key() {
    let machine = Machine::new(false);
    machine.stremio.m.set_profiles(vec![FixtureProfile::new(M)]);
    machine.fill(M, "pt", "m-file", &[]);
    machine.record(&signed_record(vec![listed(M, "", false)]));
    machine.key(CredentialKind::StremioAuthKey, M_KEY);
    let door = machine.start();

    let (file, report) = door.export_with_sign_in(&[]);

    assert_eq!(named(&file), [M]);
    assert_eq!(credentials(&file), json!({ "stremioAuthKey": M_KEY }));
    assert_eq!(report, ExportReport::default());
}

#[test]
fn with_the_sign_in_and_no_network_nothing_is_written() {
    let machine = source(false);
    let door = chosen(&machine, false);
    machine.stremio.offline.store(true, Ordering::SeqCst);

    assert_eq!(
        door.0.begin_export().unwrap_err(),
        DataFileError::NeedsInternet
    );
}

#[test]
fn a_pin_checked_offline_is_not_taken_for_wrong() {
    let machine = source(false);
    let door = chosen(&machine, false);
    let mut session = door.0.begin_export().unwrap();
    machine.stremio.offline.store(true, Ordering::SeqCst);

    assert_eq!(
        door.0
            .check_export_pin(&mut session, id(A), Pin::new(A_PIN))
            .unwrap_err(),
        DataFileError::NeedsInternet
    );
}

#[test]
fn a_dead_main_key_asks_to_sign_in_again() {
    let machine = source(false);
    let door = chosen(&machine, false);
    let mut session = door.0.begin_export().unwrap();
    machine.stremio.m.killing_main_key();

    assert_eq!(
        door.0
            .check_export_pin(&mut session, id(A), Pin::new(A_PIN))
            .unwrap_err(),
        DataFileError::SignInAgain
    );
    assert_eq!(
        door.0.begin_export().unwrap_err(),
        DataFileError::SignInAgain
    );
}

#[test]
fn a_pin_added_since_the_questions_leaves_that_profile_out() {
    let machine = source(false);
    let door = chosen(&machine, false);
    let session = door.0.begin_export().unwrap();
    machine.stremio.m.set_profiles(vec![
        FixtureProfile::new(M),
        FixtureProfile::new(A).named("Marina").pin(A_PIN),
        FixtureProfile::new(B).named("Kids").pin("3333"),
    ]);
    // Anything that reads the list: opening the chooser does.
    door.take(json!({ "type": "profiles_opened" }));

    let (file, report) = door.write(Some(&session));

    assert_eq!(named(&file), [M]);
    assert_eq!(report.left_out, ["Marina", "Kids"]);
}

#[test]
fn a_host_signed_in_to_an_extra_exports_that_key_marked_and_that_profile_alone() {
    let file = extra_marked();

    assert_eq!(named(&file), [B]);
    assert_eq!(
        credentials(&file),
        json!({ "tmdbKey": TMDB, "profileAuthKey": { "profile": B, "key": "fixture-b-key" } })
    );
}

#[test]
fn signed_out_with_the_sign_in_asked_holds_the_place_in_use_and_no_stremio_key() {
    let machine = signed_out();
    machine.key(CredentialKind::TmdbKey, TMDB);
    let door = machine.start();

    let (file, _) = door.export_with_sign_in(&[]);

    assert!(json_of(&file).get("profiles").is_none());
    assert_eq!(credentials(&file), json!({ "tmdbKey": TMDB }));
    assert_eq!(json_of(&file)["addons"], json!([]));
}

#[test]
fn with_nobody_chosen_neither_half_runs() {
    let machine = source(false);
    let door = machine.start();

    assert_eq!(
        door.0.begin_export().unwrap_err(),
        DataFileError::NoProfileOpen
    );
    assert_eq!(
        door.0.export_data(None).unwrap_err(),
        DataFileError::NoProfileOpen
    );
    assert_eq!(
        door.0
            .import_data(&format_one(None), |_| panic!("no copy"))
            .unwrap_err(),
        DataFileError::NoProfileOpen
    );
}

#[test]
fn an_export_begun_before_a_sign_out_writes_nothing() {
    let machine = source(false);
    let door = chosen(&machine, false);
    let session = door.0.begin_export().unwrap();
    door.take(json!({ "type": "sign_out_stremio" }));

    let refused = door.0.export_data(Some(&session)).unwrap_err();

    assert!(matches!(
        refused,
        DataFileError::AccountChanged | DataFileError::NoProfileOpen
    ));
}

#[test]
fn a_profile_gone_from_the_account_is_counted_not_dropped_silently() {
    let machine = source(false);
    machine.fill(P, "ko", "gone", &[]);
    let door = chosen(&machine, false);

    let (file, report) = door.export_with_sign_in(&[(A, A_PIN)]);

    assert_eq!(named(&file), [M, A, B]);
    assert_eq!(report.elsewhere, 1);
}

// --- Import: a file that names profiles and brings main's key ---

#[test]
fn all_onto_a_clean_install_asks_who_is_watching_and_holds_everything() {
    let file = all_given(false);
    let machine = Machine::new(false);
    let door = machine.start();

    let imported = door.import(&file);

    assert_eq!((imported.hidden, imported.apart), (0, false));
    assert_asks(&door);
    for profile in [M, A, B] {
        assert_eq!(machine.data(profile), of_file(profile));
    }
    assert_eq!(
        machine.held_key(CredentialKind::StremioAuthKey).as_deref(),
        Some(M_KEY)
    );
    assert_eq!(
        machine.held_key(CredentialKind::TmdbKey).as_deref(),
        Some(TMDB)
    );
    machine.no_backup_is_left();
    door.sync();
    assert!(machine.read_record().owner_known);
    assert_asks(&door);
    door.choose(B, None);
    assert_eq!(door.open(), Some(id(B)));
    assert_eq!(door.snapshot().addons[0].id.as_str(), "org.example.b-file");
}

#[test]
fn all_onto_a_clean_install_with_data_of_its_own_gives_that_to_main_first() {
    let file = all_given(false);
    let machine = clean_with_local();
    let door = machine.start();

    door.import(&file);
    door.sync();

    assert_asks(&door);
    // Replaced, and the Watch progress merged: the file's is newer for one.
    assert_eq!(
        machine.data(M),
        held("pt", &["m-file"], &[("tt0000001", 100), ("tt0000031", 31)])
    );
    assert_eq!(machine.data(LOCAL).watch, []);
    assert_eq!(machine.data(LOCAL).addons, Vec::<String>::new());
}

#[test]
fn all_onto_the_same_account_replaces_merges_and_asks() {
    let file = all_given(false);
    let machine = same_account();
    machine.key(CredentialKind::ProfileAuthKey(id(A)), "fixture-a-key");
    let door = chosen(&machine, false);

    door.import(&file);
    door.sync();

    assert_asks(&door);
    assert_eq!(
        machine.data(M),
        held("pt", &["m-file"], &[("tt0000001", 100), ("tt0000011", 11)])
    );
    // Watched here since: the later write stays.
    assert_eq!(
        machine.data(A),
        held("fr", &["a-file"], &[("tt0000002", 999)])
    );
    assert_eq!(
        machine
            .held_key(CredentialKind::ProfileAuthKey(id(A)))
            .as_deref(),
        Some("fixture-a-key")
    );
    assert!(
        machine.read_record().owner_known,
        "the same key needs no asking"
    );
}

#[test]
fn a_profile_the_file_leaves_out_is_untouched() {
    let machine = source(false);
    let door = chosen(&machine, false);
    let (file, _) = door.export_with_sign_in(&[]);
    let there = same_account();
    let door = chosen(&there, false);

    door.import(&file);

    assert_eq!(
        there.data(A),
        held("de", &["a-here"], &[("tt0000002", 999)])
    );
}

#[test]
fn all_onto_another_account_drops_its_keys_and_leaves_its_data_hidden() {
    let file = all_given(false);
    let machine = other_account();
    let before_o = machine.data(O);
    let door = chosen_of(&machine, O);

    let imported = door.import(&file);
    door.sync();

    assert_eq!(imported.hidden, 0);
    assert_asks(&door);
    assert_eq!(machine.data(O), before_o);
    assert_eq!(
        machine.held_key(CredentialKind::StremioAuthKey).as_deref(),
        Some(M_KEY)
    );
    assert_eq!(
        machine.held_key(CredentialKind::ProfileAuthKey(id(P))),
        None
    );
    assert_eq!(machine.read_record().account.as_deref(), Some(M));
    machine.no_backup_is_left();
    door.choose(M, None);
    assert_eq!(door.snapshot().addons[0].id.as_str(), "org.example.m-file");
}

fn chosen_of(machine: &Machine, profile: &str) -> Door {
    let door = machine.start();
    door.choose(profile, None);
    assert_eq!(door.open(), Some(id(profile)));
    door
}

#[test]
fn all_after_a_sign_out_brings_the_account_back_and_leaves_local_alone() {
    let file = all_given(false);
    let machine = signed_out();
    machine.fill(LOCAL, "nl", "guest", &[("tt0000031", 31.0, 1_000)]);
    let door = machine.start();

    door.import(&file);
    door.sync();

    assert_asks(&door);
    assert_eq!(
        machine.data(LOCAL),
        held("nl", &["guest"], &[("tt0000031", 31)])
    );
    door.choose(M, None);
    assert_eq!(door.snapshot().addons[0].id.as_str(), "org.example.m-file");
}

#[test]
fn an_import_with_the_sign_in_survives_a_restart() {
    let file = all_given(false);
    let machine = Machine::new(false);
    machine.stremio.offline.store(true, Ordering::SeqCst);
    let door = machine.start();
    door.import(&file);
    assert_asks(&door);
    drop(door);

    let door = machine.start();

    assert_asks(&door);
    machine.stremio.offline.store(false, Ordering::SeqCst);
    door.take(json!({ "type": "profiles_opened" }));
    door.choose(B, None);
    assert_eq!(door.open(), Some(id(B)));
}

// --- Import: a file that names profiles and brings no key ---

#[test]
fn no_key_onto_a_clean_install_is_hidden_until_the_account_signs_in() {
    let file = without_main_key();
    let machine = Machine::new(false);
    let door = machine.start();

    let imported = door.import(&file);

    assert_eq!(imported.hidden, 2);
    assert!(!door.snapshot().protection.stremio_held);
    assert_eq!(door.snapshot().profiles.len(), 0);
    assert!(door.snapshot().addons.is_empty());
    assert_eq!(machine.data(A), of_file(A));
    assert_eq!(machine.read_record().account, None);

    door.sign_in("ada@example.org");
    door.choose(A, Some(A_PIN));
    assert_eq!(door.snapshot().addons[0].id.as_str(), "org.example.a-file");
    assert_eq!(machine.data(A), of_file(A));
}

#[test]
fn what_a_file_brought_for_main_is_not_lost_to_this_machines_own_at_sign_in() {
    // A file that names main and brings no key, as one edited or cut by hand.
    let mut file = json_of(&all_given(false));
    file.as_object_mut().unwrap().remove("credentials");
    let machine = clean_with_local();
    let door = machine.start();
    door.import(&serde_json::to_vec(&file).unwrap());

    door.sign_in("ada@example.org");

    assert_eq!(
        machine.data(M),
        held(
            "pt",
            &["m-file", "local-here"],
            &[("tt0000001", 100), ("tt0000031", 31)]
        )
    );
}

#[test]
fn no_key_onto_the_same_account_takes_it_in_place_without_asking() {
    let file = without_main_key();
    let machine = same_account();
    let door = chosen(&machine, false);

    let imported = door.import(&file);

    assert_eq!(imported.hidden, 0);
    assert_eq!(door.open(), Some(id(M)));
    // Main was left out of the file.
    assert_eq!(door.snapshot().addons[0].id.as_str(), "org.example.m-here");
    assert_eq!(
        machine.data(A),
        held("fr", &["a-file"], &[("tt0000002", 999)])
    );
    assert_eq!(
        machine.data(B),
        held("it", &["b-file"], &[("tt0000003", 300), ("tt0000013", 13)])
    );
}

#[test]
fn no_key_replaces_the_open_profile_on_screen() {
    let file = without_main_key();
    let machine = same_account();
    let door = chosen_of(&machine, B);

    door.import(&file);

    assert_eq!(door.open(), Some(id(B)));
    assert_eq!(door.snapshot().addons[0].id.as_str(), "org.example.b-file");
    assert_eq!(door.snapshot().watch_progress.len(), 2);
}

#[test]
fn no_key_onto_another_account_changes_nothing_of_it_and_says_hidden() {
    let file = without_main_key();
    let machine = other_account();
    let (before_o, keys) = (machine.data(O), machine.everything().1);
    let door = chosen_of(&machine, O);

    let imported = door.import(&file);

    assert_eq!(imported.hidden, 2);
    assert_eq!(door.open(), Some(id(O)));
    assert_eq!(machine.data(O), before_o);
    assert_eq!(machine.everything().1[1..], keys[1..]);
    door.sign_in("ada@example.org");
    door.choose(B, None);
    assert_eq!(door.snapshot().addons[0].id.as_str(), "org.example.b-file");
}

#[test]
fn no_key_after_a_sign_out_stays_hidden_and_shows_at_the_next_sign_in() {
    let file = without_main_key();
    let machine = signed_out();
    let door = machine.start();

    let imported = door.import(&file);

    assert_eq!(imported.hidden, 2);
    assert!(!door.snapshot().protection.stremio_held);
    assert!(door.snapshot().addons.is_empty());
    door.sign_in("ada@example.org");
    door.choose(B, None);
    assert_eq!(door.snapshot().addons[0].id.as_str(), "org.example.b-file");
}

// --- Import: an extra's key ---

#[test]
fn an_extras_key_goes_to_its_slot_on_a_clean_install() {
    let file = extra_marked();
    let machine = Machine::new(false);
    let door = machine.start();

    door.import(&file);
    door.sync();

    assert_asks(&door);
    assert_eq!(machine.held_key(CredentialKind::StremioAuthKey), None);
    assert_eq!(
        machine
            .held_key(CredentialKind::ProfileAuthKey(id(B)))
            .as_deref(),
        Some("fixture-b-key")
    );
    assert_eq!(machine.data(B), of_file(B));
}

#[test]
fn an_extras_key_leaves_mains_where_it_is() {
    let file = extra_marked();
    let machine = same_account();
    let door = chosen(&machine, false);

    door.import(&file);

    assert_asks(&door);
    assert_eq!(
        machine.held_key(CredentialKind::StremioAuthKey).as_deref(),
        Some(M_KEY)
    );
    assert_eq!(
        machine
            .held_key(CredentialKind::ProfileAuthKey(id(B)))
            .as_deref(),
        Some("fixture-b-key")
    );
    assert_eq!(
        machine.data(A),
        held("de", &["a-here"], &[("tt0000002", 999)])
    );
}

#[test]
fn an_extras_key_of_another_account_replaces_every_key_held() {
    let file = extra_marked();
    let machine = other_account();
    let door = chosen_of(&machine, O);

    door.import(&file);

    assert_asks(&door);
    assert_eq!(machine.held_key(CredentialKind::StremioAuthKey), None);
    assert_eq!(
        machine.held_key(CredentialKind::ProfileAuthKey(id(P))),
        None
    );
    assert!(machine
        .held_key(CredentialKind::ProfileAuthKey(id(B)))
        .is_some());
}

// --- Import: a file that names nobody ---

#[test]
fn an_unnamed_file_goes_into_the_open_profile() {
    let file = source(false);
    let file = chosen(&file, false).export().0;
    let machine = same_account();
    let door = chosen_of(&machine, B);

    let imported = door.import(&file);

    assert_eq!((imported.hidden, imported.apart), (0, false));
    assert_eq!(door.open(), Some(id(B)));
    assert_eq!(
        machine.data(B),
        held("pt", &["m-file"], &[("tt0000001", 100), ("tt0000013", 13)])
    );
    assert_eq!(
        machine.data(M),
        held("de", &["m-here"], &[("tt0000001", 1), ("tt0000011", 11)])
    );
}

#[test]
fn an_older_file_imports_as_it_did_with_no_key_or_the_same_one() {
    for key in [None, Some(M_KEY)] {
        let machine = same_account();
        let door = chosen(&machine, false);

        door.import(&format_one(key));

        assert_eq!(door.open(), Some(id(M)), "nobody is asked");
        assert_eq!(
            machine.data(M),
            held(
                "es",
                &["old-file"],
                &[("tt0000001", 1), ("tt0000009", 900), ("tt0000011", 11)]
            )
        );
        assert!(machine.read_record().owner_known);
    }
}

#[test]
fn an_older_file_with_a_new_key_waits_apart_then_joins_the_same_account() {
    let machine = same_account();
    machine.stremio.offline.store(true, Ordering::SeqCst);
    let door = chosen(&machine, false);
    let m_before = machine.data(M);

    door.import(&format_one(Some(M_NEW_KEY)));

    // Shown, and nobody's until Stremio says.
    assert_eq!(
        door.snapshot().addons[0].id.as_str(),
        "org.example.old-file"
    );
    assert_eq!(door.open(), None);
    assert_eq!(door.snapshot().profiles.len(), 0);
    assert_eq!(machine.data(M), m_before);
    drop(door);
    let door = machine.start();
    assert_eq!(
        door.snapshot().addons[0].id.as_str(),
        "org.example.old-file"
    );

    machine.stremio.offline.store(false, Ordering::SeqCst);
    door.take(json!({ "type": "profiles_opened" }));

    assert_asks(&door);
    assert_eq!(
        machine.data(M),
        held(
            "es",
            &["old-file"],
            &[("tt0000001", 1), ("tt0000009", 900), ("tt0000011", 11)]
        )
    );
    assert_eq!(machine.data("pending").watch, []);
}

#[test]
fn an_older_file_of_another_account_reaches_its_profile_and_not_this_ones() {
    let machine = same_account();
    let door = chosen(&machine, false);
    let m_before = machine.data(M);

    door.import(&format_one(Some(O_KEY)));
    door.sync();

    assert_eq!(machine.data(M), m_before);
    assert_eq!(machine.data(O), old());
    assert_eq!(machine.read_record().account.as_deref(), Some(O));
}

#[test]
fn an_older_file_after_a_sign_out_reaches_the_account_and_leaves_local_alone() {
    let machine = signed_out();
    machine.fill(LOCAL, "nl", "guest", &[("tt0000031", 31.0, 1_000)]);
    let door = machine.start();

    door.import(&format_one(Some(M_NEW_KEY)));
    door.sync();

    assert_asks(&door);
    assert_eq!(machine.data(M).addons, ["org.example.old-file".to_owned()]);
    assert_eq!(
        machine.data(LOCAL),
        held("nl", &["guest"], &[("tt0000031", 31)])
    );
}

#[test]
fn an_older_file_on_a_clean_install_is_adopted_as_before() {
    let machine = clean_with_local();
    let door = machine.start();

    door.import(&format_one(Some(M_KEY)));
    assert_eq!(
        door.snapshot().addons[0].id.as_str(),
        "org.example.old-file"
    );
    door.sync();

    assert_asks(&door);
    assert_eq!(
        machine.data(M),
        held(
            "es",
            &["old-file"],
            &[("tt0000001", 7), ("tt0000009", 900), ("tt0000031", 31)]
        )
    );
}

#[test]
fn an_unnamed_file_signed_out_says_it_stays_apart() {
    let machine = signed_out();
    let door = machine.start();

    let imported = door.import(&format_one(None));

    assert!(imported.apart);
    assert_eq!(machine.data(LOCAL), old());
}

#[test]
fn a_newer_format_is_refused_whole() {
    let mut file = json_of(&all_given(false));
    file["format"] = json!(3);

    assert_eq!(
        DataFile::parse(&serde_json::to_vec(&file).unwrap()).unwrap_err(),
        DataFileError::NewerFormat {
            format: 3,
            supported: 2
        }
    );
}

#[test]
fn a_named_key_that_says_nothing_of_whose_it_is_is_refused() {
    let whole = json_of(&all_given(false));
    for spoil in [
        (|file: &mut Value| file["account"] = Value::Null) as fn(&mut Value),
        |file| file["accountProfiles"] = json!([]),
        |file| file["account"] = json!(O),
        |file| {
            file["credentials"] = json!({ "profileAuthKey": { "profile": M, "key": "k" } });
        },
        |file| file["profiles"][0]["id"] = json!("a b"),
    ] {
        let mut file = whole.clone();
        spoil(&mut file);
        assert!(matches!(
            DataFile::parse(&serde_json::to_vec(&file).unwrap()),
            Err(DataFileError::Invalid { .. })
        ));
    }
}

// --- While something plays ---

#[test]
fn nothing_of_any_file_moves_while_something_plays() {
    for file in [
        all_given(false),
        without_main_key(),
        extra_marked(),
        format_one(Some(O_KEY)),
    ] {
        let machine = same_account();
        let door = chosen(&machine, false);
        door.take(json!({
            "type": "play_stream",
            "video": { "type": "movie", "id": "tt0000077" },
            "addon": "org.example.m-here",
            "title": { "addon": null, "id": "tt0000077", "type": "movie",
                       "name": "A Film", "poster": null },
            "stream": { "name": null, "description": null, "filename": null, "bingeGroup": null,
                        "playback": { "kind": "direct", "url": "https://stream.example.org/a.mkv" } },
        }));
        let before = machine.everything();

        let refused = door
            .0
            .import_data(&file, |_| panic!("no copy"))
            .unwrap_err();

        assert_eq!(refused, DataFileError::Playing);
        assert_eq!(machine.everything(), before);
    }
}

// --- The copy kept before ---

#[test]
fn the_copy_of_before_brings_every_profile_back_and_holds_no_key() {
    let file = all_given(false);
    let machine = same_account();
    machine.fill(LOCAL, "nl", "guest", &[("tt0000031", 31.0, 1_000)]);
    let door = chosen(&machine, false);
    let before: Vec<Held> = [LOCAL, M, A, B].map(|one| machine.data(one)).into();

    let (_, copy) = door.import_keeping(&file);

    let text = String::from_utf8(copy.clone()).unwrap();
    assert!(!text.contains(M_KEY) && json_of(&copy).get("credentials").is_none());
    assert_eq!(named(&copy), [M, A, B, LOCAL]);
    door.sync();
    door.choose(B, None);
    door.import(&copy);

    let after: Vec<Held> = [LOCAL, M, A, B].map(|one| machine.data(one)).into();
    assert_eq!(after, before);
}

#[test]
fn the_copy_of_before_empties_a_profile_that_had_nothing() {
    let file = all_given(false);
    let machine = Machine::new(false);
    machine.fill(M, "de", "m-here", &[]);
    machine.record(&signed_record(three(false)));
    machine.key(CredentialKind::StremioAuthKey, M_KEY);
    let door = chosen(&machine, false);

    let (_, copy) = door.import_keeping(&file);
    door.choose(M, None);
    door.import(&copy);

    assert_eq!(machine.data(A).addons, Vec::<String>::new());
    assert_eq!(machine.data(A).watch, []);
}

#[test]
fn the_copy_of_a_machine_with_no_account_goes_back_into_what_is_open() {
    let file = all_given(false);
    let machine = clean_with_local();
    let door = machine.start();
    let before = machine.data(LOCAL);

    let (_, copy) = door.import_keeping(&file);
    door.sync();
    door.choose(M, None);
    door.import(&copy);

    assert_eq!(machine.data(M), before);
}

// --- A failure, or the process dying, at any step ---

type Case = (fn() -> Machine, Vec<u8>);

/// Imports that move keys as well as data.
fn moving_keys() -> Vec<Case> {
    fn same_with_old_keys() -> Machine {
        let machine = same_account();
        machine.key(CredentialKind::TmdbKey, "fixture-tmdb-old");
        machine
    }
    vec![
        (other_account as fn() -> Machine, all_given(false)),
        (same_with_old_keys, all_given(false)),
        (other_account, extra_marked()),
        (same_with_old_keys, format_one(Some(O_KEY))),
    ]
}

/// What a start leaves of `machine` once its keys and data are looked at. The
/// account is not reached, so that nothing but the start moves anything.
fn after_a_start(machine: &Machine) -> (Vec<(String, Held)>, Vec<Option<String>>) {
    machine.stremio.offline.store(true, Ordering::SeqCst);
    machine.keys.life.store(i64::MAX, Ordering::SeqCst);
    drop(machine.start());
    let (data, keys, _) = machine.everything();
    (data, keys)
}

fn open_of(machine: &Machine) -> Door {
    let open = machine.read_record().list[0].id;
    chosen_of(machine, open.as_str())
}

#[test]
fn a_process_that_dies_at_any_key_leaves_all_of_before_or_all_of_after() {
    for (case, (target, file)) in moving_keys().into_iter().enumerate() {
        let done = target();
        let door = open_of(&done);
        done.stremio.offline.store(true, Ordering::SeqCst);
        door.import(&file);
        drop(door);
        let after = after_a_start(&done);

        for life in 0..40 {
            let machine = target();
            let door = open_of(&machine);
            let before = {
                let (data, keys, _) = machine.everything();
                (data, keys)
            };
            let account = machine.read_record().account.clone();
            machine.stremio.offline.store(true, Ordering::SeqCst);
            machine.keys.life.store(life, Ordering::SeqCst);
            let ran = catch_unwind(AssertUnwindSafe(|| door.import(&file)));
            drop(door);

            let now = after_a_start(&machine);

            assert!(
                now == before || now == after,
                "case {case}, died after {life} writes: {now:?}"
            );
            if now == before {
                let record = machine.read_record();
                assert_eq!(record.account, account, "case {case}, {life}");
                assert!(record.owner_known, "case {case}, {life}");
            }
            assert_eq!(machine.read_record().importing, None, "case {case}, {life}");
            machine.no_backup_is_left();
            if ran.is_ok() {
                // Each key set aside, each moved and each backup dropped.
                assert!(life >= 3, "case {case} died at {life} points only");
                break;
            }
            assert!(life < 39, "case {case} never finished");
        }
    }
}

#[test]
fn a_key_that_cannot_be_written_at_any_step_changes_nothing() {
    for (case, (target, file)) in moving_keys().into_iter().enumerate() {
        for nth in 0..40 {
            let machine = target();
            let door = open_of(&machine);
            let before = machine.everything();
            machine.stremio.offline.store(true, Ordering::SeqCst);
            machine.keys.refuse.store(nth, Ordering::SeqCst);

            match door.0.import_data(&file, |_| Ok(())) {
                // Removing what was set aside may fail after the data is kept.
                Ok(_) => {
                    if machine.keys.refuse.load(Ordering::SeqCst) >= 0 {
                        break;
                    }
                    drop(door);
                    after_a_start(&machine);
                    assert_eq!(machine.read_record().importing, None);
                    machine.no_backup_is_left();
                }
                Err(error) => {
                    assert!(
                        matches!(error, DataFileError::Secret { .. }),
                        "case {case}, {nth}: {error:?}"
                    );
                    assert_eq!(machine.everything(), before, "case {case}, {nth}");
                    machine.no_backup_is_left();
                }
            }
            assert!(nth < 39, "case {case} never ran out of writes");
        }
    }
}

#[test]
fn a_store_that_fails_inside_the_one_write_changes_nothing() {
    for table in [
        "profile_watch",
        "profile_addons",
        "device_preferences",
        "title_links",
    ] {
        let machine = other_account();
        let door = chosen_of(&machine, O);
        let before = machine.everything();
        let mut file = json_of(&all_given(false));
        file["titleLinks"] = json!([{ "type": "movie", "sourceId": "tt0000001", "tmdbId": 5 }]);
        let raw = rusqlite::Connection::open(machine.directory.path().join("host.db")).unwrap();
        raw.execute_batch(&format!(
            "CREATE TRIGGER boom BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT, 'boom'); END"
        ))
        .unwrap();

        let refused = door
            .0
            .import_data(&serde_json::to_vec(&file).unwrap(), |_| Ok(()))
            .unwrap_err();

        assert!(matches!(refused, DataFileError::Store { .. }), "{table}");
        raw.execute_batch("DROP TRIGGER boom").unwrap();
        assert_eq!(machine.everything(), before, "{table}");
        machine.no_backup_is_left();
    }
}

#[test]
fn an_unnamed_copy_puts_watch_progress_back_as_it_was() {
    let machine = clean_with_local();
    let door = machine.start();
    let before = machine.data(LOCAL);

    let (_, copy) = door.import_keeping(&format_one(None));
    assert!(json_of(&copy).get("profiles").is_none());
    door.import(&copy);

    assert_eq!(machine.data(LOCAL), before);
}

/// An import whose old keys could not be put back, on a machine of account O.
fn left_unfinished() -> (Machine, Door) {
    let machine = other_account();
    let door = chosen_of(&machine, O);
    machine.stremio.offline.store(true, Ordering::SeqCst);
    // The journal's backups and one key move, then nothing more is written.
    machine.keys.stuck.store(3, Ordering::SeqCst);
    let refused = door
        .0
        .import_data(&all_given(false), |_| Ok(()))
        .unwrap_err();
    assert!(
        matches!(refused, DataFileError::CredentialNotRestored { .. }),
        "{refused:?}"
    );
    machine.keys.stuck.store(i64::MAX, Ordering::SeqCst);
    (machine, door)
}

#[test]
fn keys_that_could_not_be_put_back_are_put_back_at_the_next_start() {
    let fresh = other_account();
    drop(chosen_of(&fresh, O));
    let (data, keys, _) = fresh.everything();
    let (machine, door) = left_unfinished();
    drop(door);

    let now = after_a_start(&machine);

    assert_eq!(now, (data, keys));
    assert!(machine.read_record().owner_known);
    machine.no_backup_is_left();
}

#[test]
fn an_unfinished_import_does_not_undo_a_later_sign_out() {
    let (machine, door) = left_unfinished();
    door.take(json!({ "type": "sign_out_stremio" }));
    drop(door);

    let door = machine.start();

    assert!(!door.snapshot().protection.stremio_held);
    assert_eq!(machine.held_key(CredentialKind::StremioAuthKey), None);
    // As the sign-out left it, not as the import found it.
    assert!(!machine.read_record().owner_known);
    machine.no_backup_is_left();
}

#[test]
fn an_unfinished_import_does_not_undo_a_later_sign_in() {
    let (machine, door) = left_unfinished();
    machine.stremio.offline.store(false, Ordering::SeqCst);
    door.sign_in("ada@example.org");
    drop(door);

    drop(machine.start());

    assert_eq!(
        machine.held_key(CredentialKind::StremioAuthKey).as_deref(),
        Some(M_KEY)
    );
    machine.no_backup_is_left();
}

#[test]
fn an_unfinished_import_does_not_take_back_a_key_signed_in_where_there_was_none() {
    let machine = signed_out();
    let door = machine.start();
    machine.stremio.offline.store(true, Ordering::SeqCst);
    // One key moves, then nothing more is written: nothing was held to set aside.
    machine.keys.stuck.store(1, Ordering::SeqCst);
    let refused = door
        .0
        .import_data(&all_given(false), |_| Ok(()))
        .unwrap_err();
    assert!(
        matches!(refused, DataFileError::CredentialNotRestored { .. }),
        "{refused:?}"
    );
    machine.keys.stuck.store(i64::MAX, Ordering::SeqCst);
    machine.stremio.offline.store(false, Ordering::SeqCst);
    door.sign_in("ada@example.org");
    drop(door);

    drop(machine.start());

    assert_eq!(
        machine.held_key(CredentialKind::StremioAuthKey).as_deref(),
        Some(M_KEY)
    );
}

// --- A TV left, and the Data file (#601) ---

const HALF_HOUR: i64 = 30 * 60_000;

/// A TV with main in use, and its clock.
fn tv(machine: &Machine) -> (Door, Arc<FixtureClock>) {
    let clock = Arc::new(FixtureClock::new().at(AT).on_tv());
    let door = machine.start_on(clock.clone());
    door.choose(M, None);
    assert_eq!(door.open(), Some(id(M)));
    (door, clock)
}

/// The moment the fixture's TV clock reads at first.
const BOOTED: Moment = Moment {
    boot: 1,
    millis: 100_000,
};

fn refused_closed(door: &Door, file: &[u8]) {
    let refused = door.0.import_data(file, |_| Ok(())).map(|_| ());
    assert_eq!(refused, Err(DataFileError::NoProfileOpen));
}

#[test]
fn an_export_waiting_for_its_pins_when_the_half_hour_passes_writes_nothing() {
    let machine = source(false);
    let (door, clock) = tv(&machine);
    let mut session = door.0.begin_export().unwrap();
    door.0.left_screen();
    clock.tick(HALF_HOUR);
    let sent = machine.stremio.pins().len();

    // No tick has looked yet.
    let checked = door
        .0
        .check_export_pin(&mut session, id(A), Pin::new(A_PIN));

    assert_eq!(checked, Err(DataFileError::NoProfileOpen));
    assert_eq!(machine.stremio.pins().len(), sent);
    let written = door.0.export_data(Some(&session)).map(|_| ());
    assert_eq!(written, Err(DataFileError::NoProfileOpen));
    assert_eq!(door.open(), None);
}

#[test]
fn an_export_is_not_begun_or_written_past_the_half_hour() {
    for begin in [true, false] {
        let machine = source(false);
        let (door, clock) = tv(&machine);
        door.0.left_screen();
        clock.tick(HALF_HOUR);

        let refused = match begin {
            true => door.0.begin_export().map(|_| ()),
            false => door.0.export_data(None).map(|_| ()),
        };

        assert_eq!(refused, Err(DataFileError::NoProfileOpen), "{begin}");
    }
}

#[test]
fn an_import_past_the_half_hour_changes_nothing() {
    let file = all_given(false);
    for returned in [true, false] {
        let machine = same_account();
        let (door, clock) = tv(&machine);
        door.0.left_screen();
        clock.tick(HALF_HOUR);
        if returned {
            assert!(door.0.return_to_screen());
        }
        let before = (machine.data(M), machine.data(A), machine.data(B));

        refused_closed(&door, &file);

        assert_eq!((machine.data(M), machine.data(A), machine.data(B)), before);
        assert_eq!(machine.read_record().open, None);
    }
}

#[test]
fn a_short_return_leaves_the_export_and_the_import_as_they_were() {
    let file = all_given(false);
    let machine = same_account();
    let (door, clock) = tv(&machine);
    let session = door.0.begin_export().unwrap();
    door.0.left_screen();
    clock.tick(HALF_HOUR - 1);
    assert!(!door.0.return_to_screen());

    door.write(Some(&session));
    door.import(&file);
}

#[test]
fn a_remote_that_switches_the_profile_during_an_export_leaves_it_whole() {
    let machine = source(false);
    let (door, clock) = tv(&machine);
    let mut session = door.0.begin_export().unwrap();
    door.0.left_screen();
    clock.tick(HALF_HOUR - 1);

    door.0
        .dispatch_remote(
            action(json!({ "type": "choose_profile", "profile": B })),
            None,
        )
        .expect("taken");
    door.sync();
    door.0
        .check_export_pin(&mut session, id(A), Pin::new(A_PIN))
        .unwrap();
    let (file, _) = door.write(Some(&session));

    assert_eq!(named(&file), [M, A, B]);
    assert_eq!(door.open(), Some(id(B)));
}

#[test]
fn a_remote_that_switches_the_profile_takes_the_import_with_it() {
    let machine = same_account();
    let (door, clock) = tv(&machine);
    door.0.left_screen();
    clock.tick(HALF_HOUR - 1);
    door.0
        .dispatch_remote(
            action(json!({ "type": "choose_profile", "profile": B })),
            None,
        )
        .expect("taken");
    door.sync();
    let main = machine.data(M);
    // The Remote's asking began the half hour again.
    clock.tick(HALF_HOUR - 1);

    door.import(&format_one(None));

    assert_eq!(machine.data(B).language, "es");
    assert_eq!(machine.data(M), main);
}

#[test]
fn an_unfinished_import_and_the_moment_left_are_both_heeded_at_start() {
    for (quiet, open) in [(HALF_HOUR - 1, Some(id(M))), (HALF_HOUR, None)] {
        let machine = same_account();
        let mut record = machine.read_record();
        record.left_at = Some(BOOTED);
        record.importing = Some(ImportJournal {
            slots: vec![(CredentialKind::TmdbKey, false)],
            owner_known: true,
            committed: false,
        });
        record.owner_known = false;
        machine.record(&record);
        machine.key(CredentialKind::TmdbKey, TMDB);
        let clock = Arc::new(FixtureClock::new().at(AT).on_tv());
        clock.tick(quiet);

        let door = machine.start_on(clock);

        assert_eq!(door.open(), open, "{quiet}");
        let after = machine.read_record();
        assert_eq!(after.importing, None);
        assert!(after.owner_known);
        assert_eq!(after.left_at, Some(BOOTED));
        assert_eq!(machine.held_key(CredentialKind::TmdbKey), None);
    }
}

#[test]
fn the_moment_left_does_not_travel_in_the_file_nor_is_it_moved_by_one() {
    let elsewhere = source(false);
    let mut record = elsewhere.read_record();
    record.left_at = Some(Moment {
        boot: 7,
        millis: 987_654_321,
    });
    elsewhere.record(&record);
    let clock = Arc::new(FixtureClock::new().at(AT).on_tv());
    clock.set_since_boot(SinceBoot::At(Moment {
        boot: 7,
        millis: 987_654_322,
    }));
    let door = elsewhere.start_on(clock);
    assert_eq!(door.open(), Some(id(M)));
    let (file, _) = door.export_with_sign_in(&[(A, A_PIN)]);
    let text = String::from_utf8(file.clone()).unwrap();
    assert!(!text.contains("987654321") && !text.contains("leftAt") && !text.contains("left_at"));

    // Left with nothing drawn again since: this device's own moment stays.
    let machine = same_account();
    let (door, _) = tv(&machine);
    door.0.left_screen();
    assert_eq!(machine.read_record().left_at, Some(BOOTED));
    let copy = door.import_keeping(&format_one(None)).1;

    assert_eq!(machine.read_record().left_at, Some(BOOTED));
    assert!(!String::from_utf8(copy).unwrap().contains("left"));
}

#[test]
fn a_place_waiting_for_its_owner_is_not_closed_on_a_tv() {
    let machine = same_account();
    let (door, clock) = tv(&machine);
    door.import(&format_one(Some(M_NEW_KEY)));
    assert_eq!(machine.read_record().open, Some(ProfileId::pending()));
    door.0.left_screen();
    clock.tick(HALF_HOUR);

    door.0.return_to_screen();

    assert_eq!(machine.read_record().open, Some(ProfileId::pending()));
}

// --- A file waiting for its key to be identified ---

/// A key Stremio refuses: whose it was can never be learnt.
const DEAD_KEY: &str = "fixture-dead-key";

/// The account's machine, with another account's place on it too.
fn waiting_machine() -> Machine {
    let machine = same_account();
    machine.fill(O, "ja", "o-here", &[("tt0000021", 21.0, 1_000)]);
    machine
}

/// Offline, a format-1 file with a dead key taken over `machine`.
fn waiting(machine: &Machine, open: Option<&str>) -> Door {
    machine.stremio.offline.store(true, Ordering::SeqCst);
    let door = machine.start();
    if let Some(open) = open {
        door.choose(open, None);
    }
    door.import(&format_one(Some(DEAD_KEY)));
    door
}

fn online(machine: &Machine) {
    machine.stremio.offline.store(false, Ordering::SeqCst);
}

/// The waiting file went to the signed-out place and to no account.
fn set_aside(machine: &Machine) {
    let record = machine.read_record();
    assert!(!record.joining);
    assert_eq!(machine.data("pending").watch, []);
    assert_eq!(machine.data("pending").addons, Vec::<String>::new());
    let local = machine.data(LOCAL);
    assert_eq!(local.addons, ["org.example.old-file".to_owned()]);
    assert!(local.watch.contains(&("tt0000009".to_owned(), 900)));
}

#[test]
fn a_sign_out_keeps_a_waiting_file_from_every_account() {
    let machine = waiting_machine();
    let (main, other) = (machine.data(M), machine.data(O));
    let door = waiting(&machine, Some(M));

    door.take(json!({ "type": "sign_out_stremio" }));
    // Still in front, now in the signed-out place.
    assert_eq!(
        door.snapshot().addons[0].id.as_str(),
        "org.example.old-file"
    );
    online(&machine);
    door.sign_in("bob@example.org");

    assert_eq!(machine.data(O), other);
    assert_eq!(machine.data(M), main);
    set_aside(&machine);
}

#[test]
fn a_sign_in_to_another_account_keeps_a_waiting_file_from_it() {
    let machine = waiting_machine();
    let (main, other) = (machine.data(M), machine.data(O));
    let door = waiting(&machine, Some(M));
    online(&machine);

    door.sign_in("bob@example.org");

    assert_eq!(machine.data(O), other);
    assert_eq!(machine.data(M), main);
    set_aside(&machine);
}

#[test]
fn a_sign_in_to_the_account_it_waited_on_still_takes_it() {
    let machine = waiting_machine();
    let door = waiting(&machine, Some(M));
    online(&machine);

    door.sign_in("ada@example.org");

    assert_eq!(machine.data(M).addons, ["org.example.old-file".to_owned()]);
    assert_eq!(machine.data("pending").watch, []);
}

#[test]
fn a_sign_out_keeps_a_file_taken_on_a_new_machine_from_the_next_account() {
    let machine = Machine::new(false);
    let door = waiting(&machine, None);

    door.take(json!({ "type": "sign_out_stremio" }));
    online(&machine);
    door.sign_in("bob@example.org");

    assert_eq!(machine.data(O).addons, Vec::<String>::new());
    assert_eq!(machine.data(LOCAL), old());
}

#[test]
fn a_newer_file_with_the_sign_in_wins_over_a_waiting_one() {
    for newer in [all_given(false), without_main_key()] {
        let machine = same_account();
        let door = waiting(&machine, Some(M));
        let main = machine.data(M);

        door.import(&newer);
        online(&machine);
        door.sync();
        door.sign_in("ada@example.org");

        let brought = match json_of(&newer)["credentials"].get("stremioAuthKey") {
            Some(_) => held("pt", &["m-file"], &[("tt0000001", 100), ("tt0000011", 11)]),
            None => main,
        };
        assert_eq!(machine.data(M), brought);
        assert_eq!(machine.data(A).addons, ["org.example.a-file".to_owned()]);
        set_aside(&machine);
    }
}

#[test]
fn a_second_waiting_file_takes_the_place_of_the_first() {
    let machine = same_account();
    let door = waiting(&machine, Some(M));

    door.import(&format_one(Some("fixture-another-dead-key")));

    assert_eq!(
        machine.data("pending").watch,
        [("tt0000009".to_owned(), 900)]
    );
    assert_eq!(
        machine.data(LOCAL).addons,
        ["org.example.old-file".to_owned()]
    );
}

// --- What a signed-out Host leaves out ---

#[test]
fn signed_out_after_two_an_export_names_what_is_hidden() {
    let machine = signed_out();
    let door = machine.start();

    for signs_in in [true, false] {
        let (_, report) = match signs_in {
            true => door.export_with_sign_in(&[]),
            false => door.export(),
        };
        assert_eq!(report.left_out, ["", "Marina", "Kids"]);
        assert_eq!(report.sign_in_left_out, signs_in);
    }
}

// --- A key set after an import that could not be undone ---

/// An import over an old TMDB key that could not be put back.
fn tmdb_not_put_back() -> (Machine, Door) {
    let machine = same_account();
    machine.key(CredentialKind::TmdbKey, "fixture-tmdb-old");
    let door = chosen(&machine, false);
    machine.stremio.offline.store(true, Ordering::SeqCst);
    // One key set aside and the new one written, then nothing more.
    machine.keys.stuck.store(2, Ordering::SeqCst);
    fail_the_store(&machine);
    let refused = door
        .0
        .import_data(&all_given(false), |_| Ok(()))
        .unwrap_err();
    assert!(
        matches!(refused, DataFileError::CredentialNotRestored { .. }),
        "{refused:?}"
    );
    machine.keys.stuck.store(i64::MAX, Ordering::SeqCst);
    mend_the_store(&machine);
    (machine, door)
}

fn raw(machine: &Machine) -> rusqlite::Connection {
    rusqlite::Connection::open(machine.directory.path().join("host.db")).unwrap()
}

fn fail_the_store(machine: &Machine) {
    raw(machine)
        .execute_batch(
            "CREATE TRIGGER boom BEFORE INSERT ON title_links
             BEGIN SELECT RAISE(ABORT, 'boom'); END;
             CREATE TRIGGER bang BEFORE INSERT ON profile_addons
             BEGIN SELECT RAISE(ABORT, 'boom'); END",
        )
        .unwrap();
}

fn mend_the_store(machine: &Machine) {
    raw(machine)
        .execute_batch("DROP TRIGGER boom; DROP TRIGGER bang")
        .unwrap();
}

#[test]
fn a_tmdb_key_set_after_a_failed_import_is_not_overwritten_at_the_next_start() {
    let (machine, door) = tmdb_not_put_back();
    door.take(json!({ "type": "set_tmdb_key", "key": "fixture-tmdb-typed" }));
    drop(door);

    after_a_start(&machine);

    assert_eq!(
        machine.held_key(CredentialKind::TmdbKey).as_deref(),
        Some("fixture-tmdb-typed")
    );
    machine.no_backup_is_left();
}

// --- Guards ---

#[test]
fn a_key_half_moved_by_an_import_is_asked_about_to_nobody() {
    let machine = other_account();
    let door = chosen_of(&machine, O);
    machine.stremio.offline.store(true, Ordering::SeqCst);
    // Two set aside and all three moved, then nothing more.
    machine.keys.stuck.store(5, Ordering::SeqCst);
    fail_the_store(&machine);
    assert!(door.0.import_data(&all_given(false), |_| Ok(())).is_err());
    assert_eq!(
        machine.held_key(CredentialKind::StremioAuthKey).as_deref(),
        Some(M_KEY)
    );
    mend_the_store(&machine);
    machine.keys.stuck.store(i64::MAX, Ordering::SeqCst);
    online(&machine);

    door.0.pull_remote();
    door.sync();

    let record = machine.read_record();
    assert_eq!(record.account.as_deref(), Some(O));
    assert!(!record.owner_known);
}

#[test]
fn over_an_import_that_cannot_be_finished_another_is_refused() {
    let (machine, door) = left_unfinished();
    machine.keys.stuck.store(0, Ordering::SeqCst);
    let before = machine.everything();

    let refused = door
        .0
        .import_data(&format_one(None), |_| panic!("no copy"))
        .unwrap_err();

    assert!(
        matches!(refused, DataFileError::Store { .. }),
        "{refused:?}"
    );
    assert_eq!(machine.everything(), before);
}

#[test]
fn a_new_key_of_the_same_account_is_identified_before_anything_is_written() {
    let mut file = json_of(&all_given(false));
    file["credentials"]["stremioAuthKey"] = json!(M_NEW_KEY);
    let machine = same_account();
    let door = chosen(&machine, false);
    machine.stremio.offline.store(true, Ordering::SeqCst);

    door.import(&serde_json::to_vec(&file).unwrap());

    assert!(!machine.read_record().owner_known);
}

#[test]
fn addons_brought_by_a_file_are_not_read_over_at_the_profiles_first_opening() {
    let file = all_given(false);
    let machine = Machine::new(false);
    let door = machine.start();

    door.import(&file);

    assert_eq!(
        machine.read_record().addons_read,
        BTreeSet::from([id(M), id(A), id(B)])
    );
}

#[test]
fn what_addon_sync_last_saw_is_forgotten_for_a_profile_written() {
    let file = all_given(false);
    let machine = same_account();
    let synced = machine.store().for_profile(&id(A));
    synced
        .write_synced_addons(Some(&host_core::SyncedList {
            account: M.to_owned(),
            list: Vec::new(),
        }))
        .unwrap();
    let door = chosen(&machine, false);

    door.import(&file);

    assert_eq!(synced.read_synced_addons(), Ok(None));
}

#[test]
fn a_sign_out_while_a_pin_is_checked_ends_the_export() {
    let machine = source(false);
    let door = Arc::new(chosen(&machine, false));
    let mut session = door.0.begin_export().unwrap();
    let leaving = door.clone();
    *machine.stremio.meanwhile.lock().unwrap() = Some(Box::new(move || {
        leaving
            .0
            .dispatch(action(json!({ "type": "sign_out_stremio" })))
            .expect("signed out");
    }));

    let refused = door
        .0
        .check_export_pin(&mut session, id(A), Pin::new(A_PIN))
        .unwrap_err();

    assert!(
        matches!(
            refused,
            DataFileError::AccountChanged | DataFileError::NoProfileOpen
        ),
        "{refused:?}"
    );
}

// --- Smaller ones ---

#[test]
fn an_extra_whose_list_was_never_read_exports_a_file_that_is_taken() {
    let machine = source(false);
    machine
        .secrets
        .remove(CredentialKind::StremioAuthKey)
        .unwrap();
    machine.key(CredentialKind::ProfileAuthKey(id(B)), "fixture-b-key");
    let mut record = signed_record(three(false));
    record.list.clear();
    record.open = Some(id(B));
    machine.record(&record);
    machine.stremio.offline.store(true, Ordering::SeqCst);
    let door = machine.start();

    let (file, report) = door.export_with_sign_in(&[]);

    assert!(DataFile::parse(&file).is_ok());
    assert!(report.sign_in_left_out);
}

#[test]
fn a_dead_key_nobody_identified_is_not_called_a_network_failure() {
    let machine = Machine::new(false);
    let door = waiting(&machine, None);
    online(&machine);

    assert_eq!(
        door.0.begin_export().unwrap_err(),
        DataFileError::SignInAgain
    );
}

#[test]
fn putting_the_copy_back_counts_no_emptied_profile_as_hidden() {
    let machine = other_account();
    let door = chosen_of(&machine, O);
    let (_, copy) = door.import_keeping(&all_given(false));
    door.sync();
    door.choose(M, None);

    let imported = door.import(&copy);

    // The two places that held something; the three that did not are not.
    assert_eq!(imported.hidden, 2);
}

#[test]
fn addon_sync_is_not_turned_off_from_a_dialog_of_another_profile() {
    let machine = same_account();
    let door = chosen(&machine, false);

    let refused = door.0.dispatch(action(
        json!({ "type": "set_addon_sync", "enabled": false, "profile": A }),
    ));

    assert!(refused.is_err());
}

// --- An owner of one profile ---

/// Signed in, with the one profile there is and no PIN on it.
fn alone() -> Machine {
    let machine = Machine::new(false);
    machine.stremio.m.set_profiles(vec![FixtureProfile::new(M)]);
    machine.fill(M, "pt", "m-file", &[("tt0000001", 100.0, 3_000)]);
    machine.record(&signed_record(vec![listed(M, "", false)]));
    machine.key(CredentialKind::StremioAuthKey, M_KEY);
    machine
}

/// The same, its list never read.
fn never_listed(owner_known: bool) -> Machine {
    if !owner_known {
        // As an install signed in before there were profiles.
        let machine = Machine::new(false);
        machine.stremio.m.set_profiles(vec![FixtureProfile::new(M)]);
        machine.fill(LOCAL, "pt", "m-file", &[("tt0000001", 100.0, 3_000)]);
        machine.key(CredentialKind::StremioAuthKey, M_KEY);
        return machine;
    }
    let machine = alone();
    let mut record = machine.read_record();
    record.list.clear();
    record.addons_read.clear();
    machine.record(&record);
    machine
}

fn exports_as_before(machine: &Machine) {
    let door = machine.start();

    let (file, report) = door.export_with_sign_in(&[]);

    assert_eq!(credentials(&file), json!({ "stremioAuthKey": M_KEY }));
    assert_eq!(report, ExportReport::default());
    assert!(DataFile::parse(&file).is_ok());
    assert!(String::from_utf8(file)
        .unwrap()
        .contains("org.example.m-file"));
}

#[test]
fn one_profile_without_a_pin_exports_its_sign_in_offline() {
    let machine = alone();
    machine.stremio.offline.store(true, Ordering::SeqCst);
    exports_as_before(&machine);
}

#[test]
fn an_owner_whose_list_was_never_read_and_who_is_alone_exports_as_before() {
    for owner_known in [true, false] {
        for offline in [true, false] {
            let machine = never_listed(owner_known);
            machine.stremio.offline.store(offline, Ordering::SeqCst);
            machine.stremio.unlisted.store(true, Ordering::SeqCst);
            exports_as_before(&machine);
        }
    }
}

#[test]
fn with_no_list_and_a_sign_of_other_profiles_the_refusal_says_why() {
    for signs in [(|record: &mut ProfileRecord| {
        record.used_here.insert(id(A));
    }) as fn(&mut ProfileRecord)]
    {
        for (offline, expected) in [
            (true, DataFileError::NeedsInternet),
            (false, DataFileError::ListUnread),
        ] {
            let machine = never_listed(true);
            let mut record = machine.read_record();
            signs(&mut record);
            machine.record(&record);
            machine.stremio.offline.store(offline, Ordering::SeqCst);
            machine.stremio.unlisted.store(true, Ordering::SeqCst);
            let door = machine.start();

            assert_eq!(door.0.begin_export().unwrap_err(), expected);
        }
    }
}

#[test]
fn a_profile_never_used_here_is_not_asked_its_pin() {
    let machine = Machine::new(true);
    machine.fill(M, "pt", "m-file", &[]);
    let mut record = signed_record(three(true));
    record.used_here = [id(M)].into();
    record.addons_read = [id(M)].into();
    machine.record(&record);
    machine.key(CredentialKind::StremioAuthKey, M_KEY);
    let door = chosen(&machine, true);

    let session = door.0.begin_export().unwrap();
    let asked: Vec<ProfileId> = session.questions().iter().map(|one| one.id).collect();
    let (_, report) = door.export_with_sign_in(&[(M, M_PIN)]);

    assert_eq!(asked, [id(M)]);
    assert_eq!(report.left_out, Vec::<String>::new());
}

// --- What the sign-in that takes a waiting file sends the account ---

#[test]
fn a_waiting_file_removes_nothing_from_the_account_and_its_progress_stays_here() {
    let machine = same_account();
    let store = machine.store().for_profile(&id(M));
    let mut preferences = store.read_preferences().unwrap();
    preferences.set_addon_sync(true);
    store.write_preferences(&preferences).unwrap();
    let theirs = json!({
        "manifest": serde_json::to_value(addon("account-only").manifest()).unwrap(),
        "transportUrl": "https://account-only.example.org/manifest.json",
        "transportName": "",
        "flags": { "official": false, "protected": false },
    });
    machine.stremio.m.replace_addons(vec![theirs.clone()]);
    let door = waiting(&machine, Some(M));
    online(&machine);

    door.sign_in("ada@example.org");
    door.choose(M, None);

    assert_eq!(machine.stremio.m.stored_addons(), [theirs]);
    assert!(door.snapshot().addon_sync.choice_owed);
    assert!(machine
        .data(M)
        .watch
        .contains(&("tt0000009".to_owned(), 900)));
    assert!(machine
        .stremio
        .m
        .stored()
        .iter()
        .all(|item| item["_id"] != "tt0000009"));
}

#[test]
fn a_list_of_one_gone_stale_is_read_again_and_its_pins_asked() {
    let machine = alone();
    let door = chosen(&machine, false);
    // Since: main was given a PIN, and there is a second profile.
    machine.stremio.m.set_profiles(vec![
        FixtureProfile::new(M).pin(M_PIN),
        FixtureProfile::new(A),
    ]);

    let session = door.0.begin_export().unwrap();

    let asked: Vec<ProfileId> = session.questions().iter().map(|one| one.id).collect();
    assert_eq!(asked, [id(M)]);
}

#[test]
fn offline_only_a_list_of_one_without_a_pin_whose_owner_is_known_will_do() {
    for change in [
        (|record: &mut ProfileRecord| record.list[0].has_pin = true) as fn(&mut ProfileRecord),
        |record| record.owner_known = false,
    ] {
        let machine = alone();
        let mut record = machine.read_record();
        change(&mut record);
        machine.record(&record);
        machine.stremio.offline.store(true, Ordering::SeqCst);
        let door = machine.start();

        assert_eq!(
            door.0.begin_export().unwrap_err(),
            DataFileError::NeedsInternet
        );
    }
}

#[test]
fn main_is_asked_its_pin_though_never_used_here() {
    let machine = Machine::new(true);
    machine.fill(A, "pt", "a-file", &[]);
    let mut record = signed_record(three(true));
    record.used_here = [id(A)].into();
    record.addons_read = [id(A)].into();
    machine.record(&record);
    machine.key(CredentialKind::StremioAuthKey, M_KEY);
    let door = machine.start();
    door.choose(A, Some(A_PIN));

    let session = door.0.begin_export().unwrap();

    assert!(session.questions().iter().any(|one| one.main));
}

#[test]
fn with_no_list_a_refused_key_is_said_to_be() {
    let machine = never_listed(true);
    machine.stremio.m.killing_main_key();
    machine.stremio.unlisted.store(true, Ordering::SeqCst);
    let door = machine.start();

    assert_eq!(
        door.0.begin_export().unwrap_err(),
        DataFileError::SignInAgain
    );
}

#[test]
fn a_list_read_since_ends_an_export_begun_without_one() {
    let machine = never_listed(true);
    machine.stremio.unlisted.store(true, Ordering::SeqCst);
    let door = machine.start();
    let session = door.0.begin_export().unwrap();
    machine.stremio.unlisted.store(false, Ordering::SeqCst);
    door.0.begin_export().unwrap();

    assert_eq!(
        door.0.export_data(Some(&session)).unwrap_err(),
        DataFileError::AccountChanged
    );
}

#[test]
fn a_file_still_waiting_for_its_owner_is_a_sign_of_others() {
    let machine = never_listed(false);
    let mut record = machine.read_record();
    record.joining = true;
    machine.record(&record);
    machine.stremio.offline.store(true, Ordering::SeqCst);
    let door = machine.start();

    assert_eq!(
        door.0.begin_export().unwrap_err(),
        DataFileError::NeedsInternet
    );
}

#[test]
fn an_import_the_key_store_will_not_undo_is_a_sign_of_others() {
    let machine = never_listed(false);
    let mut record = machine.read_record();
    record.importing = Some(ImportJournal {
        slots: vec![(CredentialKind::TmdbKey, false)],
        owner_known: false,
        committed: false,
    });
    machine.record(&record);
    machine.key(CredentialKind::TmdbKey, TMDB);
    machine.keys.stuck.store(0, Ordering::SeqCst);
    machine.stremio.offline.store(true, Ordering::SeqCst);
    let door = machine.start();

    assert_eq!(
        door.0.begin_export().unwrap_err(),
        DataFileError::NeedsInternet
    );
}

#[test]
fn another_profiles_data_here_is_a_sign_of_others() {
    let machine = never_listed(true);
    machine.fill(A, "pt", "a-file", &[]);
    machine.stremio.offline.store(true, Ordering::SeqCst);
    let door = machine.start();

    assert_eq!(
        door.0.begin_export().unwrap_err(),
        DataFileError::NeedsInternet
    );
}

#[test]
fn a_sign_out_while_stremio_is_asked_ends_the_export() {
    let machine = alone();
    let door = Arc::new(chosen(&machine, false));
    machine.stremio.offline.store(true, Ordering::SeqCst);
    let leaving = door.clone();
    *machine.stremio.during_list.lock().unwrap() = Some(Box::new(move || {
        leaving
            .0
            .dispatch(action(json!({ "type": "sign_out_stremio" })))
            .expect("signed out");
    }));

    assert_eq!(
        door.0.begin_export().unwrap_err(),
        DataFileError::AccountChanged
    );
}
