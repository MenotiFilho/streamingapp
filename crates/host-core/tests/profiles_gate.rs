//! With two or more profiles and none chosen, nothing personal leaves the Host
//! (#595, ADR-0063 §2). Only the account is a fake.

use std::sync::Arc;

use host_core::{
    AccountProfile, Action, ActionError, Addon, CredentialKind, DataFileError, FixtureClock,
    FixtureFetcher, FixturePlayer, FixtureProfile, FixtureProvider, FixtureStremio, Host,
    InMemoryAccountCopies, InMemorySecretStore, InMemoryStore, LanguageList, Manifest, ManifestUrl,
    Preferences, ProfileId, ProfileRecord, SecretStore, Snapshot, Store, TitleCard, TitleStub,
    VideoRef, WatchProgress, ACTION_VERSION,
};
use host_core::{CachedTitle, Observation, Title, TitleKey, TitleSource, MAX_CACHED_TITLES};
use serde_json::{json, Value};

const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const EXTRA: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const MAIN_KEY: &str = "fixture-main-key";
const AT: i64 = 1_600_000_000_000;

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

fn action(body: Value) -> Action {
    Action::parse(&json!({ "version": ACTION_VERSION, "action": body }).to_string())
        .expect("an Action")
}

fn listed(raw: &str, name: &str, has_pin: bool) -> AccountProfile {
    AccountProfile {
        id: id(raw),
        name: name.to_owned(),
        has_pin,
        can_manage_addons: !has_pin,
        main: raw == MAIN,
        picture: None,
    }
}

fn two() -> Vec<AccountProfile> {
    vec![listed(MAIN, "Ada", false), listed(EXTRA, "Grace", true)]
}

fn record(list: Vec<AccountProfile>) -> ProfileRecord {
    ProfileRecord {
        account: Some(MAIN.to_owned()),
        owner_known: true,
        local_adopted: true,
        list,
        open: Some(id(MAIN)),
        ..ProfileRecord::default()
    }
}

fn addon() -> Addon {
    Addon::new(
        ManifestUrl::parse("https://hidden.example.org/manifest.json").unwrap(),
        Manifest::parse(
            r#"{"id":"org.example.hidden","name":"Hidden Source","version":"1.0.0",
                "resources":["meta","stream"],"types":["movie"],"catalogs":[]}"#,
        )
        .unwrap(),
    )
}

fn watched(video: &str) -> WatchProgress {
    let stub = TitleStub::parse(&TitleCard {
        addon: None,
        id: video.to_owned(),
        r#type: "movie".to_owned(),
        name: "Hidden Film".to_owned(),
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

/// One profile's data, all of it recognisable.
fn fill(store: &dyn Store) {
    let mut preferences = Preferences::new();
    preferences.set_subtitle_languages(LanguageList::parse(&["pt"]).unwrap());
    preferences.set_audio_languages(LanguageList::parse(&["fr"]).unwrap());
    preferences.set_autoplay(false);
    preferences.set_show_cast(false);
    preferences.set_addon_sync(true);
    store.write_preferences(&preferences).unwrap();
    store.write_addons(&[addon()]).unwrap();
    store.write_watch_progress(&watched("tt9000001")).unwrap();
}

struct World {
    store: Arc<InMemoryStore>,
    secrets: Arc<InMemorySecretStore>,
    stremio: Arc<FixtureStremio>,
}

impl World {
    fn new(record: ProfileRecord, profiles: &[&str]) -> Self {
        let store = Arc::new(InMemoryStore::new());
        fill(store.for_profile(&ProfileId::local()).as_ref());
        fill(store.for_profile(&id(MAIN)).as_ref());
        fill(store.for_profile(&id(EXTRA)).as_ref());
        store.write_profiles(&record).unwrap();
        let secrets = Arc::new(InMemorySecretStore::new());
        secrets
            .write(CredentialKind::StremioAuthKey, MAIN_KEY)
            .unwrap();
        let stremio = FixtureStremio::new()
            .with_account("ada@example.org", "secret", MAIN_KEY)
            .with_profiles(
                profiles
                    .iter()
                    .map(|one| FixtureProfile::new(one))
                    .collect(),
            );
        stremio.as_user(MAIN);
        Self {
            store,
            secrets,
            stremio: Arc::new(stremio),
        }
    }

    fn signed_out(record: ProfileRecord, profiles: &[&str]) -> Self {
        let world = Self::new(record, profiles);
        world
            .secrets
            .remove(CredentialKind::StremioAuthKey)
            .unwrap();
        world
    }

    fn start(&self) -> Host {
        Host::new(
            self.store.clone(),
            Arc::new(FixtureFetcher::new()),
            self.secrets.clone(),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixtureClock::new().at(AT)),
        )
        .expect("a Host starts")
        .with_stremio(self.stremio.clone())
        .with_account_copies(Arc::new(InMemoryAccountCopies::new()))
    }

    fn open(&self) -> Option<ProfileId> {
        self.store.read_profiles().unwrap().open
    }
}

fn take(host: &mut Host, body: Value) {
    host.dispatch(action(body)).expect("taken");
    host.sync();
}

fn sign_in(host: &mut Host) {
    take(
        host,
        json!({ "type": "sign_in_stremio", "email": "ada@example.org", "password": "secret" }),
    );
}

fn shows_nothing_personal(snapshot: &Snapshot) {
    assert!(snapshot.addons.is_empty());
    assert!(snapshot.watch_progress.is_empty());
    assert!(snapshot.continue_watching.is_empty());
    let preferences = &snapshot.preferences;
    assert!(preferences.subtitle_languages.is_empty());
    assert!(preferences.audio_languages.is_empty());
    assert!(preferences.autoplay, "the default, not the profile's");
    assert!(preferences.show_cast, "the default, not the profile's");
    assert!(!snapshot.addon_sync.on);
    let said = serde_json::to_string(snapshot).unwrap();
    for hidden in ["Hidden", "hidden.example", "tt9000001", "org.example"] {
        assert!(!said.contains(hidden), "{hidden} left the Host: {said}");
    }
}

#[test]
fn two_profiles_start_with_none_open() {
    let world = World::new(record(two()), &[MAIN, EXTRA]);

    let host = world.start();

    let snapshot = host.snapshot();
    assert_eq!(snapshot.open_profile, None);
    assert_eq!(world.open(), None);
    shows_nothing_personal(&snapshot);
    let names: Vec<_> = snapshot
        .profiles
        .iter()
        .map(|one| (one.name.as_str(), one.has_pin, one.can_manage_addons))
        .collect();
    assert_eq!(names, [("Ada", false, true), ("Grace", true, false)]);
    assert!(!snapshot.sign_in_again_to_switch);
    assert!(!format!("{:?}", snapshot.profiles).contains("Grace"));
}

#[test]
fn a_host_holding_only_an_extras_key_says_to_sign_in_again() {
    let world = World::signed_out(record(two()), &[MAIN, EXTRA]);
    world
        .secrets
        .write(CredentialKind::ProfileAuthKey(id(EXTRA)), "fixture-extra")
        .unwrap();
    let mut seeded = record(two());
    seeded.open = Some(id(EXTRA));
    world.store.write_profiles(&seeded).unwrap();

    let host = world.start();

    assert!(host.snapshot().sign_in_again_to_switch);
}

#[test]
fn one_profile_or_an_unread_list_starts_as_before() {
    for list in [vec![listed(MAIN, "Ada", false)], Vec::new()] {
        let world = World::new(record(list), &[MAIN]);

        let snapshot = world.start().snapshot();

        assert_eq!(world.open(), Some(id(MAIN)));
        assert_eq!(snapshot.watch_progress.len(), 1);
        assert_eq!(snapshot.addons.len(), 1);
        assert_eq!(snapshot.preferences.subtitle_languages.len(), 1);
    }
}

#[test]
fn signed_out_starts_on_the_local_place() {
    let mut seeded = record(two());
    seeded.open = Some(ProfileId::local());
    let world = World::signed_out(seeded, &[MAIN, EXTRA]);

    let snapshot = world.start().snapshot();

    assert_eq!(world.open(), Some(ProfileId::local()));
    assert_eq!(snapshot.watch_progress.len(), 1);
    assert!(snapshot.profiles.is_empty());
    assert_eq!(snapshot.open_profile, None);
}

#[test]
fn an_account_that_never_had_an_account_is_as_before() {
    let store = InMemoryStore::new();
    fill(&store);
    let world = World {
        store: Arc::new(store),
        secrets: Arc::new(InMemorySecretStore::new()),
        stremio: Arc::new(FixtureStremio::new()),
    };

    let snapshot = world.start().snapshot();

    assert_eq!(snapshot.watch_progress.len(), 1);
    assert!(snapshot.profiles.is_empty());
}

#[test]
fn a_sign_in_that_finds_two_leaves_none_open_after_adoption() {
    let store = InMemoryStore::new();
    fill(&store);
    let world = World {
        store: Arc::new(store),
        secrets: Arc::new(InMemorySecretStore::new()),
        stremio: Arc::new(
            FixtureStremio::new()
                .with_account("ada@example.org", "secret", MAIN_KEY)
                .with_profiles(vec![FixtureProfile::new(MAIN), FixtureProfile::new(EXTRA)]),
        ),
    };
    world.stremio.as_user(MAIN);
    let mut host = world.start();

    sign_in(&mut host);

    assert_eq!(world.open(), None);
    shows_nothing_personal(&host.snapshot());
    assert_eq!(host.snapshot().profiles.len(), 2);
    let adopted = world.store.for_profile(&id(MAIN));
    assert_eq!(adopted.read_watch_progress().unwrap().len(), 1);
    assert_eq!(adopted.read_addons().unwrap().len(), 1);
}

#[test]
fn a_sign_in_that_finds_one_opens_it() {
    let store = InMemoryStore::new();
    fill(&store);
    let world = World {
        store: Arc::new(store),
        secrets: Arc::new(InMemorySecretStore::new()),
        stremio: Arc::new(
            FixtureStremio::new()
                .with_account("ada@example.org", "secret", MAIN_KEY)
                .with_profiles(vec![FixtureProfile::new(MAIN)]),
        ),
    };
    world.stremio.as_user(MAIN);
    let mut host = world.start();

    sign_in(&mut host);

    assert_eq!(world.open(), Some(id(MAIN)));
    assert_eq!(host.snapshot().watch_progress.len(), 1);
}

#[test]
fn sign_out_is_allowed_with_none_open_and_a_sign_in_after_it_asks_again() {
    let world = World::new(record(two()), &[MAIN, EXTRA]);
    let mut host = world.start();

    take(&mut host, json!({ "type": "sign_out_stremio" }));

    assert_eq!(world.open(), Some(ProfileId::local()));
    assert!(!host.snapshot().protection.stremio_held);
    assert!(host.snapshot().profiles.is_empty());
    assert!(world
        .secrets
        .read(CredentialKind::StremioAuthKey)
        .unwrap()
        .is_none());

    sign_in(&mut host);

    assert_eq!(world.open(), None);
    shows_nothing_personal(&host.snapshot());
}

#[test]
fn a_list_first_read_mid_use_does_not_close_until_the_next_start() {
    let mut upgraded = record(Vec::new());
    upgraded.owner_known = false;
    let world = World::new(upgraded, &[MAIN, EXTRA]);
    let mut host = world.start();

    host.pull_remote();

    assert_eq!(world.store.read_profiles().unwrap().list.len(), 2);
    assert_eq!(world.open(), Some(id(MAIN)));
    assert_eq!(host.snapshot().watch_progress.len(), 1);
    assert_eq!(host.snapshot().open_profile, Some(id(MAIN)));

    drop(host);
    let host = world.start();

    assert_eq!(world.open(), None);
    shows_nothing_personal(&host.snapshot());
}

#[test]
fn nothing_in_the_background_reads_the_account_with_none_open() {
    let world = World::new(record(two()), &[MAIN, EXTRA]);
    let mut host = world.start();

    host.pull_remote();
    host.came_back();
    host.sync();
    host.sample();
    host.drain();

    for asked in [
        "library",
        "library_meta",
        "put_library",
        "addon_collection",
        "set_addon_collection",
    ] {
        assert!(
            !world.stremio.calls().contains(&asked.to_owned()),
            "{asked} was asked with none open"
        );
    }
    shows_nothing_personal(&host.snapshot());
}

#[test]
fn a_refused_action_has_its_own_error_in_plain_words() {
    let world = World::new(record(two()), &[MAIN, EXTRA]);
    let mut host = world.start();

    let refused = host
        .dispatch(action(json!({ "type": "library" })))
        .unwrap_err();

    assert_eq!(refused, ActionError::NoProfileOpen);
    assert_eq!(refused.kind(), "no_profile_open");
    assert_eq!(refused.to_string(), "choose who is watching first");
}

#[test]
fn a_device_limit_changed_with_none_open_leaves_every_profile_alone() {
    let world = World::new(record(two()), &[MAIN, EXTRA]);
    let mut host = world.start();
    let before = |profile: &str| {
        world
            .store
            .for_profile(&ProfileId::parse(profile).unwrap())
            .read_preferences()
            .unwrap()
    };
    let local = before("local");

    take(
        &mut host,
        json!({ "type": "set_torrent_cache", "megabytes": 4000 }),
    );

    assert_eq!(host.snapshot().preferences.torrent_cache.megabytes(), 4000);
    for profile in ["local", MAIN, EXTRA] {
        let after = before(profile);
        assert_eq!(after.subtitle_languages(), local.subtitle_languages());
        assert_eq!(after.show_cast(), local.show_cast());
    }
}

#[test]
fn no_data_file_is_written_or_taken_with_none_open() {
    let world = World::new(record(two()), &[MAIN, EXTRA]);
    let mut host = world.start();

    assert_eq!(
        host.export_data(None).unwrap_err(),
        DataFileError::NoProfileOpen
    );
    let one = World::new(record(vec![listed(MAIN, "Ada", false)]), &[MAIN]);
    let (file, _) = one.start().export_data(None).unwrap();
    assert_eq!(
        host.import_data(file.as_bytes(), |_| panic!("no copy is made"))
            .unwrap_err(),
        DataFileError::NoProfileOpen
    );
}

#[test]
fn another_account_learned_mid_use_asks_at_once() {
    let mut upgraded = record(Vec::new());
    upgraded.owner_known = false;
    upgraded.account = Some(EXTRA.to_owned());
    upgraded.open = Some(id(EXTRA));
    let world = World::new(upgraded, &[MAIN, EXTRA]);
    let mut host = world.start();

    host.pull_remote();

    assert_eq!(world.open(), None);
    shows_nothing_personal(&host.snapshot());
}

#[test]
fn a_host_closed_with_no_key_at_all_can_still_sign_out() {
    let world = World::signed_out(record(two()), &[MAIN, EXTRA]);
    let mut host = world.start();
    assert_eq!(world.open(), None);

    take(&mut host, json!({ "type": "sign_out_stremio" }));

    assert_eq!(world.open(), Some(ProfileId::local()));
    assert_eq!(host.snapshot().watch_progress.len(), 1);
}

/// The Library is not read with none open, so its Titles are not judged
/// unprotected either: the cache is left as it is.
#[test]
fn no_kept_title_is_evicted_with_none_open() {
    let world = World::new(record(two()), &[MAIN, EXTRA]);
    let store =
        InMemoryStore::new().holding_titles((1..=MAX_CACHED_TITLES + 3).map(cached).collect());
    store.write_profiles(&record(two())).unwrap();
    let world = World {
        store: Arc::new(store),
        ..world
    };
    let mut host = world.start();

    host.pull_remote();

    assert_eq!(world.store.persisted_titles().len(), MAX_CACHED_TITLES + 3);
}

fn play() -> Value {
    json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": "tt9000009" },
        "addon": "org.example.hidden",
        "title": { "addon": null, "id": "tt9000009", "type": "movie",
                   "name": "A Film", "poster": null },
        "stream": { "name": "1080p", "playback":
            { "kind": "direct", "url": "https://stream.example.org/x.mkv" } },
    })
}

#[test]
fn signing_in_again_as_the_profile_in_use_asks_again_and_keeps_the_push() {
    let world = World::new(record(two()), &[MAIN, EXTRA]);
    let player = Arc::new(FixturePlayer::new());
    let clock = Arc::new(FixtureClock::new().at(AT));
    let mut host = Host::new(
        world.store.clone(),
        Arc::new(FixtureFetcher::new()),
        world.secrets.clone(),
        Arc::new(FixtureProvider::new()),
        player.clone(),
        clock.clone(),
    )
    .unwrap()
    .with_stremio(world.stremio.clone());
    host.dispatch(action(json!({ "type": "choose_profile", "profile": MAIN })))
        .unwrap();
    host.sync();
    host.dispatch(action(play())).unwrap();
    player.now_reporting(Observation::playing(600.0, 3600.0));
    clock.set(AT + 10_000);
    host.sample();
    let pushed = |world: &World| {
        let calls = world.stremio.calls();
        calls.iter().filter(|call| *call == "put_library").count()
    };
    let before = pushed(&world);

    let answered = host
        .dispatch(action(json!({ "type": "sign_in_stremio",
            "email": "ada@example.org", "password": "secret" })))
        .unwrap();

    assert_eq!(world.open(), None);
    for snapshot in &answered.snapshots {
        shows_nothing_personal(snapshot);
    }
    host.sync();
    assert!(pushed(&world) > before, "the stop's push was dropped");
}

#[test]
fn a_read_that_names_nobody_or_not_main_keeps_the_list_held() {
    for read in [Vec::new(), vec![FixtureProfile::new(EXTRA)]] {
        let world = World::new(record(two()), &[MAIN, EXTRA]);
        let mut host = world.start();
        world.stremio.set_profiles(read);

        sign_in(&mut host);

        assert!(world.store.read_profiles().unwrap().list == two());
        assert_eq!(world.open(), None);
        shows_nothing_personal(&host.snapshot());
    }
}

#[test]
fn a_data_files_sign_in_after_a_sign_out_of_two_asks_and_says_so() {
    let one = World::new(record(vec![listed(MAIN, "Ada", false)]), &[MAIN]);
    // As an older version wrote it: unnamed, with the key.
    let (file, _) = one.start().export_data(None).unwrap();
    let mut file: serde_json::Value = serde_json::from_slice(file.as_bytes()).unwrap();
    file["format"] = json!(1);
    file["credentials"] = json!({ "stremioAuthKey": MAIN_KEY });
    let file = serde_json::to_vec(&file).unwrap();
    let mut seeded = record(two());
    seeded.open = Some(ProfileId::local());
    let world = World::signed_out(seeded, &[MAIN, EXTRA]);
    let mut host = world.start();

    host.import_data(&file, |_| Ok(())).unwrap();
    assert!(
        host.snapshot().profiles.is_empty(),
        "whose it is is unknown"
    );
    let published = host.pull_remote();

    assert_eq!(world.open(), None);
    let published = published.expect("the close is published");
    assert_eq!(published.open_profile, None);
    shows_nothing_personal(&published);
}

#[test]
fn a_host_closed_with_its_owner_unknown_stays_closed_once_it_is_learned() {
    let mut cut_short = record(two());
    cut_short.owner_known = false;
    let world = World::new(cut_short, &[MAIN, EXTRA]);
    let mut host = world.start();
    assert_eq!(world.open(), None);

    host.pull_remote();

    assert!(world.store.read_profiles().unwrap().owner_known);
    assert_eq!(world.open(), None);
}

#[test]
fn signing_in_with_mains_key_ends_the_need_to_sign_in_again() {
    let world = World::signed_out(record(two()), &[MAIN, EXTRA]);
    world
        .secrets
        .write(CredentialKind::ProfileAuthKey(id(EXTRA)), "fixture-extra")
        .unwrap();
    let mut host = world.start();
    assert!(host.snapshot().sign_in_again_to_switch);

    sign_in(&mut host);

    assert!(!host.snapshot().sign_in_again_to_switch);
}

#[test]
fn a_device_setting_changed_at_the_gate_keeps_the_featured_catalog() {
    let world = World::new(record(two()), &[MAIN, EXTRA]);
    let local = world.store.for_profile(&ProfileId::local());
    let mut preferences = local.read_preferences().unwrap();
    let featured: host_core::FeaturedCatalog = serde_json::from_value(json!({
        "addon": "org.example.hidden",
        "catalog": { "type": "movie", "id": "top" },
    }))
    .unwrap();
    preferences.set_featured_catalog(Some(featured.clone()));
    local.write_preferences(&preferences).unwrap();
    let mut host = world.start();

    take(
        &mut host,
        json!({ "type": "set_torrent_cache", "megabytes": 4000 }),
    );

    let kept = local.read_preferences().unwrap();
    assert_eq!(kept.featured_catalog(), Some(&featured));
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
