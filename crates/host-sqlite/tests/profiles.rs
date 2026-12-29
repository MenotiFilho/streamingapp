//! One set of data per Account profile (ADR-0063): what the `Store` seam
//! promises, asked of both its implementations.

use std::collections::BTreeSet;
use std::sync::Arc;

use host_core::{
    AccountProfile, Addon, AddonId, InMemoryStore, LanguageList, Manifest, ManifestUrl, Mode,
    Preferences, ProfileData, ProfileId, ProfileRecord, Replacement, Store, Synced, SyncedList,
    TitleCard, TitleStub, VideoRef, WatchProgress,
};
use host_sqlite::SqliteStore;

fn sqlite() -> Arc<dyn Store> {
    Arc::new(SqliteStore::open_in_memory().expect("an in-memory store opens"))
}

fn memory() -> Arc<dyn Store> {
    Arc::new(InMemoryStore::new())
}

fn profile(id: &str) -> ProfileId {
    ProfileId::parse(id).expect("a profile id")
}

fn addon(id: &str, host: &str) -> Addon {
    let manifest = Manifest::parse(&format!(
        r#"{{"id":{id:?},"name":"Example","version":"1.0.0","resources":["catalog"],
            "types":["movie"],"catalogs":[]}}"#
    ))
    .expect("the fixture manifest parses");
    let url =
        ManifestUrl::parse(&format!("https://{host}.example.org/manifest.json")).expect("a URL");
    Addon::new(url, manifest)
}

fn watch(video: &str, position: f64, updated_at: i64) -> WatchProgress {
    WatchProgress {
        video: VideoRef::parse("movie", video).expect("a Video"),
        title: TitleStub::parse(&TitleCard {
            addon: None,
            id: video.to_owned(),
            r#type: "movie".to_owned(),
            name: "Invented".to_owned(),
            poster: None,
            background: None,
            logo: None,
        })
        .expect("a Title"),
        position: Some(position),
        duration: None,
        watched: false,
        stream_addon: None,
        binge_group: None,
        dismissed: false,
        updated_at,
    }
}

/// Preferences with one profile's and one device's choice made.
fn preferences(language: &str, torrent_cache: u64) -> Preferences {
    let mut preferences = Preferences::with_subtitle_languages(
        LanguageList::parse(&[language]).expect("a language list"),
    );
    preferences.set_torrent_cache(host_core::TorrentCache::parse(torrent_cache).expect("a cache"));
    preferences
}

fn language(store: &dyn Store) -> Vec<String> {
    let preferences = store.read_preferences().expect("preferences");
    preferences
        .subtitle_languages()
        .iter()
        .map(|language| language.as_str().to_owned())
        .collect()
}

fn synced(account: &str) -> SyncedList {
    SyncedList {
        account: account.to_owned(),
        list: vec![Synced {
            id: AddonId::parse("org.example.shared").expect("an id"),
            url: ManifestUrl::parse("https://a.example.org/manifest.json").expect("a URL"),
        }],
    }
}

fn record(open: ProfileId) -> ProfileRecord {
    ProfileRecord {
        account: Some("account-one".to_owned()),
        owner_known: true,
        local_adopted: true,
        list: vec![
            AccountProfile {
                id: profile("first"),
                name: "Invented First".to_owned(),
                has_pin: true,
                can_manage_addons: true,
                main: true,
                picture: None,
            },
            AccountProfile {
                id: profile("second"),
                name: "Invented Second".to_owned(),
                has_pin: false,
                can_manage_addons: false,
                main: false,
                picture: None,
            },
        ],
        open: Some(open),
        used_here: BTreeSet::from([profile("first")]),
        addons_read: BTreeSet::from([profile("second")]),
        left_at: Some(host_core::Moment { boot: 1, millis: 2 }),
        signing_out: true,
        joining: true,
        imported: BTreeSet::from([profile("second")]),
        importing: Some(host_core::ImportJournal {
            slots: vec![(
                host_core::CredentialKind::ProfileAuthKey(profile("second")),
                true,
            )],
            owner_known: true,
            committed: false,
        }),
    }
}

fn keeps_each_profile_apart(store: Arc<dyn Store>) {
    let other = store.for_profile(&profile("second"));
    let shared_video = "tt0000001";

    let mut mine = preferences("en", 3000);
    mine.set_addon_sync(true);
    mine.set_mode(Some(Mode::Receiver));
    store.write_preferences(&mine).expect("written");
    store
        .write_addons(&[addon("org.example.shared", "a")])
        .expect("written");
    store
        .write_watch_progress(&watch(shared_video, 1.0, 10))
        .expect("written");
    store
        .write_synced_addons(Some(&synced("account-one")))
        .expect("written");

    // A profile nothing was written for holds the device's and the defaults.
    let fresh = other.read_preferences().expect("preferences");
    assert!(fresh.subtitle_languages().is_empty() && !fresh.addon_sync());
    assert_eq!(fresh.torrent_cache().megabytes(), 3000);
    assert_eq!(fresh.mode(), Some(Mode::Receiver));
    assert_eq!(other.read_addons(), Ok(Vec::new()));
    assert_eq!(other.read_watch_progress(), Ok(Vec::new()));
    assert_eq!(other.read_synced_addons(), Ok(None));

    // The same Video id and manifest id in both.
    let mut theirs = other.read_preferences().expect("preferences");
    theirs.set_subtitle_languages(LanguageList::parse(&["fr"]).expect("a list"));
    theirs.set_torrent_cache(host_core::TorrentCache::parse(4000).expect("a cache"));
    other.write_preferences(&theirs).expect("written");
    other
        .write_addons(&[addon("org.example.shared", "b")])
        .expect("written");
    other
        .write_watch_progress(&watch(shared_video, 2.0, 20))
        .expect("written");
    other.write_synced_addons(None).expect("forgotten");

    assert_eq!(language(&*store), ["en"]);
    assert_eq!(language(&*other), ["fr"]);
    let device = store.read_preferences().expect("preferences");
    assert_eq!(device.torrent_cache().megabytes(), 4000, "one device");
    assert!(device.addon_sync());
    assert_eq!(
        store.read_addons(),
        Ok(vec![addon("org.example.shared", "a")])
    );
    assert_eq!(
        other.read_addons(),
        Ok(vec![addon("org.example.shared", "b")])
    );
    assert_eq!(
        store.read_watch_progress(),
        Ok(vec![watch(shared_video, 1.0, 10)])
    );
    assert_eq!(store.read_synced_addons(), Ok(Some(synced("account-one"))));

    // Most recently written first; a tie goes by profile, then by Video.
    other
        .write_watch_progress(&watch("tt0000003", 3.0, 10))
        .expect("written");
    other
        .write_watch_progress(&watch("tt0000002", 4.0, 10))
        .expect("written");
    assert_eq!(
        store.read_all_watch_progress(),
        Ok(vec![
            (profile("second"), watch(shared_video, 2.0, 20)),
            (ProfileId::local(), watch(shared_video, 1.0, 10)),
            (profile("second"), watch("tt0000002", 4.0, 10)),
            (profile("second"), watch("tt0000003", 3.0, 10)),
        ])
    );
    other
        .replace_watch_progress(
            &[
                watch("tt0000002", 4.0, 10).video,
                watch("tt0000003", 3.0, 10).video,
            ],
            &[],
        )
        .expect("removed");

    // A removal stays in its profile too.
    other
        .replace_watch_progress(&[watch(shared_video, 2.0, 20).video], &[])
        .expect("removed");
    assert_eq!(other.read_watch_progress(), Ok(Vec::new()));
    assert_eq!(store.read_watch_progress().expect("reads").len(), 1);
}

fn replaces_several_profiles_at_once(store: Arc<dyn Store>) {
    let first = store.for_profile(&profile("first"));
    let second = store.for_profile(&profile("second"));
    let untouched = store.for_profile(&profile("third"));
    for held in [&first, &second, &untouched] {
        held.write_addons(&[addon("org.example.old", "old")])
            .expect("written");
        held.write_watch_progress(&watch("tt0000009", 9.0, 9))
            .expect("written");
    }

    let data = |id: &str, tag: &str, video: &str| ProfileData {
        profile: profile(id),
        // Its device half is not this profile's to say.
        preferences: preferences(tag, 1000),
        addons: vec![addon("org.example.new", id)],
        watch: vec![watch(video, 1.0, 10)],
    };
    store
        .replace_owner_data(&Replacement {
            cleared: Vec::new(),
            record: None,
            device: Some(preferences("de", 5000)),
            profiles: vec![
                data("first", "en", "tt0000001"),
                data("second", "fr", "tt0000002"),
            ],
            title_links: Vec::new(),
        })
        .expect("taken");

    assert_eq!(language(&*first), ["en"]);
    assert_eq!(language(&*second), ["fr"]);
    let device = store.read_preferences().expect("preferences");
    assert_eq!(device.torrent_cache().megabytes(), 5000);
    assert!(
        device.subtitle_languages().is_empty(),
        "local was not named"
    );
    assert_eq!(
        first.read_addons(),
        Ok(vec![addon("org.example.new", "first")])
    );
    assert_eq!(second.read_watch_progress().expect("reads").len(), 2);
    assert_eq!(
        untouched.read_addons(),
        Ok(vec![addon("org.example.old", "old")])
    );
}

fn keeps_the_record_and_adopts_the_local_data(store: Arc<dyn Store>) {
    assert_eq!(store.read_profiles(), Ok(ProfileRecord::default()));
    assert_eq!(ProfileRecord::default().open, Some(ProfileId::local()));

    let written = record(profile("second"));
    store.write_profiles(&written).expect("written");
    let other = store.for_profile(&profile("second"));
    assert_eq!(other.read_profiles(), Ok(written), "one record");
    let none_open = ProfileRecord {
        open: None,
        ..record(profile("second"))
    };
    store.write_profiles(&none_open).expect("written");
    assert_eq!(store.read_profiles(), Ok(none_open));

    // The profile's own preferences and Addons, one of which local holds too.
    let mut held = preferences("fr", 3000);
    held.set_audio_languages(LanguageList::parse(&["fr"]).expect("a list"));
    held.set_addon_sync(true);
    other.write_preferences(&held).expect("written");
    other
        .write_addons(&[
            addon("org.example.a", "a"),
            addon("org.example.shared", "old"),
            addon("org.example.c", "c"),
        ])
        .expect("written");
    assert_eq!(store.read_profile_ids(), Ok(vec![profile("second")]));

    store
        .write_preferences(&preferences("en", 3000))
        .expect("written");
    store
        .write_addons(&[
            addon("org.example.x", "x"),
            addon("org.example.shared", "a"),
        ])
        .expect("written");
    store
        .write_watch_progress(&watch("tt0000001", 1.0, 10))
        .expect("written");
    store
        .write_synced_addons(Some(&synced("account-one")))
        .expect("written");
    // What the profile already held stays where the local data has nothing.
    other
        .write_watch_progress(&watch("tt0000002", 2.0, 5))
        .expect("written");

    assert_eq!(
        store.read_profile_ids(),
        Ok(vec![ProfileId::local(), profile("second")])
    );

    let adopted = record(profile("second"));
    store
        .adopt_local(&profile("second"), &adopted)
        .expect("adopted");

    assert_eq!(store.read_profiles(), Ok(adopted.clone()));
    assert!(language(&*store).is_empty());
    assert_eq!(store.read_addons(), Ok(Vec::new()));
    assert_eq!(store.read_watch_progress(), Ok(Vec::new()));
    assert_eq!(store.read_synced_addons(), Ok(None));
    assert_eq!(language(&*other), ["en"]);
    // Local's Addons lead; the profile's that do not conflict follow.
    let merged = vec![
        addon("org.example.x", "x"),
        addon("org.example.shared", "a"),
        addon("org.example.a", "a"),
        addon("org.example.c", "c"),
    ];
    assert_eq!(other.read_addons(), Ok(merged.clone()));
    // Replaced as a whole: what local never set is not left behind.
    let taken = other.read_preferences().expect("preferences");
    assert!(taken.audio_languages().is_empty() && !taken.addon_sync());
    assert_eq!(store.read_profile_ids(), Ok(vec![profile("second")]));
    assert_eq!(other.read_watch_progress().expect("reads").len(), 2);
    assert_eq!(other.read_synced_addons(), Ok(Some(synced("account-one"))));

    // Again, with the local place now empty, takes nothing from the profile.
    store
        .adopt_local(&profile("second"), &adopted)
        .expect("adopted");
    assert_eq!(other.read_watch_progress().expect("reads").len(), 2);
    assert_eq!(language(&*other), ["en"]);
    assert_eq!(other.read_addons(), Ok(merged));

    // Addons alone in the local place leave the profile's preferences be.
    store
        .write_addons(&[addon("org.example.y", "y")])
        .expect("written");
    store
        .adopt_local(&profile("second"), &adopted)
        .expect("adopted");
    assert_eq!(language(&*other), ["en"]);
    assert_eq!(other.read_addons().expect("reads").len(), 5);

    // Adopting into the local profile moves and removes nothing.
    store
        .write_addons(&[addon("org.example.y", "y")])
        .expect("written");
    store
        .adopt_local(&ProfileId::local(), &adopted)
        .expect("adopted");
    assert_eq!(store.read_addons(), Ok(vec![addon("org.example.y", "y")]));
}

#[test]
fn sqlite_keeps_each_profile_apart() {
    keeps_each_profile_apart(sqlite());
}

#[test]
fn memory_keeps_each_profile_apart() {
    keeps_each_profile_apart(memory());
}

#[test]
fn sqlite_replaces_several_profiles_at_once() {
    replaces_several_profiles_at_once(sqlite());
}

#[test]
fn memory_replaces_several_profiles_at_once() {
    replaces_several_profiles_at_once(memory());
}

#[test]
fn sqlite_keeps_the_record_and_adopts_the_local_data() {
    keeps_the_record_and_adopts_the_local_data(sqlite());
}

#[test]
fn memory_keeps_the_record_and_adopts_the_local_data() {
    keeps_the_record_and_adopts_the_local_data(memory());
}

#[test]
fn a_replacement_refused_at_the_second_profile_changes_neither() {
    let store = sqlite();
    let data = |id: &str, addons: Vec<Addon>| ProfileData {
        profile: profile(id),
        preferences: preferences("en", 1000),
        addons,
        watch: vec![watch("tt0000001", 1.0, 10)],
    };
    let twice = vec![addon("org.example.a", "a"), addon("org.example.a", "b")];

    let refused = store.replace_owner_data(&Replacement {
        cleared: Vec::new(),
        record: None,
        device: Some(preferences("en", 5000)),
        profiles: vec![data("first", Vec::new()), data("second", twice)],
        title_links: Vec::new(),
    });

    assert!(refused.is_err());
    assert_eq!(store.read_preferences(), Ok(Preferences::new()));
    assert_eq!(store.read_all_watch_progress(), Ok(Vec::new()));
}

#[test]
fn the_record_is_still_there_after_a_restart() {
    let directory = tempfile::tempdir().expect("a temporary directory is available");
    let path = directory.path().join("host.sqlite3");
    let written = record(profile("first"));
    SqliteStore::open(&path)
        .expect("opens")
        .write_profiles(&written)
        .expect("written");

    let reopened = SqliteStore::open(&path).expect("reopens");

    assert_eq!(reopened.read_profiles(), Ok(written));
}

#[test]
fn the_record_shows_no_name_and_no_account_when_printed() {
    let printed = format!("{:?}", record(profile("first")));

    assert!(!printed.contains("Invented") && !printed.contains("account-one"));
}

#[test]
fn a_profile_id_is_short_plain_text() {
    assert_eq!(profile("0123456789abcdef01234567").as_str().len(), 24);
    assert_eq!(ProfileId::local().as_str(), "local");
    for unusable in ["", "with space", &"a".repeat(65)] {
        assert!(ProfileId::parse(unusable).is_none(), "{unusable:?}");
    }
}
