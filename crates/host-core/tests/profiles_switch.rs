//! Choosing and switching profiles, with the PIN (#596, ADR-0063 §2). Only the
//! account is a fake; [`Gated`] is it with one call held open.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{current, ThreadId};
use std::time::Duration;

use host_core::{
    AccountProfile, AccountUser, Action, ActionError, Addon, ClientFrame, CodeRead, CredentialKind,
    FixtureClock, FixtureFetcher, FixturePlayer, FixtureProfile, FixtureProvider, FixtureStremio,
    Host, HostDoor, InMemoryAccountCopies, InMemorySecretStore, InMemoryStore, LanguageList,
    LibraryMeta, Manifest, ManifestUrl, Observation, Pin, PlaybackState, Preferences,
    ProfileAuthError, ProfileId, ProfileList, ProfileRecord, ProfileSession, Response, SecretStore,
    SignInCode, Snapshot, Store, StremioApi, SyncError, TitleCard, TitleStub, VideoRef,
    WatchProgress, ACTION_VERSION,
};
use serde_json::{json, Value};

const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const OPEN: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const LOCKED: &str = "cccccccccccccccccccccccc";
const MAIN_KEY: &str = "fixture-main-key";
const PIN: &str = "7391";
const WRONG: &str = "8264";
const AT: i64 = 1_600_000_000_000;
const WAIT: Duration = Duration::from_secs(10);

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

fn action(body: Value) -> Action {
    Action::parse(&json!({ "version": ACTION_VERSION, "action": body }).to_string())
        .expect("an Action")
}

fn choose(profile: &str) -> Value {
    json!({ "type": "choose_profile", "profile": profile })
}

fn choose_with(profile: &str, pin: &str) -> Value {
    json!({ "type": "choose_profile", "profile": profile, "pin": pin })
}

fn play() -> Value {
    json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": "tt0000009" },
        "addon": "org.example.hidden",
        "title": { "addon": null, "id": "tt0000009", "type": "movie",
                   "name": "A Film", "poster": null },
        "stream": { "name": null, "description": null, "filename": null, "bingeGroup": null,
                    "playback": { "kind": "direct", "url": "https://stream.example.org/a.mkv" } },
    })
}

fn listed(raw: &str, has_pin: bool) -> AccountProfile {
    AccountProfile {
        id: id(raw),
        name: format!("Invented {}", &raw[..1]),
        has_pin,
        can_manage_addons: true,
        main: raw == MAIN,
        picture: None,
    }
}

fn three() -> Vec<AccountProfile> {
    vec![
        listed(MAIN, false),
        listed(OPEN, false),
        listed(LOCKED, true),
    ]
}

fn fixture_profiles() -> Vec<FixtureProfile> {
    vec![
        FixtureProfile::new(MAIN),
        FixtureProfile::new(OPEN),
        FixtureProfile::new(LOCKED).pin(PIN),
    ]
}

fn record() -> ProfileRecord {
    ProfileRecord {
        account: Some(MAIN.to_owned()),
        owner_known: true,
        local_adopted: true,
        list: three(),
        open: Some(id(MAIN)),
        used_here: [id(MAIN)].into(),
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

fn watched(video: &str) -> WatchProgress {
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
    let mut entry = WatchProgress::starting(video, stub, Some(600.0), AT);
    entry.duration = Some(3600.0);
    entry
}

/// Each profile has its own language, Addon and watched Video.
fn fill(store: &dyn Store, language: &str, name: &str, video: &str) {
    let mut preferences = Preferences::new();
    preferences.set_subtitle_languages(LanguageList::parse(&[language]).unwrap());
    store.write_preferences(&preferences).unwrap();
    store.write_addons(&[addon(name)]).unwrap();
    store.write_watch_progress(&watched(video)).unwrap();
}

type Held = (&'static str, Sender<()>, Receiver<()>);

/// The fake account with calls that can be held open or counted.
struct Gated {
    inner: FixtureStremio,
    holding: Mutex<Option<Held>>,
    session_gone: Mutex<bool>,
    refusing_entry: Mutex<bool>,
    pins: Mutex<Vec<Option<String>>>,
    /// The call held open answers with something unreadable, and so does
    /// every later one of the same thread: its other keys read nothing either.
    garbling_the_held: Mutex<bool>,
    garbled: Mutex<Option<ThreadId>>,
    /// The list answered is another main's, and names no `OPEN`.
    other_mains_list: Mutex<bool>,
}

impl Gated {
    /// Whether the call was one held.
    fn pass(&self, call: &'static str) -> bool {
        let held = {
            let mut holding = self.holding.lock().unwrap();
            match holding.as_ref() {
                Some((held, ..)) if *held == call => holding.take(),
                _ => None,
            }
        };
        let Some((_, arrived, release)) = held else {
            return false;
        };
        arrived.send(()).unwrap();
        let _ = release.recv_timeout(WAIT);
        true
    }

    /// Hold the next `call`: the first answers once it is held, the second lets
    /// it go.
    fn hold(&self, call: &'static str) -> (Receiver<()>, Sender<()>) {
        let (arrived, at) = channel();
        let (go, release) = channel();
        *self.holding.lock().unwrap() = Some((call, arrived, release));
        (at, go)
    }

    fn count(&self, call: &str) -> usize {
        self.inner.calls().iter().filter(|one| *one == call).count()
    }
}

impl StremioApi for Gated {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.pass("login");
        self.inner.login(email, password)
    }
    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        self.pass("library");
        self.inner.library(key, ids)
    }
    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.pass("library_meta");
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
        self.pass("user");
        self.inner.user(key)
    }
    fn addon_collection(&self, key: &str) -> Result<Vec<Value>, SyncError> {
        self.inner.addon_collection(key)
    }
    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.inner.set_addon_collection(key, entries)
    }
    fn profiles(&self, key: &str) -> Result<ProfileList, SyncError> {
        // Answered as it stood when asked, however long the call is held.
        let mut answer = self.inner.profiles(key);
        if self.pass("profiles") && *self.garbling_the_held.lock().unwrap() {
            *self.garbled.lock().unwrap() = Some(current().id());
        }
        if *self.garbled.lock().unwrap() == Some(current().id()) {
            return Err(SyncError::Malformed {
                detail: "an odd entry".to_owned(),
            });
        }
        if *self.session_gone.lock().unwrap() {
            return Err(SyncError::Refused {
                detail: "the profile list was refused".to_owned(),
            });
        }
        if *self.other_mains_list.lock().unwrap() {
            if let Ok(list) = &mut answer {
                list.main = id("dddddddddddddddddddddddd");
                list.profiles.retain(|held| held.id != id(OPEN));
            }
        }
        answer
    }
    fn authenticate_profile(
        &self,
        main_key: &str,
        profile: ProfileId,
        pin: Option<&Pin>,
    ) -> Result<ProfileSession, ProfileAuthError> {
        self.pins
            .lock()
            .unwrap()
            .push(pin.map(|pin| pin.expose().to_owned()));
        self.pass("authenticate_profile");
        if *self.refusing_entry.lock().unwrap() {
            return Err(ProfileAuthError::Refused);
        }
        self.inner.authenticate_profile(main_key, profile, pin)
    }
}

struct World {
    store: Arc<InMemoryStore>,
    secrets: Arc<InMemorySecretStore>,
    stremio: Arc<Gated>,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
}

impl World {
    fn new(record: ProfileRecord) -> Self {
        let store = Arc::new(InMemoryStore::new());
        for (profile, language, name, video) in [
            (ProfileId::local(), "de", "local", "tt9000000"),
            (id(MAIN), "pt", "mains", "tt9000001"),
            (id(OPEN), "fr", "opens", "tt9000002"),
            (id(LOCKED), "it", "locked", "tt9000003"),
        ] {
            fill(store.for_profile(&profile).as_ref(), language, name, video);
        }
        store.write_profiles(&record).unwrap();
        let secrets = Arc::new(InMemorySecretStore::new());
        secrets
            .write(CredentialKind::StremioAuthKey, MAIN_KEY)
            .unwrap();
        let inner = FixtureStremio::new()
            .with_account("ada@example.org", "secret", MAIN_KEY)
            .with_profiles(fixture_profiles());
        Self {
            store,
            secrets,
            stremio: Arc::new(Gated {
                inner,
                holding: Mutex::default(),
                refusing_entry: Mutex::default(),
                pins: Mutex::default(),
                garbling_the_held: Mutex::default(),
                garbled: Mutex::default(),
                other_mains_list: Mutex::default(),
                session_gone: Mutex::default(),
            }),
            player: Arc::new(FixturePlayer::new()),
            clock: Arc::new(FixtureClock::new().at(AT)),
        }
    }

    fn start(&self) -> Host {
        Host::new(
            self.store.clone(),
            Arc::new(FixtureFetcher::new().serving(
                "https://mains.example.org/meta/movie/tt9000001.json",
                r#"{"meta":{"id":"tt9000001","type":"movie","name":"A Film"}}"#,
            )),
            self.secrets.clone(),
            Arc::new(FixtureProvider::new()),
            self.player.clone(),
            self.clock.clone(),
        )
        .expect("a Host starts")
        .with_stremio(self.stremio.clone())
        .with_account_copies(Arc::new(InMemoryAccountCopies::new()))
    }

    fn open(&self) -> Option<ProfileId> {
        self.store.read_profiles().unwrap().open
    }

    fn key(&self, profile: &str) -> Option<String> {
        self.secrets
            .read(CredentialKind::ProfileAuthKey(id(profile)))
            .unwrap()
    }

    fn main_key(&self) -> Option<String> {
        self.secrets.read(CredentialKind::StremioAuthKey).unwrap()
    }

    fn pins(&self) -> Vec<Option<String>> {
        self.stremio.pins.lock().unwrap().clone()
    }
}

fn take(host: &mut Host, body: Value) -> Response {
    let response = host.dispatch(action(body)).expect("taken");
    host.sync();
    response
}

fn refused(host: &mut Host, body: Value) -> ActionError {
    host.dispatch(action(body)).expect_err("refused")
}

fn language(snapshot: &Snapshot) -> Vec<String> {
    serde_json::from_value(serde_json::to_value(&snapshot.preferences.subtitle_languages).unwrap())
        .unwrap()
}

fn videos(snapshot: &Snapshot) -> Vec<String> {
    snapshot
        .watch_progress
        .iter()
        .map(|entry| entry.video.id.clone())
        .collect()
}

#[test]
fn a_profile_without_a_pin_whose_key_is_held_opens_without_a_call() {
    let world = World::new(record());
    let mut host = world.start();
    assert_eq!(world.open(), None);

    let response = host.dispatch(action(choose(MAIN))).unwrap();

    let snapshot = &response.snapshots[0];
    assert_eq!(snapshot.open_profile, Some(id(MAIN)));
    assert_eq!(videos(snapshot), ["tt9000001"]);
    assert_eq!(world.stremio.count("authenticate_profile"), 0);
    // The list is read before a choice that asks nothing.
    assert_eq!(world.stremio.count("profiles"), 1);
}

#[test]
fn a_profile_without_a_key_is_entered_and_its_data_comes_in_front() {
    let world = World::new(record());
    let mut host = world.start();

    let response = take(&mut host, choose(OPEN));

    let snapshot = &response.snapshots[0];
    assert_eq!(snapshot.open_profile, Some(id(OPEN)));
    assert_eq!(videos(snapshot), ["tt9000002"]);
    assert_eq!(language(snapshot), ["fr"]);
    assert_eq!(snapshot.addons[0].id.as_str(), "org.example.opens");
    assert_eq!(world.pins(), [None]);
    let key = world.key(OPEN).expect("its key is kept");
    assert_eq!(world.main_key().as_deref(), Some(MAIN_KEY));
    // The Player draws by the new profile's words.
    assert!(format!("{:?}", world.player.tellings()).contains("fr"));
    // And the pull it is owed was made with its key.
    assert_eq!(world.stremio.inner.keys_seen().last(), Some(&key));
}

#[test]
fn a_pin_is_asked_at_every_choice_and_sent_once() {
    let world = World::new(record());
    let mut host = world.start();

    take(&mut host, choose_with(LOCKED, PIN));
    take(&mut host, choose(MAIN));
    assert_eq!(
        refused(&mut host, choose(LOCKED)),
        ActionError::PinNeeded,
        "a key held is no way past the PIN"
    );
    take(&mut host, choose_with(LOCKED, PIN));

    let sent: Vec<_> = world.pins().into_iter().flatten().collect();
    assert_eq!(sent, [PIN, PIN]);
    assert_eq!(world.open(), Some(id(LOCKED)));
}

#[test]
fn a_refused_pin_is_not_retried_and_opens_nothing() {
    let world = World::new(record());
    let mut host = world.start();

    let error = refused(&mut host, choose_with(LOCKED, WRONG));

    assert_eq!(error, ActionError::PinNotAccepted);
    assert_eq!(world.stremio.count("authenticate_profile"), 1);
    // Main's key was checked, and lives: nobody is told to sign in. The
    // second read of the list is that check.
    assert_eq!(world.stremio.count("profiles"), 2);
    assert!(!host.snapshot().sign_in_again_to_switch);
    assert_eq!(world.open(), None);
    assert_eq!(world.key(LOCKED), None);
    host.sync();
    assert_eq!(world.stremio.count("authenticate_profile"), 1);
}

#[test]
fn a_refused_profile_without_a_pin_could_not_be_entered() {
    let world = World::new(record());
    let mut host = world.start();
    *world.stremio.refusing_entry.lock().unwrap() = true;

    assert_eq!(
        refused(&mut host, choose(OPEN)),
        ActionError::ProfileNotEntered
    );
    assert_eq!(world.open(), None);
}

#[test]
fn a_pin_unsaid_by_stremio_is_asked() {
    let world = World::new(record());
    let mut host = world.start();
    world.stremio.inner.set_profiles(vec![
        FixtureProfile::new(MAIN),
        FixtureProfile::unsaid(OPEN),
    ]);

    assert_eq!(refused(&mut host, choose(OPEN)), ActionError::PinNeeded);
    assert_eq!(world.pins(), []);
}

#[test]
fn a_dead_main_key_is_told_after_a_refusal_and_a_check() {
    let world = World::new(record());
    let mut host = world.start();
    take(&mut host, choose(OPEN));
    take(&mut host, choose(MAIN));
    world.stremio.inner.killing_main_key();

    let error = refused(&mut host, choose_with(LOCKED, PIN));

    assert_eq!(error, ActionError::SignInAgainToSwitch);
    assert!(host.snapshot().sign_in_again_to_switch);
    // Known dead, no PIN goes out again.
    assert_eq!(
        refused(&mut host, choose_with(LOCKED, PIN)),
        ActionError::SignInAgainToSwitch
    );
    assert_eq!(world.stremio.count("authenticate_profile"), 2);
    // A profile with a key and no PIN still opens, and nothing was lost.
    take(&mut host, choose(OPEN));
    assert_eq!(world.open(), Some(id(OPEN)));
    assert_eq!(videos(&host.snapshot()), ["tt9000002"]);
    assert_eq!(world.main_key().as_deref(), Some(MAIN_KEY));
}

#[test]
fn a_profile_entered_as_main_leaves_the_signed_in_key_as_it_was() {
    let mut list = three();
    list[0].has_pin = true;
    let mut seeded = record();
    seeded.list = list;
    let world = World::new(seeded);
    world.stremio.inner.set_profiles(vec![
        FixtureProfile::new(MAIN).pin(PIN),
        FixtureProfile::new(OPEN),
    ]);
    let mut host = world.start();

    take(&mut host, choose_with(MAIN, PIN));

    assert_eq!(world.open(), Some(id(MAIN)));
    assert_eq!(world.main_key().as_deref(), Some(MAIN_KEY));
    assert_eq!(world.key(MAIN), None);
}

#[test]
fn offline_only_a_profile_without_a_pin_used_here_opens() {
    let mut seeded = record();
    seeded.used_here.insert(id(LOCKED));
    let world = World::new(seeded);
    world
        .secrets
        .write(CredentialKind::ProfileAuthKey(id(LOCKED)), "fixture-old")
        .unwrap();
    let mut host = world.start();
    world.stremio.inner.offline(true);

    for body in [choose_with(LOCKED, PIN), choose(OPEN)] {
        assert_eq!(refused(&mut host, body), ActionError::ProfileNeedsInternet);
    }
    assert_eq!(world.pins(), [], "no PIN goes out to nowhere");
    take(&mut host, choose(MAIN));
    assert_eq!(world.open(), Some(id(MAIN)));
}

#[test]
fn offline_a_profile_with_a_key_but_never_used_here_does_not_open() {
    let world = World::new(record());
    world
        .secrets
        .write(CredentialKind::ProfileAuthKey(id(OPEN)), "fixture-open-key")
        .unwrap();
    let mut host = world.start();
    world.stremio.inner.offline(true);

    assert_eq!(
        refused(&mut host, choose(OPEN)),
        ActionError::ProfileNeedsInternet
    );
}

#[test]
fn a_pin_added_in_stremio_is_asked_and_every_client_hears_of_it() {
    let world = World::new(record());
    world
        .secrets
        .write(CredentialKind::ProfileAuthKey(id(OPEN)), "fixture-open-key")
        .unwrap();
    let mut host = world.start();
    let revision = host.snapshot().revision;
    world.stremio.inner.set_profiles(vec![
        FixtureProfile::new(MAIN),
        FixtureProfile::new(OPEN).pin(PIN),
    ]);

    assert_eq!(refused(&mut host, choose(OPEN)), ActionError::PinNeeded);

    let owed = host.sample().expect("the list moved");
    assert!(owed.revision > revision);
    assert!(owed
        .profiles
        .iter()
        .any(|one| one.id == id(OPEN) && one.has_pin));
}

/// A crash in the middle of a sign-in leaves the list and no owner.
#[test]
fn with_the_owner_unsaid_a_press_has_it_asked_and_the_next_one_chooses() {
    let mut seeded = record();
    seeded.owner_known = false;
    let world = World::new(seeded);
    let mut host = world.start();

    assert_eq!(
        refused(&mut host, choose(MAIN)),
        ActionError::ProfileNeedsInternet
    );
    host.sync();
    take(&mut host, choose(MAIN));

    assert_eq!(world.open(), Some(id(MAIN)));
}

#[test]
fn a_profile_gone_from_the_account_is_not_entered() {
    let world = World::new(record());
    let mut host = world.start();
    world.stremio.inner.set_profiles(vec![
        FixtureProfile::new(MAIN),
        FixtureProfile::new(LOCKED).pin(PIN),
    ]);

    assert_eq!(
        refused(&mut host, choose(OPEN)),
        ActionError::UnknownProfile
    );
    assert_eq!(host.snapshot().profiles.len(), 2);
    assert_eq!(world.pins(), []);
}

#[test]
fn the_list_is_read_again_before_the_chooser_at_start_and_on_return() {
    let renamed = || {
        vec![
            FixtureProfile::new(MAIN).named("Renamed"),
            FixtureProfile::new(OPEN),
        ]
    };
    let names = |snapshot: &Snapshot| {
        snapshot
            .profiles
            .iter()
            .map(|one| one.name.clone())
            .collect::<Vec<_>>()
    };

    // Before the chooser is shown.
    let world = World::new(record());
    let mut host = world.start();
    world.stremio.inner.set_profiles(renamed());
    let response = host
        .dispatch(action(json!({ "type": "profiles_opened" })))
        .unwrap();
    assert_eq!(names(&response.snapshots[0])[0], "Renamed");
    // Nothing moved, nothing is said.
    let again = host
        .dispatch(action(json!({ "type": "profiles_opened" })))
        .unwrap();
    assert!(again.snapshots.is_empty());

    // At start.
    let world = World::new(record());
    world.stremio.inner.set_profiles(renamed());
    let mut host = world.start();
    let moved = host.sync().expect("the list moved");
    assert_eq!(names(&moved)[0], "Renamed");

    // On return.
    let world = World::new(record());
    let mut host = world.start();
    host.sync();
    world.stremio.inner.set_profiles(renamed());
    host.came_back();
    let door = HostDoor::new(host);
    let synced = door.sync();
    assert_eq!(
        names(&synced.snapshot.expect("the list moved"))[0],
        "Renamed"
    );
}

#[test]
fn a_read_that_fails_or_names_nobody_keeps_the_last_list() {
    for offline in [true, false] {
        let world = World::new(record());
        let mut host = world.start();
        match offline {
            true => drop(world.stremio.inner.offline(true)),
            false => world.stremio.inner.set_profiles(Vec::new()),
        }

        let response = host
            .dispatch(action(json!({ "type": "profiles_opened" })))
            .unwrap();

        assert!(response.snapshots.is_empty());
        assert_eq!(host.snapshot().profiles.len(), 3);
    }
}

#[test]
fn choosing_the_open_profile_does_nothing_even_while_playing() {
    let world = World::new(record());
    let mut host = world.start();
    take(&mut host, choose(MAIN));
    take(&mut host, play());
    let calls = world.stremio.inner.calls();

    let response = host.dispatch(action(choose(MAIN))).unwrap();

    assert!(response.snapshots.is_empty());
    assert_eq!(world.stremio.inner.calls(), calls);
}

#[test]
fn switching_is_refused_while_a_stream_is_on_or_starting() {
    for observation in [
        None,
        Some(Observation::playing(600.0, 3600.0)),
        Some(Observation {
            state: PlaybackState::Paused,
            ..Observation::playing(600.0, 3600.0)
        }),
    ] {
        let world = World::new(record());
        let mut host = world.start();
        take(&mut host, choose(MAIN));
        take(&mut host, play());
        if let Some(observation) = observation {
            world.player.now_reporting(observation);
            host.sample();
        }

        for body in [choose(OPEN), choose_with(LOCKED, PIN)] {
            assert_eq!(refused(&mut host, body), ActionError::SwitchWhilePlaying);
        }
        assert_eq!(world.pins(), [], "no PIN is sent to be refused here");
        assert_eq!(world.open(), Some(id(MAIN)));
    }
}

/// Choose on another thread, the account holding `call` open.
fn choosing<'a>(
    scope: &'a std::thread::Scope<'a, '_>,
    door: &'a HostDoor,
    body: Value,
) -> std::thread::ScopedJoinHandle<'a, Result<Response, ActionError>> {
    scope.spawn(move || door.dispatch(action(body)))
}

#[test]
fn a_play_that_starts_while_the_pin_is_checked_stays_out_of_the_new_profile() {
    let world = World::new(record());
    let mut host = world.start();
    take(&mut host, choose(MAIN));
    let door = HostDoor::new(host);
    let (held, release) = world.stremio.hold("authenticate_profile");

    std::thread::scope(|scope| {
        let first = choosing(scope, &door, choose_with(LOCKED, PIN));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        // Nothing holds the Host's lock while Stremio is asked.
        door.dispatch(action(play())).unwrap();
        release.send(()).unwrap();
        assert_eq!(first.join().unwrap(), Err(ActionError::SwitchWhilePlaying));
    });

    assert_eq!(world.open(), Some(id(MAIN)));
    assert_eq!(world.key(LOCKED), None);
}

#[test]
fn a_press_repeated_while_the_first_runs_is_one_pin_try() {
    let world = World::new(record());
    let door = HostDoor::new(world.start());
    let (held, release) = world.stremio.hold("authenticate_profile");

    std::thread::scope(|scope| {
        let first = choosing(scope, &door, choose_with(LOCKED, PIN));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        assert_eq!(
            door.dispatch(action(choose_with(LOCKED, PIN))),
            Err(ActionError::ProfileCheckRunning)
        );
        release.send(()).unwrap();
        first.join().unwrap().unwrap();
    });

    assert_eq!(world.stremio.count("authenticate_profile"), 1);
    assert_eq!(world.open(), Some(id(LOCKED)));
}

#[test]
fn the_newer_choice_wins_and_the_late_answer_is_dropped() {
    let world = World::new(record());
    let door = HostDoor::new(world.start());
    let (held, release) = world.stremio.hold("authenticate_profile");

    std::thread::scope(|scope| {
        let first = choosing(scope, &door, choose_with(LOCKED, PIN));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        door.dispatch(action(choose(MAIN))).unwrap();
        release.send(()).unwrap();
        let late = first.join().unwrap().unwrap();
        assert!(late.snapshots.is_empty());
    });

    assert_eq!(world.open(), Some(id(MAIN)));
    assert_eq!(world.key(LOCKED), None);
}

#[test]
fn pressing_the_one_being_checked_again_after_another_wants_it_again() {
    let world = World::new(record());
    let door = HostDoor::new(world.start());
    let (held, release) = world.stremio.hold("authenticate_profile");

    std::thread::scope(|scope| {
        let first = choosing(scope, &door, choose_with(LOCKED, PIN));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        door.dispatch(action(choose(MAIN))).unwrap();
        assert!(door
            .dispatch(action(choose_with(LOCKED, PIN)))
            .is_err_and(|error| error == ActionError::ProfileCheckRunning));
        release.send(()).unwrap();
        first.join().unwrap().unwrap();
    });

    assert_eq!(world.open(), Some(id(LOCKED)));
    assert_eq!(world.stremio.count("authenticate_profile"), 1);
}

#[test]
fn signing_out_while_a_profile_is_checked_drops_the_answer() {
    let world = World::new(record());
    let door = HostDoor::new(world.start());
    let (held, release) = world.stremio.hold("authenticate_profile");

    std::thread::scope(|scope| {
        let first = choosing(scope, &door, choose_with(LOCKED, PIN));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        door.dispatch(action(json!({ "type": "sign_out_stremio" })))
            .unwrap();
        release.send(()).unwrap();
        first.join().unwrap().unwrap();
    });

    assert_ne!(world.open(), Some(id(LOCKED)));
    assert_eq!(world.key(LOCKED), None);
}

#[test]
fn a_refused_store_write_on_leaving_aborts_the_switch() {
    let world = World::new(record());
    let mut host = world.start();
    take(&mut host, choose(MAIN));
    take(&mut host, play());
    world
        .player
        .now_reporting(Observation::playing(600.0, 3600.0));
    host.sample();
    world.player.now_reporting(Observation {
        state: PlaybackState::Ended,
        ..Observation::playing(3600.0, 3600.0)
    });
    world.store.failing_writes();
    host.sample();

    let error = refused(&mut host, choose(OPEN));

    assert!(matches!(error, ActionError::Store { .. }), "{error:?}");
    assert_eq!(world.open(), Some(id(MAIN)));
}

#[test]
fn a_switch_keeps_the_push_owed_under_the_old_key_and_drops_the_title_pull() {
    let world = World::new(record());
    let mut host = world.start();
    take(&mut host, choose(MAIN));
    take(&mut host, play());
    world
        .player
        .now_reporting(Observation::playing(600.0, 3600.0));
    world.clock.set(AT + 10_000);
    host.sample();
    host.dispatch(action(json!({ "type": "stop_playback" })))
        .unwrap();
    host.dispatch(action(
        json!({ "type": "open_title", "addon": "org.example.mains",
        "title": { "type": "movie", "id": "tt9000001" } }),
    ))
    .unwrap();
    let before = world.stremio.inner.library_ids().len();

    host.dispatch(action(choose(OPEN))).unwrap();
    let seen = world.stremio.inner.keys_seen().len();
    host.sync();

    assert!(
        world.stremio.count("put_library") >= 1,
        "the push was dropped"
    );
    assert_eq!(world.stremio.inner.keys_seen()[seen], MAIN_KEY);
    let pulled = world.stremio.inner.library_ids().split_off(before);
    // The whole Library of the new profile, and not the Title opened before.
    assert_eq!(pulled.last(), Some(&None));
    let opened = |ids: &Option<Vec<String>>| {
        ids.as_ref()
            .is_some_and(|ids| ids.iter().any(|id| id == "tt9000001"))
    };
    assert!(!pulled.iter().any(opened), "{pulled:?}");
}

#[test]
fn a_switch_drops_the_account_library_and_the_metadata_source_stales_nothing() {
    let world = World::new(record());
    let mut preferences = world
        .store
        .for_profile(&ProfileId::local())
        .read_preferences()
        .unwrap();
    preferences.set_metadata_source(Some(addon("opens").id().clone()));
    world
        .store
        .for_profile(&ProfileId::local())
        .write_preferences(&preferences)
        .unwrap();
    let mut host = world.start();
    take(&mut host, choose(MAIN));

    take(&mut host, choose(OPEN));

    let after = world
        .store
        .for_profile(&id(OPEN))
        .read_preferences()
        .unwrap();
    assert_eq!(after.metadata_source_changed_at(), None);
}

/// A question asked under one profile and answered after the switch.
#[test]
fn a_question_running_across_a_switch_answers_nobody() {
    for (question, call) in [
        (json!({ "type": "library" }), "library_meta"),
        (json!({ "type": "stremio_account" }), "user"),
    ] {
        let world = World::new(record());
        let mut host = world.start();
        take(&mut host, choose(MAIN));
        let door = HostDoor::new(host);
        let (held, release) = world.stremio.hold(call);

        std::thread::scope(|scope| {
            let asked = choosing(scope, &door, question.clone());
            held.recv_timeout(WAIT).expect("Stremio was never asked");
            door.dispatch(action(choose(OPEN))).unwrap();
            release.send(()).unwrap();
            assert_eq!(asked.join().unwrap(), Err(ActionError::ProfileChanged));
        });
    }
}

#[test]
fn a_pin_of_the_wrong_type_is_refused_without_being_repeated() {
    for pin in [
        json!(739_142),
        json!(739_142.5),
        json!(-739_142),
        json!(["739142"]),
        json!({ "739142": "739142" }),
        json!(true),
    ] {
        let body = json!({ "type": "choose_profile", "profile": LOCKED, "pin": pin });
        let envelope = json!({ "version": ACTION_VERSION, "action": body }).to_string();
        let frame = json!({ "version": ACTION_VERSION, "id": 1, "command": body }).to_string();

        for said in [
            format!("{:?}", Action::parse(&envelope).expect_err("refused")),
            Action::parse(&envelope).expect_err("refused").to_string(),
            format!("{:?}", ClientFrame::parse(&frame).expect_err("refused")),
        ] {
            assert!(!said.contains("739"), "{said}");
            assert!(!said.contains("true"), "{said}");
        }
    }
}

/// The list learns of a PIN while a choice that asked nothing is under way.
#[test]
fn a_pin_learnt_while_the_choice_ran_is_still_asked() {
    let world = World::new(record());
    world
        .secrets
        .write(CredentialKind::ProfileAuthKey(id(OPEN)), "fixture-open-key")
        .unwrap();
    let door = HostDoor::new(world.start());
    *world.stremio.garbling_the_held.lock().unwrap() = true;
    let (held, release) = world.stremio.hold("profiles");

    std::thread::scope(|scope| {
        let first = choosing(scope, &door, choose(OPEN));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        world.stremio.inner.set_profiles(vec![
            FixtureProfile::new(MAIN),
            FixtureProfile::new(OPEN).pin(PIN),
        ]);
        door.dispatch(action(json!({ "type": "profiles_opened" })))
            .unwrap();
        release.send(()).unwrap();
        assert_eq!(first.join().unwrap(), Err(ActionError::PinNeeded));
    });

    assert_eq!(world.open(), None);
}

#[test]
fn a_list_read_for_the_account_before_is_dropped() {
    let world = World::new(record());
    let door = HostDoor::new(world.start());
    let (held, release) = world.stremio.hold("profiles");

    std::thread::scope(|scope| {
        let first = choosing(scope, &door, json!({ "type": "profiles_opened" }));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        door.dispatch(action(json!({ "type": "sign_out_stremio" })))
            .unwrap();
        world
            .stremio
            .inner
            .set_profiles(vec![FixtureProfile::new(MAIN).named("Late")]);
        release.send(()).unwrap();
        first.join().unwrap().unwrap();
    });

    assert!(world.store.read_profiles().unwrap().list == three());
}

#[test]
fn only_what_a_profile_asks_is_sent_and_only_a_listed_one_is_chosen() {
    let world = World::new(record());
    let mut host = world.start();

    // An empty PIN is none; one typed for a profile without is not sent.
    assert_eq!(
        refused(&mut host, choose_with(LOCKED, "")),
        ActionError::PinNeeded
    );
    take(&mut host, choose_with(OPEN, PIN));
    assert_eq!(world.pins(), [None]);

    for unknown in ["local", "dddddddddddddddddddddddd"] {
        assert_eq!(
            refused(&mut host, choose(unknown)),
            ActionError::UnknownProfile
        );
    }
    take(&mut host, json!({ "type": "sign_out_stremio" }));
    assert_eq!(
        refused(&mut host, choose(MAIN)),
        ActionError::UnknownProfile
    );
}

#[test]
fn signing_in_again_forgets_that_the_key_was_dead() {
    let world = World::new(record());
    let mut host = world.start();
    *world.stremio.refusing_entry.lock().unwrap() = true;
    *world.stremio.session_gone.lock().unwrap() = true;
    assert_eq!(
        refused(&mut host, choose_with(LOCKED, PIN)),
        ActionError::SignInAgainToSwitch
    );
    *world.stremio.refusing_entry.lock().unwrap() = false;
    *world.stremio.session_gone.lock().unwrap() = false;

    take(
        &mut host,
        json!({ "type": "sign_in_stremio", "email": "ada@example.org", "password": "secret" }),
    );

    assert!(!host.snapshot().sign_in_again_to_switch);
    take(&mut host, choose_with(LOCKED, PIN));
    assert_eq!(world.open(), Some(id(LOCKED)));
}

/// Stremio forgets a key; the profile asks nothing, so it is given another.
#[test]
fn a_revoked_key_of_a_profile_without_a_pin_is_renewed() {
    let world = World::new(record());
    let mut host = world.start();
    take(&mut host, choose(OPEN));
    let old = world.key(OPEN).expect("its key");
    take(&mut host, choose(MAIN));
    world.stremio.inner.revoking_keys_of(id(OPEN));

    take(&mut host, choose(OPEN));

    assert_eq!(world.open(), Some(id(OPEN)));
    assert_ne!(world.key(OPEN), Some(old));
    assert_eq!(world.stremio.count("authenticate_profile"), 2);
}

/// An expired session locks nobody without a PIN out of what is on the device.
#[test]
fn with_the_main_key_dead_main_without_a_pin_used_here_still_opens() {
    let world = World::new(record());
    let mut host = world.start();
    world.stremio.inner.killing_main_key();

    let response = take(&mut host, choose(MAIN));

    assert!(response.snapshots[0].sign_in_again_to_switch);
    assert_eq!(videos(&response.snapshots[0]), ["tt9000001"]);
    assert_eq!(world.open(), Some(id(MAIN)));
}

#[test]
fn with_the_main_key_dead_a_refused_key_still_opens_its_data_and_borrows_no_other() {
    let world = World::new(record());
    let mut host = world.start();
    take(&mut host, choose(OPEN));
    let own = world.key(OPEN).expect("its key");
    take(&mut host, choose(MAIN));
    world.stremio.inner.revoking_keys_of(id(OPEN));
    world.stremio.inner.killing_main_key();

    let response = host.dispatch(action(choose(OPEN))).unwrap();

    assert!(response.snapshots[0].sign_in_again_to_switch);
    assert_eq!(videos(&response.snapshots[0]), ["tt9000002"]);
    // Entering asked with main's key; what follows is the profile's own.
    let seen = world.stremio.inner.keys_seen().len();
    host.sync();
    let sent = world.stremio.inner.keys_seen().split_off(seen);
    assert!(sent.iter().all(|key| *key == own), "{sent:?}");
}

#[test]
fn with_the_main_key_dead_a_pin_or_a_profile_never_used_here_does_not_open() {
    let mut seeded = record();
    seeded.used_here.insert(id(LOCKED));
    let world = World::new(seeded);
    let mut host = world.start();
    world.stremio.inner.killing_main_key();

    for body in [choose_with(LOCKED, PIN), choose(OPEN)] {
        assert_eq!(refused(&mut host, body), ActionError::SignInAgainToSwitch);
    }
    assert_eq!(world.open(), None);
}

#[test]
fn a_switch_drops_no_sign_in_by_password_in_flight() {
    let world = World::new(record());
    let door = HostDoor::new(world.start());
    let (held, release) = world.stremio.hold("login");

    std::thread::scope(|scope| {
        let signing = choosing(
            scope,
            &door,
            json!({ "type": "sign_in_stremio", "email": "ada@example.org", "password": "secret" }),
        );
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        door.dispatch(action(choose(MAIN))).unwrap();
        release.send(()).unwrap();
        let signed = signing.join().unwrap().unwrap();
        assert!(!signed.snapshots.is_empty(), "the sign-in was dropped");
    });
}

#[test]
fn an_odd_list_that_says_a_pin_is_heard() {
    let world = World::new(record());
    let mut host = world.start();
    take(&mut host, choose(OPEN));
    take(&mut host, choose(MAIN));
    // Main is not in it.
    world.stremio.inner.set_profiles(vec![
        FixtureProfile::new(OPEN).pin(PIN),
        FixtureProfile::new(LOCKED).pin(PIN),
    ]);

    assert_eq!(refused(&mut host, choose(OPEN)), ActionError::PinNeeded);
}

#[test]
fn another_mains_list_takes_no_profile_away() {
    let world = World::new(record());
    let mut host = world.start();
    *world.stremio.other_mains_list.lock().unwrap() = true;

    take(&mut host, choose(OPEN));

    assert_eq!(world.open(), Some(id(OPEN)));
}

#[test]
fn a_sign_in_to_the_same_account_while_a_profile_is_checked_drops_the_answer() {
    let world = World::new(record());
    let door = HostDoor::new(world.start());
    let (held, release) = world.stremio.hold("authenticate_profile");

    std::thread::scope(|scope| {
        let first = choosing(scope, &door, choose_with(LOCKED, PIN));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        door.dispatch(action(
            json!({ "type": "sign_in_stremio", "email": "ada@example.org", "password": "secret" }),
        ))
        .unwrap();
        release.send(()).unwrap();
        let late = first.join().unwrap().unwrap();
        assert!(late.snapshots.is_empty());
    });

    assert_ne!(world.open(), Some(id(LOCKED)));
    assert_eq!(world.key(LOCKED), None);
}

#[test]
fn a_list_read_before_a_sign_in_does_not_overwrite_what_it_read() {
    let world = World::new(record());
    let door = HostDoor::new(world.start());
    let (held, release) = world.stremio.hold("profiles");

    std::thread::scope(|scope| {
        let first = choosing(scope, &door, json!({ "type": "profiles_opened" }));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        world.stremio.inner.set_profiles(vec![
            FixtureProfile::new(MAIN).named("Fresh"),
            FixtureProfile::new(OPEN),
        ]);
        door.dispatch(action(
            json!({ "type": "sign_in_stremio", "email": "ada@example.org", "password": "secret" }),
        ))
        .unwrap();
        release.send(()).unwrap();
        first.join().unwrap().unwrap();
    });

    assert_eq!(world.store.read_profiles().unwrap().list[0].name, "Fresh");
}

#[test]
fn with_the_owner_unsaid_no_key_reads_the_list() {
    let mut seeded = record();
    seeded.owner_known = false;
    let world = World::new(seeded);
    let mut host = world.start();

    host.dispatch(action(json!({ "type": "profiles_opened" })))
        .unwrap();

    assert_eq!(world.stremio.count("profiles"), 0);
}

/// Signing out with two profiles puts the local place in front.
#[test]
fn a_question_running_across_a_sign_out_answers_nobody() {
    let world = World::new(record());
    let mut host = world.start();
    take(&mut host, choose(MAIN));
    let door = HostDoor::new(host);
    let (held, release) = world.stremio.hold("library_meta");

    std::thread::scope(|scope| {
        let asked = choosing(scope, &door, json!({ "type": "library" }));
        held.recv_timeout(WAIT).expect("Stremio was never asked");
        door.dispatch(action(json!({ "type": "sign_out_stremio" })))
            .unwrap();
        release.send(()).unwrap();
        assert_eq!(asked.join().unwrap(), Err(ActionError::ProfileChanged));
    });
}

#[test]
fn a_switch_tells_the_library_screen_to_ask_again() {
    let world = World::new(record());
    let mut host = world.start();
    let before = host.snapshot().library_revision;

    let response = host.dispatch(action(choose(MAIN))).unwrap();

    assert!(response.snapshots[0].library_revision > before);
}
