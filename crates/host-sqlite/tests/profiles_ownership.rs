//! Whose data it is (#594, ADR-0063 §4), asked of the in-memory and the real
//! store: upgrade, sign-in, sign-out, restart and a crash between any two
//! writes. Only the account is a fake.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use host_core::{
    AccountUser, Action, ActionError, Addon, CachedTitle, CodeRead, CredentialKind, Device,
    DeviceId, FixtureClock, FixtureFetcher, FixturePlayer, FixtureProfile, FixtureProvider,
    FixtureStremio, Host, HostDoor, InMemoryAccountCopies, InMemorySecretStore, InMemoryStore,
    LibraryMeta, Observation, Preferences, ProfileAuthError, ProfileId, ProfileList, ProfileRecord,
    ProfileSession, Replacement, SecretBackend, SecretError, SecretStore, SignInCode, Store,
    StoreError, StremioApi, SyncError, SyncedList, TitleKey, TitleLink, VideoRef, WatchProgress,
    ACTION_VERSION,
};
use host_sqlite::SqliteStore;
use serde_json::{json, Value};

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const X: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const B: &str = "cccccccccccccccccccccccc";
const A_KEY: &str = "fixture-a-key";
const B_KEY: &str = "fixture-b-key";
const ADDON: &str = "https://series.example.org/manifest.json";
const ADDON_ID: &str = "org.example.series";
const AT: i64 = 1_600_000_000_000;

/// What A's and B's people watch, and what somebody signed out does.
const OF_A: &str = "tt0000001";
const OF_B: &str = "tt0000002";
const GUEST: &str = "tt0000003";

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

fn local() -> ProfileId {
    ProfileId::local()
}

fn action(body: Value) -> Action {
    Action::parse(&json!({ "version": ACTION_VERSION, "action": body }).to_string())
        .expect("an Action")
}

// --- The accounts ---

/// Two accounts behind one API: a key, or an e-mail, says whose it is.
struct Accounts {
    a: FixtureStremio,
    b: FixtureStremio,
    offline: AtomicBool,
    /// Whose code is approved.
    code_is_b: AtomicBool,
    no_list: AtomicBool,
    no_user: AtomicBool,
    /// Keys each write carried.
    written: Mutex<Vec<String>>,
    /// The key an approved code answers with, where not the account's.
    code_key: Mutex<Option<String>>,
    /// What happens while Stremio is next asked whose a key is.
    meanwhile: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Accounts {
    fn new(a_profiles: &[&str]) -> Self {
        let a = FixtureStremio::new()
            .with_account("ada@example.org", "secret", A_KEY)
            .with_profiles(
                a_profiles
                    .iter()
                    .map(|id| FixtureProfile::new(id))
                    .collect(),
            )
            .approving_on(1);
        let b = FixtureStremio::new()
            .with_account("bob@example.org", "secret", B_KEY)
            .with_profiles(vec![FixtureProfile::new(B)])
            .approving_on(1);
        Self {
            a,
            b,
            offline: AtomicBool::new(false),
            code_is_b: AtomicBool::new(false),
            no_list: AtomicBool::new(false),
            no_user: AtomicBool::new(false),
            written: Mutex::default(),
            code_key: Mutex::default(),
            meanwhile: Mutex::default(),
        }
    }

    fn offline(&self, offline: bool) {
        self.offline.store(offline, Ordering::SeqCst);
    }

    fn of(&self, key: &str) -> Result<&FixtureStremio, SyncError> {
        if self.offline.load(Ordering::SeqCst) {
            return Err(SyncError::Unreachable {
                detail: "offline".to_owned(),
            });
        }
        Ok(if key == B_KEY { &self.b } else { &self.a })
    }

    fn code(&self) -> &FixtureStremio {
        if self.code_is_b.load(Ordering::SeqCst) {
            &self.b
        } else {
            &self.a
        }
    }
}

impl StremioApi for Accounts {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.of("")?;
        if email.starts_with("bob") {
            self.b.login(email, password)
        } else {
            self.a.login(email, password)
        }
    }
    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        self.of(key)?.library(key, ids)
    }
    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.of(key)?.library_meta(key)
    }
    fn put_library(&self, key: &str, items: &[Value]) -> Result<(), SyncError> {
        self.written.lock().unwrap().push(key.to_owned());
        self.of(key)?.put_library(key, items)
    }
    fn create_code(&self) -> Result<SignInCode, SyncError> {
        self.of("")?;
        self.code().create_code()
    }
    fn read_code(&self, code: &str) -> Result<CodeRead, SyncError> {
        self.of("")?;
        match self.code_key.lock().unwrap().clone() {
            Some(key) => Ok(CodeRead::Approved(key)),
            None => self.code().read_code(code),
        }
    }
    fn user(&self, key: &str) -> Result<AccountUser, SyncError> {
        if self.no_user.load(Ordering::SeqCst) {
            return Err(SyncError::Refused {
                detail: "Session does not exist".to_owned(),
            });
        }
        let user = self.of(key)?.user(key);
        let meanwhile = self.meanwhile.lock().unwrap().take();
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        user
    }
    fn addon_collection(&self, key: &str) -> Result<Vec<Value>, SyncError> {
        self.of(key)?.addon_collection(key)
    }
    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.written.lock().unwrap().push(key.to_owned());
        self.of(key)?.set_addon_collection(key, entries)
    }
    fn profiles(&self, key: &str) -> Result<ProfileList, SyncError> {
        if self.no_list.load(Ordering::SeqCst) {
            return Err(SyncError::Malformed {
                detail: "an odd entry".to_owned(),
            });
        }
        self.of(key)?.profiles(key)
    }
    fn authenticate_profile(
        &self,
        main_key: &str,
        profile_id: ProfileId,
        pin: Option<&host_core::Pin>,
    ) -> Result<ProfileSession, ProfileAuthError> {
        self.a.authenticate_profile(main_key, profile_id, pin)
    }
}

// --- Stores that can die ---

/// What refuses while the Host goes on living.
#[derive(Default)]
struct Faults {
    /// No credential can be written.
    read_only_secrets: AtomicBool,
    /// This one cannot be taken out.
    stuck: Mutex<Option<CredentialKind>>,
    /// The profile record cannot be written; everything else can.
    no_record: AtomicBool,
    /// The local place cannot be given away.
    no_adoption: AtomicBool,
}

/// Writes left before the process dies; negative is dead.
#[derive(Clone)]
struct Life(Arc<AtomicI64>);

impl Life {
    fn long() -> Self {
        Self(Arc::new(AtomicI64::new(i64::MAX)))
    }

    fn spend(&self) -> bool {
        self.0.fetch_sub(1, Ordering::SeqCst) > 0
    }
}

struct Mortal {
    rest: Arc<dyn Store>,
    life: Life,
    faults: Arc<Faults>,
}

impl Mortal {
    fn write<T>(&self, act: impl FnOnce() -> Result<T, StoreError>) -> Result<T, StoreError> {
        if self.life.spend() {
            act()
        } else {
            Err(StoreError::write("the process died"))
        }
    }
}

impl Store for Mortal {
    fn for_profile(&self, profile: &ProfileId) -> Arc<dyn Store> {
        Arc::new(Self {
            rest: self.rest.for_profile(profile),
            life: self.life.clone(),
            faults: self.faults.clone(),
        })
    }
    fn read_profiles(&self) -> Result<ProfileRecord, StoreError> {
        self.rest.read_profiles()
    }
    fn write_profiles(&self, record: &ProfileRecord) -> Result<(), StoreError> {
        if self.faults.no_record.load(Ordering::SeqCst) {
            return Err(StoreError::write("the record is refused"));
        }
        self.write(|| self.rest.write_profiles(record))
    }
    fn adopt_local(&self, into: &ProfileId, record: &ProfileRecord) -> Result<(), StoreError> {
        if self.faults.no_adoption.load(Ordering::SeqCst) {
            return Err(StoreError::write("the adoption is refused"));
        }
        self.write(|| self.rest.adopt_local(into, record))
    }
    fn read_profile_ids(&self) -> Result<Vec<ProfileId>, StoreError> {
        self.rest.read_profile_ids()
    }
    fn read_all_watch_progress(&self) -> Result<Vec<(ProfileId, WatchProgress)>, StoreError> {
        self.rest.read_all_watch_progress()
    }
    fn read_preferences(&self) -> Result<Preferences, StoreError> {
        self.rest.read_preferences()
    }
    fn write_preferences(&self, preferences: &Preferences) -> Result<(), StoreError> {
        self.write(|| self.rest.write_preferences(preferences))
    }
    fn read_addons(&self) -> Result<Vec<Addon>, StoreError> {
        self.rest.read_addons()
    }
    fn write_addons(&self, addons: &[Addon]) -> Result<(), StoreError> {
        self.write(|| self.rest.write_addons(addons))
    }
    fn replace_owner_data(&self, replacement: &Replacement) -> Result<(), StoreError> {
        self.write(|| self.rest.replace_owner_data(replacement))
    }
    fn read_watch_progress(&self) -> Result<Vec<WatchProgress>, StoreError> {
        self.rest.read_watch_progress()
    }
    fn write_watch_progress(&self, progress: &WatchProgress) -> Result<(), StoreError> {
        self.write(|| self.rest.write_watch_progress(progress))
    }
    fn replace_watch_progress(
        &self,
        remove: &[VideoRef],
        write: &[WatchProgress],
    ) -> Result<(), StoreError> {
        self.write(|| self.rest.replace_watch_progress(remove, write))
    }
    fn read_titles(&self) -> Result<Vec<CachedTitle>, StoreError> {
        self.rest.read_titles()
    }
    fn write_title(&self, title: &CachedTitle) -> Result<(), StoreError> {
        self.rest.write_title(title)
    }
    fn remove_title(&self, key: &TitleKey) -> Result<(), StoreError> {
        self.rest.remove_title(key)
    }
    fn read_title_links(&self) -> Result<Vec<TitleLink>, StoreError> {
        self.rest.read_title_links()
    }
    fn write_title_link(&self, link: &TitleLink) -> Result<(), StoreError> {
        self.rest.write_title_link(link)
    }
    fn read_arm_misses(&self) -> Result<Vec<host_core::ArmMiss>, StoreError> {
        self.rest.read_arm_misses()
    }
    fn write_arm_miss(&self, miss: &host_core::ArmMiss) -> Result<(), StoreError> {
        self.rest.write_arm_miss(miss)
    }
    fn remove_arm_miss(&self, r#type: &str, source_id: &str) -> Result<(), StoreError> {
        self.rest.remove_arm_miss(r#type, source_id)
    }
    fn read_devices(&self) -> Result<Vec<Device>, StoreError> {
        self.rest.read_devices()
    }
    fn write_device(&self, device: &Device) -> Result<(), StoreError> {
        self.rest.write_device(device)
    }
    fn remove_device(&self, device: &DeviceId) -> Result<(), StoreError> {
        self.rest.remove_device(device)
    }
    fn read_synced_addons(&self) -> Result<Option<SyncedList>, StoreError> {
        self.rest.read_synced_addons()
    }
    fn write_synced_addons(&self, synced: Option<&SyncedList>) -> Result<(), StoreError> {
        self.write(|| self.rest.write_synced_addons(synced))
    }
}

struct Keys {
    rest: Arc<InMemorySecretStore>,
    life: Life,
    faults: Arc<Faults>,
}

impl SecretStore for Keys {
    fn backend(&self) -> SecretBackend {
        self.rest.backend()
    }
    fn write(&self, credential: CredentialKind, value: &str) -> Result<(), SecretError> {
        if !self.life.spend() || self.faults.read_only_secrets.load(Ordering::SeqCst) {
            return Err(SecretError::Write {
                detail: "the process died".to_owned(),
            });
        }
        self.rest.write(credential, value)
    }
    fn read(&self, credential: CredentialKind) -> Result<Option<String>, SecretError> {
        self.rest.read(credential)
    }
    fn remove(&self, credential: CredentialKind) -> Result<(), SecretError> {
        if !self.life.spend() || *self.faults.stuck.lock().unwrap() == Some(credential) {
            return Err(SecretError::Remove {
                detail: "the process died".to_owned(),
            });
        }
        self.rest.remove(credential)
    }
}

// --- The Host's world ---

#[derive(Clone, Copy)]
enum Kind {
    Memory,
    Sqlite,
}

struct World {
    store: Arc<dyn Store>,
    secrets: Arc<InMemorySecretStore>,
    stremio: Arc<Accounts>,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
    life: Life,
    faults: Arc<Faults>,
}

impl World {
    fn new(kind: Kind, a_profiles: &[&str]) -> Self {
        let store: Arc<dyn Store> = match kind {
            Kind::Memory => Arc::new(InMemoryStore::new()),
            Kind::Sqlite => Arc::new(SqliteStore::open_in_memory().expect("opens")),
        };
        Self {
            store,
            secrets: Arc::new(InMemorySecretStore::new()),
            stremio: Arc::new(Accounts::new(a_profiles)),
            player: Arc::new(FixturePlayer::new()),
            clock: Arc::new(FixtureClock::new().at(AT)),
            life: Life::long(),
            faults: Arc::default(),
        }
    }

    /// Start a Host over what the last one left. With two or more it asks who
    /// is watching; the answer here is whoever was in use.
    fn start(&self) -> Host {
        let before = self.store.read_profiles().unwrap();
        let mut host = self.start_asking();
        let after = self.store.read_profiles().unwrap();
        if after.open.is_none() {
            let used = before.used_here.iter().next().copied();
            let chosen = before.open.or(used).unwrap_or(id(A));
            enter(&mut host, chosen);
        }
        host
    }

    fn start_asking(&self) -> Host {
        Host::new(
            Arc::new(Mortal {
                rest: self.store.clone(),
                life: self.life.clone(),
                faults: self.faults.clone(),
            }),
            Arc::new(
                FixtureFetcher::new()
                    .serving(
                        "https://more.example.org/manifest.json",
                        r#"{"id":"org.example.more","name":"More","version":"1.0.0",
                    "resources":["meta"],"types":["movie"],"catalogs":[]}"#,
                    )
                    .serving(
                        ADDON,
                        r#"{"id":"org.example.series","name":"Series","version":"1.0.0",
                            "resources":["meta","stream"],"types":["movie"],"catalogs":[]}"#,
                    ),
            ),
            Arc::new(Keys {
                rest: self.secrets.clone(),
                life: self.life.clone(),
                faults: self.faults.clone(),
            }),
            Arc::new(FixtureProvider::new()),
            self.player.clone(),
            self.clock.clone(),
        )
        .expect("a Host starts")
        .with_stremio(self.stremio.clone())
        .with_account_copies(Arc::new(InMemoryAccountCopies::new()))
    }

    fn open(&self) -> ProfileId {
        self.store
            .read_profiles()
            .unwrap()
            .open
            .expect("one in use")
    }

    fn watched_in(&self, profile: ProfileId) -> Vec<String> {
        let mut ids: Vec<String> = self
            .store
            .for_profile(&profile)
            .read_watch_progress()
            .unwrap()
            .into_iter()
            .map(|entry| entry.video.id)
            .collect();
        ids.sort();
        ids
    }

    fn key(&self, kind: CredentialKind) -> Option<String> {
        self.secrets.read(kind).unwrap()
    }

    fn main_key(&self) -> Option<String> {
        self.key(CredentialKind::StremioAuthKey)
    }

    fn profile_key(&self, profile: &str) -> Option<String> {
        self.key(CredentialKind::ProfileAuthKey(id(profile)))
    }

    /// Nothing of A's or a guest's reached B's account.
    fn b_holds_only_bs(&self) {
        for item in self.stremio.b.stored() {
            assert_eq!(item["_id"], OF_B, "B was written something of another");
        }
        assert!(self.stremio.b.stored_addons().is_empty());
    }

    /// A's account never holds what a signed-out guest or B did.
    fn a_holds_only_as(&self) {
        for item in self
            .stremio
            .a
            .stored()
            .iter()
            .chain(&self.stremio.a.stored_of(id(X)))
        {
            assert_eq!(item["_id"], OF_A, "A was written something of another");
        }
    }
}

/// Choose a profile, none of these having a PIN.
fn enter(host: &mut Host, profile: ProfileId) {
    let chosen = action(json!({ "type": "choose_profile", "profile": profile.as_str() }));
    // Where a crash left the owner unsaid, the first press has it asked. What
    // cannot be chosen stays closed, for the test to see.
    if host.dispatch(chosen.clone()).is_err() {
        host.sync();
        let _ = host.dispatch(chosen);
    }
}

/// Answer "who is watching", where the Host asks.
fn choose(host: &mut Host, profile: ProfileId) {
    let snapshot = host.snapshot();
    if snapshot.open_profile.is_none() && snapshot.profiles.len() >= 2 {
        enter(host, profile);
        host.sync();
    }
}

trait Acts {
    fn act(&mut self, body: Value) -> Result<(), ActionError>;
    fn take(&mut self, body: Value);
    fn sign_in(&mut self, who: &str);
    fn sign_out(&mut self);
    fn watch(&mut self, world: &World, video: &str);
    fn shown(&self) -> String;
}

impl Acts for Host {
    fn act(&mut self, body: Value) -> Result<(), ActionError> {
        self.dispatch(action(body))?;
        self.sync();
        Ok(())
    }

    fn take(&mut self, body: Value) {
        self.act(body).expect("taken");
    }

    fn sign_in(&mut self, who: &str) {
        self.take(json!({ "type": "sign_in_stremio",
            "email": format!("{who}@example.org"), "password": "secret" }));
        choose(self, id(A));
    }

    fn sign_out(&mut self) {
        self.take(json!({ "type": "sign_out_stremio" }));
    }

    /// Play a film, stop it half way: Watch progress, and a push where owed.
    fn watch(&mut self, world: &World, video: &str) {
        self.take(json!({
            "type": "play_stream",
            "video": { "type": "movie", "id": video },
            "addon": ADDON_ID,
            "title": { "addon": null, "id": video, "type": "movie",
                       "name": video, "poster": null },
            "stream": { "name": "1080p",
                        "playback": { "kind": "direct", "url": "https://s.example.org/v.mkv" } },
        }));
        world
            .player
            .now_reporting(Observation::playing(600.0, 3600.0));
        world.clock.set(world.clock_now() + 10_000);
        self.sample();
        self.take(json!({ "type": "stop_playback" }));
    }

    fn shown(&self) -> String {
        serde_json::to_string(&self.snapshot()).unwrap()
    }
}

impl World {
    fn clock_now(&self) -> i64 {
        use host_core::Clock;
        self.clock.now_millis()
    }

    /// An install from before profiles, signed in with `key`, holding A's
    /// Watch progress and an Addon in the local place.
    fn upgraded(&self, key: &str) {
        let mut before = self.start();
        before.take(json!({ "type": "add_addon", "url": ADDON }));
        before.watch(self, OF_A);
        self.secrets
            .write(CredentialKind::StremioAuthKey, key)
            .unwrap();
    }

    /// The key entering A's extra profile gives.
    fn extra_key(&self) -> String {
        self.stremio
            .a
            .authenticate_profile(A_KEY, id(X), None)
            .expect("entering")
            .auth_key
    }
}

macro_rules! both {
    ($($name:ident),* $(,)?) => {
        mod memory {
            $(#[test] fn $name() { super::$name(super::Kind::Memory) })*
        }
        mod sqlite {
            $(#[test] fn $name() { super::$name(super::Kind::Sqlite) })*
        }
    };
}

both!(
    never_signed_in_keeps_one_local_place,
    the_first_sign_in_adopts_the_local_place,
    the_first_sign_in_to_several_profiles_adopts_it_too,
    an_offline_upgrade_shows_its_data_and_sends_nothing,
    the_first_read_gives_an_upgrades_data_to_the_signed_in_profile,
    an_upgrade_signed_in_to_an_extra_moves_its_key,
    signing_in_to_main_after_an_extra_keeps_both,
    an_upgrade_with_a_dead_key_stays_local_until_signed_in,
    a_sign_in_that_cannot_read_the_owner_keeps_nothing,
    a_sign_in_with_an_unreadable_list_still_completes,
    a_sign_in_by_code_reads_the_owner,
    signing_out_of_one_profile_keeps_the_data_in_use,
    signing_out_of_two_hides_everything,
    signing_out_of_two_is_refused_while_a_stream_is_live,
    a_guests_data_stays_local_and_comes_back,
    another_account_starts_empty_and_the_first_comes_back,
    signing_in_to_another_account_directly_mixes_nothing,
    another_account_drops_the_profile_keys,
    with_the_list_unread_nothing_of_the_first_reaches_the_second,
    a_profile_gone_from_the_list_is_hidden_not_erased,
    a_push_waiting_for_the_owner_is_dropped_offline_and_sent_after_sign_in,
    a_crash_during_the_first_read_loses_nothing,
    a_crash_during_a_sign_in_to_another_account_mixes_nothing,
    a_crash_during_a_sign_out_hides_or_keeps,
    a_crash_during_the_first_sign_in_loses_nothing,
    an_upgrades_first_push_learns_the_owner_and_is_sent,
    another_account_stops_the_stream_into_the_data_it_came_from,
    a_code_whose_owner_stremio_will_not_name_keeps_nothing,
    signing_out_again_while_signed_out_hides_nothing_more,
    another_accounts_data_file_never_uses_the_open_extras_key,
    a_secret_store_that_takes_no_writes_still_learns_the_owner,
    a_key_imported_after_an_unfinished_sign_out_is_kept,
    a_sign_out_that_could_not_be_finished_stays_signed_out_until_a_sign_in,
    with_the_owner_unknown_nothing_of_the_account_is_merged,
    with_the_owner_unknown_no_addon_list_is_written,
    an_extra_alone_on_record_is_still_hidden_by_signing_out,
    a_second_profile_used_here_is_still_hidden_by_signing_out,
    a_sign_in_that_cannot_be_recorded_keeps_no_key,
    a_sign_out_that_cannot_remove_a_key_keeps_them_all,
    a_code_approved_from_an_extra_keeps_mains_key,
    a_code_approved_from_an_extra_of_another_account_drops_mains_key,
    an_owner_answered_late_does_not_undo_an_import,
    another_accounts_unread_list_is_not_the_first_ones,
);

/// Row 1.
fn never_signed_in_keeps_one_local_place(kind: Kind) {
    let world = World::new(kind, &[A]);
    let mut host = world.start();
    host.watch(&world, OF_A);
    drop(host);
    let mut host = world.start();
    host.pull_remote();

    assert_eq!(world.open(), local());
    assert_eq!(world.watched_in(local()), [OF_A]);
    assert!(host.shown().contains(OF_A));
    assert_eq!(world.main_key(), None);
}

/// Row 8.
fn the_first_sign_in_adopts_the_local_place(kind: Kind) {
    let world = World::new(kind, &[A]);
    let mut host = world.start();
    host.take(json!({ "type": "add_addon", "url": ADDON }));
    host.watch(&world, OF_A);

    host.sign_in("ada");

    assert_eq!(world.open(), id(A));
    assert_eq!(world.watched_in(id(A)), [OF_A]);
    assert!(world.watched_in(local()).is_empty());
    assert_eq!(
        world.store.for_profile(&id(A)).read_addons().unwrap().len(),
        1
    );
    assert!(host.shown().contains(OF_A));
    assert!(host.shown().contains(ADDON_ID));
    assert_eq!(world.main_key().as_deref(), Some(A_KEY));
}

fn the_first_sign_in_to_several_profiles_adopts_it_too(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.watch(&world, OF_A);

    host.sign_in("ada");

    assert_eq!(world.open(), id(A));
    assert_eq!(world.watched_in(id(A)), [OF_A]);
    assert_eq!(world.store.read_profiles().unwrap().list.len(), 2);
}

/// Row 2.
fn an_offline_upgrade_shows_its_data_and_sends_nothing(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    world.upgraded(A_KEY);
    world.stremio.offline(true);

    let mut host = world.start();
    host.pull_remote();

    assert_eq!(world.open(), local());
    assert!(host.shown().contains(OF_A));
    assert!(host.snapshot().protection.stremio_held);
    host.watch(&world, OF_A);
    assert_eq!(world.watched_in(local()), [OF_A]);
    assert!(world.stremio.written.lock().unwrap().is_empty());

    // The same, later.
    world.stremio.offline(false);
    host.pull_remote();

    assert_eq!(world.open(), id(A));
    assert_eq!(world.watched_in(id(A)), [OF_A]);
}

/// Row 3.
fn the_first_read_gives_an_upgrades_data_to_the_signed_in_profile(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    world.upgraded(A_KEY);

    let mut host = world.start();
    host.pull_remote();

    assert_eq!(world.open(), id(A));
    assert_eq!(world.watched_in(id(A)), [OF_A]);
    assert!(world.watched_in(local()).is_empty());
    assert!(host.shown().contains(OF_A));
    let record = world.store.read_profiles().unwrap();
    assert!(record.owner_known && record.local_adopted);
    assert_eq!(record.account.as_deref(), Some(A));
    assert_eq!(world.main_key().as_deref(), Some(A_KEY));
}

/// Row 4.
fn an_upgrade_signed_in_to_an_extra_moves_its_key(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let extra = world.extra_key();
    world.upgraded(&extra);

    let mut host = world.start();
    host.pull_remote();

    assert_eq!(world.open(), id(X));
    assert_eq!(world.watched_in(id(X)), [OF_A]);
    assert_eq!(world.profile_key(X).as_deref(), Some(extra.as_str()));
    assert_eq!(world.main_key(), None);
    assert_eq!(
        world.store.read_profiles().unwrap().account.as_deref(),
        Some(A)
    );
    assert!(host.snapshot().protection.stremio_held);
    // Its pushes go with its own key.
    host.watch(&world, OF_A);
    assert_eq!(world.stremio.written.lock().unwrap().last(), Some(&extra));

    // And it starts again the same.
    drop(host);
    let host = world.start();
    assert!(host.snapshot().protection.stremio_held);
    assert!(host.shown().contains(OF_A));
}

/// Row 5.
fn signing_in_to_main_after_an_extra_keeps_both(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let extra = world.extra_key();
    world.upgraded(&extra);
    let mut host = world.start();
    host.pull_remote();

    host.sign_in("ada");

    assert_eq!(world.open(), id(A));
    assert_eq!(world.main_key().as_deref(), Some(A_KEY));
    assert_eq!(world.profile_key(X).as_deref(), Some(extra.as_str()));
    assert_eq!(world.watched_in(id(X)), [OF_A]);
    assert!(world.watched_in(id(A)).is_empty());
}

/// Row 6.
fn an_upgrade_with_a_dead_key_stays_local_until_signed_in(kind: Kind) {
    let world = World::new(kind, &[A]);
    world.upgraded("a-dead-key");

    let mut host = world.start();
    host.pull_remote();

    assert_eq!(world.open(), local());
    assert!(host.shown().contains(OF_A));
    assert!(world.stremio.written.lock().unwrap().is_empty());

    host.sign_in("ada");

    assert_eq!(world.watched_in(id(A)), [OF_A]);
}

/// Row 7.
fn a_sign_in_that_cannot_read_the_owner_keeps_nothing(kind: Kind) {
    let world = World::new(kind, &[A]);
    let mut host = world.start();
    host.watch(&world, OF_A);
    world.stremio.no_user.store(true, Ordering::SeqCst);

    let refused = host.act(json!({ "type": "sign_in_stremio",
        "email": "ada@example.org", "password": "secret" }));

    assert!(matches!(refused, Err(ActionError::Sync { .. })));
    assert_eq!(world.main_key(), None);
    assert!(!host.snapshot().protection.stremio_held);
    assert_eq!(world.open(), local());
    assert_eq!(world.watched_in(local()), [OF_A]);
}

fn a_sign_in_with_an_unreadable_list_still_completes(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.watch(&world, OF_A);
    world.stremio.no_list.store(true, Ordering::SeqCst);

    host.sign_in("ada");

    assert_eq!(world.open(), id(A));
    assert_eq!(world.watched_in(id(A)), [OF_A]);
    assert!(world.store.read_profiles().unwrap().list.is_empty());

    // Read at the next pull, without moving anything.
    world.stremio.no_list.store(false, Ordering::SeqCst);
    host.pull_remote();

    assert_eq!(world.store.read_profiles().unwrap().list.len(), 2);
    assert_eq!(world.open(), id(A));
}

fn a_sign_in_by_code_reads_the_owner(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.watch(&world, OF_A);

    host.take(json!({ "type": "start_stremio_code" }));
    world.clock.set(world.clock_now() + 5_000);
    host.sample();
    choose(&mut host, id(A));

    assert_eq!(world.open(), id(A));
    assert_eq!(world.watched_in(id(A)), [OF_A]);
    assert_eq!(world.main_key().as_deref(), Some(A_KEY));
}

/// Row 9.
fn signing_out_of_one_profile_keeps_the_data_in_use(kind: Kind) {
    let world = World::new(kind, &[A]);
    let mut host = world.start();
    host.sign_in("ada");
    host.watch(&world, OF_A);

    host.sign_out();

    assert_eq!(world.open(), id(A));
    assert!(host.shown().contains(OF_A));
    assert_eq!(world.main_key(), None);
    drop(host);
    let host = world.start();
    assert!(host.shown().contains(OF_A));
    assert!(!host.snapshot().protection.stremio_held);
}

/// Rows 10 and 11.
fn signing_out_of_two_hides_everything(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("ada");
    host.take(json!({ "type": "add_addon", "url": ADDON }));
    host.watch(&world, OF_A);
    world
        .secrets
        .write(CredentialKind::ProfileAuthKey(id(X)), "an-extra-key")
        .unwrap();

    host.sign_out();

    assert_eq!(world.open(), local());
    assert!(!host.shown().contains(OF_A));
    assert!(!host.shown().contains(ADDON_ID));
    assert_eq!((world.main_key(), world.profile_key(X)), (None, None));
    assert!(!host.snapshot().protection.stremio_held);
    assert_eq!(world.watched_in(id(A)), [OF_A]);

    drop(host);
    let mut host = world.start();
    host.pull_remote();
    assert_eq!(world.open(), local());
    assert!(!host.shown().contains(OF_A));
}

fn signing_out_of_two_is_refused_while_a_stream_is_live(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("ada");
    host.take(json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": OF_A }, "addon": ADDON_ID,
        "title": { "addon": null, "id": OF_A, "type": "movie", "name": OF_A, "poster": null },
        "stream": { "name": "1080p",
                    "playback": { "kind": "direct", "url": "https://s.example.org/v.mkv" } },
    }));

    let refused = host.act(json!({ "type": "sign_out_stremio" }));

    assert!(matches!(refused, Err(ActionError::SignOutWhilePlaying)));
    assert_eq!(world.main_key().as_deref(), Some(A_KEY));
    assert_eq!(world.open(), id(A));
}

/// Row 12.
fn a_guests_data_stays_local_and_comes_back(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("ada");
    host.watch(&world, OF_A);
    host.sign_out();
    host.watch(&world, GUEST);

    host.sign_in("ada");
    host.pull_remote();

    assert_eq!(world.watched_in(id(A)), [OF_A]);
    assert_eq!(world.watched_in(local()), [GUEST]);
    assert!(!host.shown().contains(GUEST));
    world.a_holds_only_as();

    host.sign_out();

    assert!(host.shown().contains(GUEST));
    assert!(!host.shown().contains(OF_A));
}

/// Row 13.
fn another_account_starts_empty_and_the_first_comes_back(kind: Kind) {
    for a_profiles in [&[A][..], &[A, X][..]] {
        let world = World::new(kind, a_profiles);
        let mut host = world.start();
        host.sign_in("ada");
        host.take(json!({ "type": "add_addon", "url": ADDON }));
        host.watch(&world, OF_A);
        host.sign_out();

        host.sign_in("bob");

        assert_eq!(world.open(), id(B));
        assert!(!host.shown().contains(OF_A));
        assert!(!host.shown().contains(ADDON_ID));
        host.watch(&world, OF_B);
        host.pull_remote();
        world.b_holds_only_bs();
        world.a_holds_only_as();

        host.sign_out();
        host.sign_in("ada");

        assert_eq!(world.open(), id(A));
        assert!(host.shown().contains(OF_A));
        assert!(!host.shown().contains(OF_B));
        assert_eq!(world.watched_in(id(B)), [OF_B]);
    }
}

/// Row 14.
fn signing_in_to_another_account_directly_mixes_nothing(kind: Kind) {
    let world = World::new(kind, &[A]);
    let mut host = world.start();
    host.sign_in("ada");
    host.watch(&world, OF_A);

    host.sign_in("bob");
    host.pull_remote();

    assert!(!host.shown().contains(OF_A));
    host.watch(&world, OF_B);
    world.b_holds_only_bs();
    assert_eq!(world.watched_in(id(A)), [OF_A]);
    assert_eq!(world.watched_in(id(B)), [OF_B]);
}

fn another_account_drops_the_profile_keys(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("ada");
    let mut record = world.store.read_profiles().unwrap();
    record.used_here.insert(id(X));
    world.store.write_profiles(&record).unwrap();
    drop(host);
    world
        .secrets
        .write(CredentialKind::ProfileAuthKey(id(X)), "an-extra-key")
        .unwrap();
    host = world.start();

    host.sign_in("bob");

    assert_eq!(world.profile_key(X), None);
    assert_eq!(world.main_key().as_deref(), Some(B_KEY));
}

/// Row 17.
fn with_the_list_unread_nothing_of_the_first_reaches_the_second(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    world.stremio.no_list.store(true, Ordering::SeqCst);
    let mut host = world.start();
    host.sign_in("ada");
    host.take(json!({ "type": "add_addon", "url": ADDON }));
    host.watch(&world, OF_A);

    host.sign_in("bob");
    host.pull_remote();
    host.watch(&world, OF_B);
    host.take(json!({ "type": "set_addon_sync", "enabled": true }));

    world.b_holds_only_bs();
    assert!(!host.shown().contains(OF_A));
    assert_eq!(world.watched_in(id(A)), [OF_A]);
}

/// Row 15.
fn a_profile_gone_from_the_list_is_hidden_not_erased(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let extra = world.extra_key();
    world.upgraded(&extra);
    let mut host = world.start();
    host.pull_remote();
    world.stremio.a.set_profiles(vec![FixtureProfile::new(A)]);

    host.sign_in("ada");

    assert_eq!(world.store.read_profiles().unwrap().list.len(), 1);
    assert_eq!(world.watched_in(id(X)), [OF_A]);
    assert!(!host.shown().contains(OF_A));
}

/// Row 18.
fn a_push_waiting_for_the_owner_is_dropped_offline_and_sent_after_sign_in(kind: Kind) {
    let world = World::new(kind, &[A]);
    world.upgraded(A_KEY);
    world.stremio.no_user.store(true, Ordering::SeqCst);
    let mut host = world.start();

    host.watch(&world, OF_A);
    host.take(json!({ "type": "set_addon_sync", "enabled": true }));
    let saved = host.act(json!({ "type": "save_to_library", "title": {
        "addon": null, "id": OF_A, "type": "movie", "name": "A Film", "poster": null }}));

    assert!(matches!(saved, Err(ActionError::Library { .. })));
    assert!(world.stremio.written.lock().unwrap().is_empty());
    assert_eq!(world.watched_in(local()), [OF_A]);

    world.stremio.no_user.store(false, Ordering::SeqCst);
    host.sign_in("ada");
    host.watch(&world, OF_A);

    assert!(world.stremio.a.stored().iter().any(|it| it["_id"] == OF_A));
}

// --- Row 16: a crash between any two writes ---

/// Run `setup`, then `step` with `n` writes left, for every `n` until `step`
/// finishes alive; then restart, offline and online, and check.
fn crashing(
    kind: Kind,
    setup: impl Fn(&World),
    step: impl Fn(&mut Host),
    check: impl Fn(&World, &mut Host, bool),
) {
    for writes in 0.. {
        let world = World::new(kind, &[A, X]);
        setup(&world);
        let mut host = world.start();
        world.life.0.store(writes, Ordering::SeqCst);
        step(&mut host);
        let survived = world.life.0.load(Ordering::SeqCst) > 0;
        drop(host);
        world.life.0.store(i64::MAX, Ordering::SeqCst);

        world.stremio.offline(true);
        let mut host = world.start();
        host.pull_remote();
        check(&world, &mut host, false);
        world.stremio.offline(false);
        host.pull_remote();
        check(&world, &mut host, true);
        if survived {
            break;
        }
    }
}

/// Every Video is in some place, none lost.
fn kept(world: &World, video: &str) {
    assert!(
        [local(), id(A), id(X), id(B)]
            .into_iter()
            .any(|place| world.watched_in(place).iter().any(|held| held == video)),
        "{video} was lost"
    );
}

fn a_crash_during_the_first_read_loses_nothing(kind: Kind) {
    for extra in [false, true] {
        let key = std::cell::RefCell::new(String::new());
        crashing(
            kind,
            |world| {
                *key.borrow_mut() = if extra {
                    world.extra_key()
                } else {
                    A_KEY.to_owned()
                };
                world.upgraded(&key.borrow());
            },
            |host| {
                host.pull_remote();
            },
            |world, host, online| {
                kept(world, OF_A);
                assert!(host.shown().contains(OF_A), "the data went out of sight");
                assert!(
                    host.snapshot().protection.stremio_held,
                    "the sign-in was lost"
                );
                let owner = world.store.read_profiles().unwrap();
                assert!(owner.owner_known || !online, "the owner was never learned");
                if owner.owner_known {
                    let held = if extra {
                        world.profile_key(X)
                    } else {
                        world.main_key()
                    };
                    assert_eq!(held.as_deref(), Some(key.borrow().as_str()));
                    assert_eq!(world.main_key().is_some(), !extra);
                }
            },
        );
    }
}

fn a_crash_during_a_sign_in_to_another_account_mixes_nothing(kind: Kind) {
    crashing(
        kind,
        |world| {
            let mut host = world.start();
            host.sign_in("ada");
            host.watch(world, OF_A);
        },
        |host| {
            let _ = host.act(json!({ "type": "sign_in_stremio",
                "email": "bob@example.org", "password": "secret" }));
        },
        |world, host, _| {
            world.b_holds_only_bs();
            world.a_holds_only_as();
            assert_eq!(world.watched_in(id(A)), [OF_A]);
            assert!(!world.watched_in(id(B)).iter().any(|it| it == OF_A));
            // Where the Host is on B, nothing of A's is in front.
            if world.main_key().as_deref() == Some(B_KEY)
                && world.store.read_profiles().unwrap().owner_known
            {
                assert!(!host.shown().contains(OF_A));
                host.watch(world, OF_B);
                world.b_holds_only_bs();
                assert_eq!(world.watched_in(id(A)), [OF_A]);
            }
        },
    );
}

fn a_crash_during_a_sign_out_hides_or_keeps(kind: Kind) {
    crashing(
        kind,
        |world| {
            let mut host = world.start();
            host.sign_in("ada");
            host.watch(world, OF_A);
            world
                .secrets
                .write(CredentialKind::ProfileAuthKey(id(X)), "an-extra-key")
                .unwrap();
        },
        |host| {
            let _ = host.act(json!({ "type": "sign_out_stremio" }));
        },
        |world, host, _| {
            kept(world, OF_A);
            // Either the sign-out did not happen, or it is finished.
            if host.snapshot().protection.stremio_held {
                assert_eq!(world.main_key().as_deref(), Some(A_KEY), "half signed out");
                assert_eq!(world.open(), id(A));
            } else {
                assert_eq!((world.main_key(), world.profile_key(X)), (None, None));
                assert!(!host.shown().contains(OF_A), "shown signed out");
            }
        },
    );
}

fn a_crash_during_the_first_sign_in_loses_nothing(kind: Kind) {
    crashing(
        kind,
        |world| {
            let mut host = world.start();
            host.watch(world, OF_A);
        },
        |host| {
            let _ = host.act(json!({ "type": "sign_in_stremio",
                "email": "ada@example.org", "password": "secret" }));
        },
        |world, host, _| {
            kept(world, OF_A);
            assert!(host.shown().contains(OF_A), "the data went out of sight");
            if world.store.read_profiles().unwrap().owner_known {
                assert_eq!(world.watched_in(id(A)), [OF_A]);
                assert_eq!(world.main_key().as_deref(), Some(A_KEY));
            }
        },
    );
}

fn an_upgrades_first_push_learns_the_owner_and_is_sent(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    world.upgraded(A_KEY);
    let mut host = world.start();

    host.watch(&world, OF_A);

    assert_eq!(world.open(), id(A));
    assert_eq!(world.watched_in(id(A)), [OF_A]);
    assert!(world.stremio.a.stored().iter().any(|it| it["_id"] == OF_A));
}

fn another_account_stops_the_stream_into_the_data_it_came_from(kind: Kind) {
    let world = World::new(kind, &[A]);
    let mut host = world.start();
    host.sign_in("ada");
    host.take(json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": OF_A }, "addon": ADDON_ID,
        "title": { "addon": null, "id": OF_A, "type": "movie", "name": OF_A, "poster": null },
        "stream": { "name": "1080p",
                    "playback": { "kind": "direct", "url": "https://s.example.org/v.mkv" } },
    }));
    world
        .player
        .now_reporting(Observation::playing(900.0, 3600.0));
    host.sample();

    host.sign_in("bob");
    host.sample();
    host.pull_remote();

    assert!(host.snapshot().playback.now_playing.is_none());
    assert_eq!(world.watched_in(id(A)), [OF_A]);
    assert!(world.watched_in(id(B)).is_empty());
    world.b_holds_only_bs();
}

fn a_code_whose_owner_stremio_will_not_name_keeps_nothing(kind: Kind) {
    let world = World::new(kind, &[A]);
    let mut host = world.start();
    world.stremio.no_user.store(true, Ordering::SeqCst);

    host.take(json!({ "type": "start_stremio_code" }));
    world.clock.set(world.clock_now() + 5_000);
    host.sample();

    assert_eq!(world.main_key(), None);
    assert!(!host.snapshot().protection.stremio_held);
}

fn signing_out_again_while_signed_out_hides_nothing_more(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("ada");
    host.sign_out();
    host.take(json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": GUEST }, "addon": ADDON_ID,
        "title": { "addon": null, "id": GUEST, "type": "movie", "name": GUEST, "poster": null },
        "stream": { "name": "1080p",
                    "playback": { "kind": "direct", "url": "https://s.example.org/v.mkv" } },
    }));

    host.sign_out();

    assert!(host.snapshot().playback.now_playing.is_some());
}

/// A Data file with a sign-in, as an older version wrote it.
fn old_file(host: &Host, key: &str) -> Vec<u8> {
    let (file, _) = host.export_data(None).expect("a Data file");
    let mut file: Value = serde_json::from_slice(file.as_bytes()).unwrap();
    file["format"] = json!(1);
    file["credentials"] = json!({ "stremioAuthKey": key });
    serde_json::to_vec(&file).unwrap()
}

fn another_accounts_data_file_never_uses_the_open_extras_key(kind: Kind) {
    let other = World::new(kind, &[A]);
    let mut theirs = other.start();
    theirs.sign_in("bob");
    let file = old_file(&theirs, B_KEY);

    let world = World::new(kind, &[A, X]);
    let extra = world.extra_key();
    world.upgraded(&extra);
    let mut host = world.start();
    host.pull_remote();

    host.import_data(&file, |_| Ok(())).expect("imported");
    assert!(!world.store.read_profiles().unwrap().owner_known);
    host.sync();
    host.pull_remote();

    assert_eq!(world.open(), id(B));
    assert_eq!(world.profile_key(X), None);
    assert_eq!(world.main_key().as_deref(), Some(B_KEY));
    world.b_holds_only_bs();
    assert_eq!(world.watched_in(id(X)), [OF_A]);
}

/// The extra profile of a Host signed in to it, with `list` readable or not.
fn on_the_extra(kind: Kind, listed: bool) -> (World, Host) {
    let world = World::new(kind, &[A, X]);
    let extra = world.extra_key();
    world.upgraded(&extra);
    world.stremio.no_list.store(!listed, Ordering::SeqCst);
    let mut host = world.start();
    host.pull_remote();
    (world, host)
}

/// A position the account holds, newer than the Host's.
fn newer_on_the_account() -> Value {
    json!({"_id": OF_A, "name": OF_A, "type": "movie", "removed": false, "temp": false,
           "_mtime": "2030-01-01T00:00:00.000Z",
           "state": {"video_id": OF_A, "timeOffset": 1_800_000, "duration": 3_600_000}})
}

fn a_secret_store_that_takes_no_writes_still_learns_the_owner(kind: Kind) {
    let world = World::new(kind, &[A]);
    world.upgraded(A_KEY);
    world.faults.read_only_secrets.store(true, Ordering::SeqCst);
    let mut host = world.start();

    host.watch(&world, OF_A);

    assert_eq!(world.open(), id(A));
    assert!(world.stremio.a.stored().iter().any(|it| it["_id"] == OF_A));
}

fn a_sign_out_that_could_not_be_finished_stays_signed_out_until_a_sign_in(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("ada");
    drop(host);
    let mut record = world.store.read_profiles().unwrap();
    record.signing_out = true;
    world.store.write_profiles(&record).unwrap();
    *world.faults.stuck.lock().unwrap() = Some(CredentialKind::StremioAuthKey);

    host = world.start();

    assert!(!host.snapshot().protection.stremio_held);

    host.sign_in("ada");
    drop(host);
    let host = world.start();

    assert!(host.snapshot().protection.stremio_held);
    assert_eq!(world.main_key().as_deref(), Some(A_KEY));
}

fn with_the_owner_unknown_nothing_of_the_account_is_merged(kind: Kind) {
    let world = World::new(kind, &[A]);
    world.upgraded(A_KEY);
    let before = world.store.for_profile(&local()).read_watch_progress();
    world
        .stremio
        .a
        .replace_library(vec![newer_on_the_account()]);
    world.stremio.no_user.store(true, Ordering::SeqCst);
    let mut host = world.start();

    host.pull_remote();

    assert_eq!(
        world.store.for_profile(&local()).read_watch_progress(),
        before
    );
}

fn with_the_owner_unknown_no_addon_list_is_written(kind: Kind) {
    let world = World::new(kind, &[A]);
    let listed = json!({
        "manifest": {"id": ADDON_ID, "name": "Series", "version": "1.0.0",
                     "resources": ["meta"], "types": ["movie"], "catalogs": []},
        "transportUrl": ADDON, "transportName": "",
        "flags": {"official": false, "protected": false}});
    world.stremio.a.replace_addons(vec![listed]);
    let mut host = world.start();
    host.take(json!({ "type": "add_addon", "url": ADDON }));
    host.sign_in("ada");
    host.take(json!({ "type": "set_addon_sync", "enabled": true }));
    host.take(json!({ "type": "choose_addon_sync", "choice": "join", "shown": [] }));
    assert!(
        host.snapshot().addon_sync.last_synced.is_some(),
        "not in step"
    );
    drop(host);
    // As a crash leaves it, and a record that cannot be written again.
    let mut record = world.store.read_profiles().unwrap();
    record.owner_known = false;
    world.store.write_profiles(&record).unwrap();
    world.faults.no_record.store(true, Ordering::SeqCst);
    world.stremio.written.lock().unwrap().clear();
    let mut host = world.start();

    host.take(json!({ "type": "add_addon", "url": "https://more.example.org/manifest.json" }));

    assert!(world.stremio.written.lock().unwrap().is_empty());
}

fn an_extra_alone_on_record_is_still_hidden_by_signing_out(kind: Kind) {
    let (world, mut host) = on_the_extra(kind, false);

    host.sign_out();

    assert_eq!(world.open(), local());
    assert!(!host.shown().contains(OF_A));
}

fn a_second_profile_used_here_is_still_hidden_by_signing_out(kind: Kind) {
    let (world, mut host) = on_the_extra(kind, true);
    world.stremio.a.set_profiles(vec![FixtureProfile::new(A)]);
    host.sign_in("ada");

    host.sign_out();

    assert_eq!(world.open(), local());
}

fn a_sign_in_that_cannot_be_recorded_keeps_no_key(kind: Kind) {
    let world = World::new(kind, &[A]);
    let mut host = world.start();
    host.watch(&world, OF_A);
    world.faults.no_adoption.store(true, Ordering::SeqCst);

    let refused = host.act(json!({ "type": "sign_in_stremio",
        "email": "ada@example.org", "password": "secret" }));

    assert!(matches!(refused, Err(ActionError::Store { .. })));
    assert_eq!(world.main_key(), None);
    assert_eq!(world.watched_in(local()), [OF_A]);
}

fn a_sign_out_that_cannot_remove_a_key_keeps_them_all(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("ada");
    host.watch(&world, OF_A);
    let slot = CredentialKind::ProfileAuthKey(id(X));
    world.secrets.write(slot, "an-extra-key").unwrap();
    *world.faults.stuck.lock().unwrap() = Some(slot);

    let refused = host.act(json!({ "type": "sign_out_stremio" }));

    assert!(matches!(refused, Err(ActionError::Secret { .. })));
    assert_eq!(world.main_key().as_deref(), Some(A_KEY));
    assert!(host.shown().contains(OF_A));
    drop(host);
    assert!(world.start().snapshot().protection.stremio_held);
}

fn approve_as(world: &World, host: &mut Host, key: String) {
    *world.stremio.code_key.lock().unwrap() = Some(key);
    host.take(json!({ "type": "start_stremio_code" }));
    world.clock.set(world.clock_now() + 5_000);
    host.sample();
    choose(host, id(X));
}

fn a_code_approved_from_an_extra_keeps_mains_key(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("ada");

    let extra = world.extra_key();
    approve_as(&world, &mut host, extra.clone());

    assert_eq!(world.open(), id(X));
    assert_eq!(world.main_key().as_deref(), Some(A_KEY));
    assert_eq!(world.profile_key(X), Some(extra));
}

fn a_code_approved_from_an_extra_of_another_account_drops_mains_key(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("bob");

    let extra = world.extra_key();
    approve_as(&world, &mut host, extra);

    assert_eq!(world.open(), id(X));
    assert_eq!(world.main_key(), None);
}

fn an_owner_answered_late_does_not_undo_an_import(kind: Kind) {
    let other = World::new(kind, &[A]);
    let mut theirs = other.start();
    theirs.sign_in("bob");
    let file = old_file(&theirs, B_KEY);
    let world = World::new(kind, &[A]);
    world.upgraded(A_KEY);
    let door = Arc::new(HostDoor::new(world.start()));
    let importing = Arc::clone(&door);
    *world.stremio.meanwhile.lock().unwrap() = Some(Box::new(move || {
        importing.import_data(&file, |_| Ok(())).expect("imported");
    }));

    door.pull_remote();

    assert_eq!(world.main_key().as_deref(), Some(B_KEY));
    assert_eq!(world.open(), id(B));
}

fn another_accounts_unread_list_is_not_the_first_ones(kind: Kind) {
    let world = World::new(kind, &[A, X]);
    let mut host = world.start();
    host.sign_in("ada");
    world.stremio.no_list.store(true, Ordering::SeqCst);

    host.sign_in("bob");

    assert!(world.store.read_profiles().unwrap().list.is_empty());
}

fn a_key_imported_after_an_unfinished_sign_out_is_kept(kind: Kind) {
    let world = World::new(kind, &[A]);
    let mut host = world.start();
    host.sign_in("ada");
    let file = old_file(&host, A_KEY);
    drop(host);
    let mut record = world.store.read_profiles().unwrap();
    record.signing_out = true;
    record.owner_known = false;
    world.store.write_profiles(&record).unwrap();
    *world.faults.stuck.lock().unwrap() = Some(CredentialKind::StremioAuthKey);
    let door = HostDoor::new(world.start());

    door.import_data(&file, |_| Ok(())).expect("imported");
    drop(door);
    *world.faults.stuck.lock().unwrap() = None;

    assert!(world.start().snapshot().protection.stremio_held);
}
