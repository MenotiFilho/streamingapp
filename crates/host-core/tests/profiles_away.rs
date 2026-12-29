//! A TV left for 30 minutes asks who is watching again (#601, ADR-0063 §2).

use std::sync::Arc;

use host_core::{
    AccountProfile, Action, ActionError, Addon, CredentialKind, FixtureClock, FixtureFetcher,
    FixturePlayer, FixtureProfile, FixtureProvider, FixtureStremio, Host, HostDoor,
    InMemoryAccountCopies, InMemorySecretStore, InMemoryStore, LanguageList, Manifest, ManifestUrl,
    Moment, Observation, PlaybackState, Preferences, ProfileId, ProfileRecord, Response,
    SecretStore, SinceBoot, Snapshot, Store, TitleCard, TitleLink, TitleStub, TmdbId, VideoRef,
    WatchProgress, ACTION_VERSION,
};
use serde_json::{json, Value};

const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const OPEN: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const LOCKED: &str = "cccccccccccccccccccccccc";
const MAIN_KEY: &str = "fixture-main-key";
const PIN: &str = "7391";
const AT: i64 = 1_600_000_000_000;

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

const MINUTE: i64 = 60_000;
const HALF_HOUR: i64 = 30 * MINUTE;

struct World {
    store: Arc<InMemoryStore>,
    secrets: Arc<InMemorySecretStore>,
    stremio: Arc<FixtureStremio>,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
}

impl World {
    fn new(record: ProfileRecord) -> Self {
        Self::on(record, FixtureClock::new().at(AT).on_tv())
    }

    fn on(record: ProfileRecord, clock: FixtureClock) -> Self {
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
        let stremio = FixtureStremio::new()
            .with_account("ada@example.org", "secret", MAIN_KEY)
            .with_profiles(vec![
                FixtureProfile::new(MAIN),
                FixtureProfile::new(OPEN),
                FixtureProfile::new(LOCKED).pin(PIN),
            ]);
        Self {
            store,
            secrets,
            stremio: Arc::new(stremio),
            player: Arc::new(FixturePlayer::new()),
            clock: Arc::new(clock),
        }
    }

    /// A Host as the app starts it, off screen until it says otherwise.
    fn start(&self) -> HostDoor {
        let host = Host::new(
            self.store.clone(),
            Arc::new(FixtureFetcher::new()),
            self.secrets.clone(),
            Arc::new(FixtureProvider::new()),
            self.player.clone(),
            self.clock.clone(),
        )
        .expect("a Host starts")
        .with_stremio(self.stremio.clone())
        .with_account_copies(Arc::new(InMemoryAccountCopies::new()));
        HostDoor::new(host)
    }

    /// The app on screen with a profile chosen.
    fn watching(&self, profile: &str) -> HostDoor {
        let door = self.start();
        door.return_to_screen();
        door.dispatch(action(choose(profile))).expect("chosen");
        settle(&door);
        door
    }

    fn report(&self, door: &HostDoor, observation: Observation) {
        self.player.now_reporting(observation);
        door.sample();
    }

    /// Time passes, and the Host's clock ticks.
    fn pass(&self, door: &HostDoor, millis: i64) -> Option<Snapshot> {
        self.clock.tick(millis);
        door.sample()
    }

    fn record(&self) -> ProfileRecord {
        self.store.read_profiles().unwrap()
    }

    fn open(&self) -> Option<ProfileId> {
        self.record().open
    }

    fn left(&self) -> Option<i64> {
        self.record().left_at.map(|moment| moment.millis)
    }

    fn position(&self, profile: &str, video: &str) -> Option<f64> {
        self.store
            .for_profile(&id(profile))
            .read_watch_progress()
            .unwrap()
            .into_iter()
            .find(|entry| entry.video.id == video)
            .and_then(|entry| entry.position)
    }

    fn pushed(&self, profile: &str, video: &str) -> bool {
        self.stremio
            .stored_of(id(profile))
            .iter()
            .any(|item| item["_id"] == video)
    }

    /// The app paused a Stream and was left, as it does on HOME.
    fn leave_paused(&self) -> HostDoor {
        let door = self.watching(OPEN);
        door.dispatch(action(play())).expect("plays");
        self.report(&door, Observation::playing(1200.0, 3600.0));
        settle(&door);
        door.left_screen();
        door.dispatch(action(json!({ "type": "set_paused", "paused": true })))
            .expect("pauses");
        self.report(&door, paused(1500.0));
        settle(&door);
        door
    }
}

fn paused(position: f64) -> Observation {
    Observation {
        state: PlaybackState::Paused,
        ..Observation::playing(position, 3600.0)
    }
}

fn opening() -> Observation {
    Observation {
        state: PlaybackState::Opening,
        ..Observation::idle()
    }
}

fn settle(door: &HostDoor) {
    while door.sync().ran > 0 {}
}

fn state(door: &HostDoor) -> PlaybackState {
    door.snapshot().playback.state
}

fn remote(door: &HostDoor, body: Value) -> Result<Response, ActionError> {
    door.dispatch_remote(action(body), None)
}

fn a_change() -> Value {
    json!({ "type": "set_show_cast", "show": false })
}

fn a_question() -> Value {
    json!({ "type": "library" })
}

#[test]
fn half_an_hour_away_saves_and_closes_a_paused_stream_and_the_profile() {
    let world = World::new(record());
    let door = world.leave_paused();

    assert!(world.pass(&door, HALF_HOUR - 1).is_none());
    assert_eq!(world.open(), Some(id(OPEN)));
    assert_eq!(state(&door), PlaybackState::Paused);

    let told = world.pass(&door, 1).expect("every client is told");

    assert_eq!(told.open_profile, None);
    assert!(told.watch_progress.is_empty());
    assert_eq!(told.playback.state, PlaybackState::Idle);
    assert_eq!(world.open(), None);
    assert_eq!(world.player.stopped(), 1);
    assert_eq!(world.position(OPEN, "tt0000009"), Some(1500.0));
    assert!(!world.pushed(OPEN, "tt9000002"));
    settle(&door);
    assert!(world.pushed(OPEN, "tt0000009"), "with its own key");
}

#[test]
fn a_shorter_absence_goes_straight_back() {
    let world = World::new(record());
    let door = world.leave_paused();
    let before = door.snapshot();

    world.pass(&door, HALF_HOUR - 1);
    let changed = door.return_to_screen();

    assert!(!changed);
    assert_eq!(door.snapshot(), before);
    assert_eq!(world.player.stopped(), 0);
    assert_eq!(world.left(), None);
    assert!(world.pass(&door, 2 * HALF_HOUR).is_none(), "back on screen");
    assert_eq!(world.open(), Some(id(OPEN)));
}

#[test]
fn a_return_after_a_frozen_half_hour_closes_before_anything_is_answered() {
    let world = World::new(record());
    let door = world.leave_paused();
    world.clock.tick(HALF_HOUR);

    let changed = door.return_to_screen();

    assert!(changed);
    assert_eq!(world.open(), None);
    assert_eq!(world.player.stopped(), 1);
    assert_eq!(world.position(OPEN, "tt0000009"), Some(1500.0));
    settle(&door);
    assert!(world.pushed(OPEN, "tt0000009"));
}

#[test]
fn a_return_says_whether_somebody_else_is_in_front() {
    let world = World::new(record());
    let door = world.watching(OPEN);

    door.left_screen();
    world.pass(&door, HALF_HOUR);
    remote(&door, choose(MAIN)).expect("a phone chooses");

    assert!(
        door.return_to_screen(),
        "closed by the tick, then chosen by a phone"
    );
    assert_eq!(world.open(), Some(id(MAIN)));
}

#[test]
fn a_playing_stream_is_never_stopped_and_the_half_hour_counts_from_its_end() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.dispatch(action(play())).expect("plays");
    world.report(&door, Observation::playing(1200.0, 3600.0));
    door.left_screen();

    world.pass(&door, 2 * HALF_HOUR);

    assert_eq!(state(&door), PlaybackState::Playing);
    assert_eq!(world.open(), Some(id(OPEN)));
    assert!(!door.return_to_screen(), "nor on a return");
    assert_eq!(world.player.stopped(), 0);

    door.left_screen();
    world.pass(&door, HALF_HOUR);
    world.report(&door, paused(1300.0));
    world.pass(&door, HALF_HOUR - 1);
    assert_eq!(world.open(), Some(id(OPEN)));
    world.pass(&door, 1);
    assert_eq!(world.open(), None);
}

#[test]
fn a_stream_being_opened_is_not_cut() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.left_screen();
    world.pass(&door, HALF_HOUR - 1);
    remote(&door, play()).expect("a phone plays");
    world.report(&door, opening());

    for _ in 0..4 {
        world.pass(&door, HALF_HOUR / 2);
    }

    assert_eq!(state(&door), PlaybackState::Opening);
    assert_eq!(world.open(), Some(id(OPEN)));
}

#[test]
fn an_opening_nobody_was_there_to_see_is_closed_on_a_return() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.dispatch(action(play())).expect("plays");
    world.report(&door, opening());
    door.left_screen();
    world.clock.tick(HALF_HOUR);

    assert!(door.return_to_screen());

    assert_eq!(world.open(), None);
}

#[test]
fn a_remote_that_acts_keeps_it_open_and_a_silent_one_does_not() {
    for asked in [a_change(), a_question()] {
        let world = World::new(record());
        let door = world.watching(OPEN);
        door.left_screen();

        world.pass(&door, HALF_HOUR - 1);
        remote(&door, asked.clone()).expect("taken");
        world.pass(&door, HALF_HOUR - 1);
        assert_eq!(world.open(), Some(id(OPEN)), "{asked}");

        // Connected, and saying nothing.
        door.snapshot();
        world.pass(&door, 1);
        assert_eq!(world.open(), None, "{asked}");
    }
}

#[test]
fn the_apps_own_asking_does_not_keep_it_open() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.left_screen();
    world.pass(&door, HALF_HOUR - 1);

    door.dispatch(action(a_question())).expect("answered");
    door.dispatch(action(a_change())).expect("taken");
    door.snapshot();
    world.pass(&door, 1);

    assert_eq!(world.open(), None);
}

#[test]
fn a_remote_asking_too_late_is_refused_before_any_tick() {
    for asked in [a_change(), a_question()] {
        let world = World::new(record());
        let door = world.watching(OPEN);
        door.left_screen();
        world.clock.tick(HALF_HOUR);

        let refused = remote(&door, asked.clone()).expect_err("closed first");

        assert_eq!(refused, ActionError::NoProfileOpen, "{asked}");
        let told = door.sample().expect("the others are told");
        assert_eq!(told.open_profile, None);
    }
}

#[test]
fn the_apps_own_question_after_a_frozen_half_hour_is_refused_too() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.left_screen();
    world.clock.tick(HALF_HOUR);

    let refused = door
        .dispatch(action(a_question()))
        .expect_err("closed first");

    assert_eq!(refused, ActionError::NoProfileOpen);
}

#[test]
fn a_signed_out_tv_keeps_its_local_place_open() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.dispatch(action(json!({ "type": "sign_out_stremio" })))
        .expect("signed out");
    door.left_screen();

    world.pass(&door, 2 * HALF_HOUR);

    assert_eq!(world.open(), Some(ProfileId::local()));
    assert_eq!(world.left(), None);
}

/// Left paused at 1500, then at 1700 with the store already refusing writes,
/// and half an hour gone.
fn overdue_with_a_store_that_refuses(world: &World) -> HostDoor {
    let door = world.leave_paused();
    world.store.failing_writes();
    world.report(&door, paused(1700.0));
    world.clock.tick(HALF_HOUR);
    door
}

#[test]
fn a_close_the_store_refuses_draws_nothing_of_the_person() {
    let world = World::new(record());
    let door = overdue_with_a_store_that_refuses(&world);

    assert!(door.return_to_screen(), "nothing drawn before is shown");

    let shown = door.snapshot();
    assert_eq!(shown.open_profile, None);
    assert!(shown.watch_progress.is_empty());
    assert_eq!(shown.playback.state, PlaybackState::Idle);
    for asked in [a_change(), a_question(), play()] {
        let refused = remote(&door, asked.clone()).expect_err("refused");
        assert_eq!(refused, ActionError::NoProfileOpen, "{asked}");
        let refused = door.dispatch(action(asked)).expect_err("refused");
        assert_eq!(refused, ActionError::NoProfileOpen);
    }
}

#[test]
fn a_close_the_store_refuses_is_tried_again_and_loses_no_position() {
    let world = World::new(record());
    let door = overdue_with_a_store_that_refuses(&world);
    let told = door.sample().expect("every client is told");
    assert_eq!(told.open_profile, None);
    // Nothing the Player says of the Stream being left moves it.
    world.report(&door, paused(100.0));
    world.report(&door, Observation::idle());
    remote(&door, a_question()).expect_err("still refused");
    door.left_screen();

    world.store.working_writes();
    world.pass(&door, 250);

    assert_eq!(world.open(), None, "without another half hour");
    assert_eq!(world.position(OPEN, "tt0000009"), Some(1700.0));
    settle(&door);
    assert!(world.pushed(OPEN, "tt0000009"));
}

#[test]
fn a_late_close_on_screen_leaves_a_tv_that_is_on_screen() {
    let world = World::new(record());
    let door = overdue_with_a_store_that_refuses(&world);
    door.return_to_screen();
    world.store.working_writes();
    world.pass(&door, 250);
    assert_eq!(world.open(), None);

    door.dispatch(action(choose(MAIN))).expect("chosen");
    world.pass(&door, 2 * HALF_HOUR);

    assert_eq!(world.open(), Some(id(MAIN)));
    assert_eq!(world.left(), None);
}

#[test]
fn a_restart_after_a_refused_close_keeps_nothing_open() {
    let world = World::new(record());
    let door = overdue_with_a_store_that_refuses(&world);
    door.return_to_screen();
    world.store.working_writes();
    // Left again before any retry: that is no short absence.
    door.left_screen();
    drop(door);

    assert_eq!(world.start().snapshot().open_profile, None);
}

#[test]
fn what_a_client_is_greeted_with_is_judged_first() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.left_screen();
    world.clock.tick(HALF_HOUR);

    let greeted = door.snapshot();

    assert_eq!(greeted.open_profile, None);
    assert!(greeted.watch_progress.is_empty());
}

#[test]
fn a_restart_soon_after_leaving_keeps_the_profile_open_and_asks_no_pin() {
    let world = World::new(record());
    let door = world.start();
    door.return_to_screen();
    door.dispatch(action(json!({
        "type": "choose_profile", "profile": LOCKED, "pin": PIN
    })))
    .expect("chosen");
    door.left_screen();
    drop(door);
    world.clock.tick(HALF_HOUR - 1);

    let door = world.start();

    assert_eq!(door.snapshot().open_profile, Some(id(LOCKED)));
    assert!(!door.return_to_screen());
    assert_eq!(door.snapshot().open_profile, Some(id(LOCKED)));
}

#[test]
fn a_restart_keeps_nothing_open_without_a_recent_moment_of_this_start() {
    let boot = |boot, millis| SinceBoot::At(Moment { boot, millis });
    let left = 100_000;
    for (what, reading) in [
        ("half an hour later", boot(1, left + HALF_HOUR)),
        ("the clock behind", boot(1, left - 1)),
        ("after a power cut", boot(2, left + MINUTE)),
        ("no reading", SinceBoot::Unread),
    ] {
        let world = World::new(record());
        world.watching(OPEN).left_screen();
        world.clock.set_since_boot(reading);

        let door = world.start();

        assert_eq!(door.snapshot().open_profile, None, "{what}");
        assert_eq!(world.open(), None, "{what}");
    }
}

#[test]
fn a_wall_clock_set_by_the_network_changes_nothing() {
    for at in [0, AT + 100 * HALF_HOUR] {
        let world = World::new(record());
        world.watching(OPEN).left_screen();
        world.clock.set(at);

        assert_eq!(world.start().snapshot().open_profile, Some(id(OPEN)));
    }
}

#[test]
fn a_host_killed_on_screen_asks_again() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.left_screen();
    world.pass(&door, MINUTE);
    door.return_to_screen();
    drop(door);

    let door = world.start();

    assert_eq!(door.snapshot().open_profile, None);
}

#[test]
fn a_host_brought_back_off_screen_closes_at_the_half_hour() {
    let world = World::new(record());
    world.watching(OPEN).left_screen();
    world.clock.tick(HALF_HOUR - MINUTE);
    let door = world.start();

    world.pass(&door, MINUTE - 1);
    assert_eq!(world.open(), Some(id(OPEN)));
    world.pass(&door, 1);

    assert_eq!(world.open(), None);
}

#[test]
fn the_moment_is_kept_at_most_once_a_minute() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.left_screen();
    let left = world.left().expect("kept on leaving");

    for _ in 0..5 {
        world.pass(&door, 10_000);
        remote(&door, a_question()).expect("answered");
        door.sample();
    }
    assert_eq!(world.left(), Some(left));

    world.pass(&door, 10_000);
    remote(&door, a_question()).expect("answered");
    door.sample();
    assert_eq!(world.left(), Some(left + MINUTE));
}

#[test]
fn a_phones_choice_off_screen_is_what_a_restart_counts_from() {
    let world = World::new(record());
    let door = world.watching(OPEN);
    door.left_screen();
    world.pass(&door, 2 * HALF_HOUR);
    remote(&door, choose(MAIN)).expect("a phone chooses");
    door.sample();
    drop(door);
    world.clock.tick(HALF_HOUR - 1);

    assert_eq!(world.start().snapshot().open_profile, Some(id(MAIN)));
}

#[test]
fn a_computer_never_closes_while_running() {
    let world = World::on(record(), FixtureClock::new().at(AT));
    let door = world.watching(OPEN);
    door.left_screen();
    assert_eq!(world.left(), None);

    world.pass(&door, 10 * HALF_HOUR);
    remote(&door, a_question()).expect("answered");

    assert_eq!(world.open(), Some(id(OPEN)));
    assert!(!door.return_to_screen());
    drop(door);
    assert_eq!(world.start().snapshot().open_profile, None, "as before");
}

#[test]
fn with_one_profile_nothing_is_kept_and_nothing_closes() {
    let mut alone = record();
    alone.list = vec![listed(MAIN, false)];
    let world = World::new(alone);
    let door = world.start();
    door.return_to_screen();
    door.left_screen();
    assert_eq!(world.left(), None);

    world.pass(&door, 2 * HALF_HOUR);
    remote(&door, a_change()).expect("taken");

    assert_eq!(world.left(), None);
    assert_eq!(world.open(), Some(id(MAIN)));
    assert!(!door.return_to_screen());
}

#[test]
fn a_wire_publication_after_a_frozen_half_hour_shows_nobodys_data() {
    for connected in [false, true] {
        let world = World::new(record());
        let door = world.watching(MAIN);
        let code = door.snapshot().pairing_code.as_str().to_owned();
        let paired = door
            .dispatch(action(
                json!({ "type": "pair_device", "code": code, "name": "Phone" }),
            ))
            .expect("paired");
        let Some(host_core::Answer::Paired { device, .. }) = paired.answer else {
            panic!("a pairing answers with the device");
        };
        door.left_screen();
        world.clock.tick(HALF_HOUR);

        let told = match connected {
            true => door.connected(&device.id),
            false => door.new_pairing_code(),
        }
        .expect("every client is told");

        assert_eq!(told.open_profile, None);
        assert!(told.addons.is_empty() && told.watch_progress.is_empty());
    }
}

#[test]
fn a_migration_finishing_after_a_frozen_half_hour_shows_nobodys_data() {
    let world = World::new(record());
    world
        .store
        .for_profile(&id(MAIN))
        .write_title_link(&TitleLink::whole("movie", "tt9000001", TmdbId(603)))
        .unwrap();
    let door = world.watching(MAIN);
    door.left_screen();
    world.clock.tick(HALF_HOUR);

    let told = door.migrate_watch().expect("every client is told");

    assert_eq!(told.open_profile, None);
    assert!(told.watch_progress.is_empty());
}
