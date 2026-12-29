//! The Data file: the owner's data taken out to a file and brought back
//! (ADR-0055). Every address and key here is invented and carries `MARKER`, so
//! that one search says whether any of them got somewhere they must not.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use host_core::{
    Action, Addon, AddonId, CatalogRef, CredentialKind, DataFile, DataFileError, Exported,
    FeaturedCatalog, FixtureClock, FixtureFetcher, FixturePlayer, FixtureProvider, Host,
    InMemorySecretStore, InMemoryStore, LanguageList, Manifest, ManifestUrl, Preferences,
    SecretBackend, SecretError, SecretStore, Store, StreamBuffer, SubtitleColor, SubtitleScale,
    Telling, TitleCard, TitleLink, TitleStub, TorrentCache, UpNextPlayback, VideoRef,
    WatchProgress, ACTION_VERSION, MAX_DATA_FILE_BYTES,
};
use serde_json::{json, Value};

const MARKER: &str = "Zx9MARKER";
const ADDRESS: &str = "https://a.example.org/Zx9MARKER-config/manifest.json";
const SECOND: &str = "https://b.example.org/Zx9MARKER-other/manifest.json";
const TMDB: &str = "tmdbZx9MARKER";
const AUTH: &str = "authZx9MARKER";

fn addon(id: &str, url: &str) -> Addon {
    let manifest = Manifest::parse(&format!(
        r#"{{"id":"{id}","name":"{id}","version":"1.0.0",
             "resources":["stream",{{"name":"meta","types":["movie"],"idPrefixes":["tt"]}}],
             "types":["movie","series"],
             "catalogs":[{{"type":"movie","id":"top","name":"Top",
                          "extra":[{{"name":"genre","isRequired":true,"options":["Action"]}}]}}]}}"#
    ))
    .expect("the manifest parses");
    Addon::new(ManifestUrl::parse(url).expect("a URL"), manifest)
}

fn preferences() -> Preferences {
    let mut preferences = Preferences::new();
    preferences.set_subtitle_languages(LanguageList::parse(&["pt-BR", "en"]).unwrap());
    preferences.set_audio_languages(LanguageList::parse(&["ja"]).unwrap());
    preferences.set_subtitle_color(SubtitleColor::parse("#FFFF00").unwrap());
    preferences.set_subtitle_scale(SubtitleScale::parse(1.5).unwrap());
    preferences.set_stream_buffer(StreamBuffer::parse(60, 128).unwrap());
    preferences.set_torrent_cache(TorrentCache::parse(4000).unwrap());
    preferences.set_up_next_playback(UpNextPlayback::Picker);
    preferences.set_autoplay(false);
    preferences.set_arm_enabled(false);
    preferences.set_show_addon_text(true);
    preferences.set_show_cast(false);
    preferences.set_show_more_like_this(false);
    preferences.set_featured_catalog(Some(FeaturedCatalog {
        addon: AddonId::parse("org.example.a").unwrap(),
        catalog: CatalogRef::parse("movie", "top").unwrap(),
    }));
    preferences
}

fn watched(video: &str, position: f64, at: i64) -> WatchProgress {
    let title = video.split(':').next().unwrap();
    let stub = TitleStub::parse(&TitleCard {
        addon: Some(AddonId::parse("org.example.a").unwrap()),
        id: title.to_owned(),
        r#type: "movie".to_owned(),
        name: format!("Film {title}"),
        poster: Some("https://images.example.org/p.jpg".to_owned()),
        background: None,
        logo: None,
    })
    .unwrap();
    let mut entry = WatchProgress::starting(
        VideoRef::parse("movie", video).unwrap(),
        stub,
        Some(position),
        at,
    );
    entry.duration = Some(6000.0);
    entry
}

fn link(source: &str, tmdb_id: u32) -> TitleLink {
    TitleLink {
        r#type: "movie".to_owned(),
        source_id: source.to_owned(),
        tmdb_id,
        tmdb_season: None,
    }
}

/// A store holding something of everything the file carries.
fn full_store() -> InMemoryStore {
    let mut dismissed = watched("tt0000002", 0.0, 2_000);
    dismissed.position = None;
    dismissed.dismissed = true;
    InMemoryStore::holding(preferences())
        .holding_addons(vec![
            addon("org.example.b", SECOND).with_enabled(false),
            addon("org.example.a", ADDRESS),
        ])
        .holding_watch(vec![watched("tt0000001", 100.0, 3_000), dismissed])
        .holding_title_links(vec![link("tt0000001", 11)])
}

fn secrets_holding(tmdb: &str, auth: &str) -> Arc<InMemorySecretStore> {
    let secrets = InMemorySecretStore::backed_by(SecretBackend::Keyring);
    secrets.write(CredentialKind::TmdbKey, tmdb).unwrap();
    secrets.write(CredentialKind::StremioAuthKey, auth).unwrap();
    Arc::new(secrets)
}

struct Fixture {
    host: Host,
    store: Arc<InMemoryStore>,
    player: Arc<FixturePlayer>,
}

fn fixture_with(store: InMemoryStore, secrets: Arc<dyn SecretStore>) -> Fixture {
    let store = Arc::new(store);
    let player = Arc::new(FixturePlayer::new());
    let host = Host::new(
        store.clone() as Arc<dyn Store>,
        Arc::new(FixtureFetcher::new()),
        secrets,
        Arc::new(FixtureProvider::new()),
        player.clone(),
        Arc::new(FixtureClock::new().at(10_000)),
    )
    .expect("a Host over a store starts")
    .with_version("9.9.9");
    Fixture {
        host,
        store,
        player,
    }
}

fn fixture(store: InMemoryStore) -> Fixture {
    fixture_with(
        store,
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
    )
}

fn source() -> Fixture {
    fixture_with(full_store(), secrets_holding(TMDB, AUTH))
}

fn unnamed(host: &Host) -> Vec<u8> {
    let (file, _) = host.export_data(None).expect("exporting works");
    file.as_bytes().to_vec()
}

/// Today's unnamed file; with the keys, one of the first format as an older
/// version wrote it.
fn exported(with_credentials: bool) -> Vec<u8> {
    let file = unnamed(&source().host);
    if !with_credentials {
        return file;
    }
    let mut file: Value = serde_json::from_slice(&file).unwrap();
    file["format"] = json!(1);
    file["credentials"] = json!({ "tmdbKey": TMDB, "stremioAuthKey": AUTH });
    serde_json::to_vec(&file).unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The exported file, changed by a test before it is brought back.
fn tampered(change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut file: Value = serde_json::from_slice(&exported(false)).unwrap();
    change(&mut file);
    serde_json::to_vec(&file).unwrap()
}

fn import(host: &mut Host, file: &[u8]) -> Result<host_core::Snapshot, DataFileError> {
    host.import_data(file, |_| Ok(()))
        .map(|imported| imported.snapshot)
}

#[test]
fn a_round_trip_over_an_empty_host_gives_the_same_data_without_a_restart() {
    let original = source().host.snapshot();
    let mut empty = fixture(InMemoryStore::new());
    let before = empty.host.snapshot().revision;

    let published = import(&mut empty.host, &exported(false)).expect("the file is taken");

    assert_eq!(published.revision, before + 1);
    assert_eq!(published.preferences, original.preferences);
    assert_eq!(published.addons, original.addons);
    assert_eq!(published.watch_progress, original.watch_progress);
    assert_eq!(published.continue_watching, original.continue_watching);
    assert_eq!(empty.store.persisted(), preferences());
    assert_eq!(
        empty.store.persisted_addons(),
        full_store().read_addons().unwrap()
    );
    assert_eq!(
        empty.store.read_watch_progress().unwrap(),
        full_store().read_watch_progress().unwrap()
    );
    assert_eq!(
        empty.store.persisted_title_links(),
        vec![link("tt0000001", 11)]
    );
    assert!(empty
        .player
        .tellings()
        .contains(&Telling::SubtitleLanguages(
            preferences().subtitle_languages().clone()
        )));
}

#[test]
fn a_file_written_before_the_title_row_preferences_leaves_both_rows_on() {
    let file = tampered(|file| {
        let preferences = file["preferences"].as_object_mut().unwrap();
        preferences.remove("showCast").expect("the file names it");
        preferences
            .remove("showMoreLikeThis")
            .expect("the file names it");
    });
    let mut empty = fixture(InMemoryStore::new());

    let published = import(&mut empty.host, &file).expect("the file is taken");

    assert!(published.preferences.show_cast);
    assert!(published.preferences.show_more_like_this);
}

#[test]
fn the_summary_says_what_the_file_carries_before_anything_is_written() {
    let summary = DataFile::parse(&exported(false)).unwrap().summary();
    assert_eq!((summary.addons, summary.videos), (2, 2));
    assert!(!summary.tmdb_key && !summary.stremio_sign_in);
    assert_eq!(summary.exported_at, 10_000);
    assert_eq!(summary.app_version, "9.9.9");

    let summary = DataFile::parse(&exported(true)).unwrap().summary();
    assert!(summary.tmdb_key && summary.stremio_sign_in);
}

/// A secret store that counts its reads and can refuse one write.
struct Watched {
    inner: Arc<InMemorySecretStore>,
    reads: AtomicUsize,
    refuses: Mutex<Option<CredentialKind>>,
}

impl Watched {
    fn over(inner: Arc<InMemorySecretStore>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            reads: AtomicUsize::new(0),
            refuses: Mutex::new(None),
        })
    }
}

impl SecretStore for Watched {
    fn backend(&self) -> SecretBackend {
        self.inner.backend()
    }

    fn write(&self, credential: CredentialKind, value: &str) -> Result<(), SecretError> {
        if *self.refuses.lock().unwrap() == Some(credential) {
            return Err(SecretError::Write {
                detail: "refused".to_owned(),
            });
        }
        self.inner.write(credential, value)
    }

    fn read(&self, credential: CredentialKind) -> Result<Option<String>, SecretError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read(credential)
    }

    fn remove(&self, credential: CredentialKind) -> Result<(), SecretError> {
        self.inner.remove(credential)
    }
}

#[test]
fn without_the_option_no_credential_is_read_or_written() {
    let secrets = Watched::over(secrets_holding(TMDB, AUTH));
    let host = fixture_with(full_store(), secrets.clone()).host;
    let at_startup = secrets.reads.load(Ordering::SeqCst);

    let file = text(host.export_data(None).unwrap().0.as_bytes());

    assert!(!file.contains(TMDB) && !file.contains(AUTH));
    assert!(!file.contains("credentials"));
    assert_eq!(secrets.reads.load(Ordering::SeqCst), at_startup);
}

#[test]
fn the_credentials_replace_the_held_ones_only_when_the_file_carries_them() {
    let secrets = secrets_holding("held-key", "held-auth");
    let mut host = fixture_with(InMemoryStore::new(), secrets.clone()).host;

    import(&mut host, &exported(false)).unwrap();
    assert_eq!(
        secrets.read(CredentialKind::TmdbKey).unwrap().as_deref(),
        Some("held-key")
    );

    import(&mut host, &exported(true)).unwrap();
    assert_eq!(
        secrets.read(CredentialKind::TmdbKey).unwrap().as_deref(),
        Some(TMDB)
    );
    assert_eq!(
        secrets
            .read(CredentialKind::StremioAuthKey)
            .unwrap()
            .as_deref(),
        Some(AUTH)
    );

    let mut bare = fixture(InMemoryStore::new()).host;
    assert!(!bare.snapshot().protection.tmdb_held);
    let published = import(&mut bare, &exported(true)).unwrap();
    assert!(published.protection.tmdb_held && published.protection.stremio_held);
}

#[test]
fn watch_progress_is_merged_and_the_newest_of_each_video_wins() {
    let mut fixture = fixture(
        InMemoryStore::new()
            .holding_watch(vec![
                watched("tt0000001", 999.0, 9_000),
                watched("tt0000002", 50.0, 1_000),
                watched("tt0000003", 70.0, 500),
            ])
            .holding_title_links(vec![link("tt0000001", 99)]),
    );

    let mut file = source()
        .host
        .export_data(None)
        .unwrap()
        .0
        .as_bytes()
        .to_vec();
    let mut value: Value = serde_json::from_slice(&file).unwrap();
    value["titleLinks"].as_array_mut().unwrap().push(json!({
        "type": "movie", "sourceId": "tt0000005", "tmdbId": 55, "tmdbSeason": null
    }));
    file = serde_json::to_vec(&value).unwrap();

    import(&mut fixture.host, &file).unwrap();

    let held = fixture.store.read_watch_progress().unwrap();
    let ids: Vec<&str> = held.iter().map(|entry| entry.video.id.as_str()).collect();
    assert_eq!(ids, ["tt0000001", "tt0000002", "tt0000003"]);
    assert_eq!(held[0].position, Some(999.0), "watched here since");
    assert!(held[1].dismissed, "the file's newer removal wins");
    assert_eq!(
        fixture.store.persisted_title_links(),
        vec![link("tt0000001", 99), link("tt0000005", 55)]
    );
    assert_eq!(fixture.host.snapshot().watch_progress.len(), 3);
}

/// The import is refused as `expected`, and nothing was touched.
fn refused(file: &[u8], expected: DataFileError) {
    let mut fixture = fixture(InMemoryStore::new());
    let before = fixture.host.snapshot();

    let error = fixture
        .host
        .import_data(file, |_| panic!("a refused file leaves no copy behind"))
        .expect_err("the file is refused");

    assert_eq!(error, expected);
    assert!(!error.to_string().contains(MARKER), "{error}");
    assert!(!format!("{error:?}").contains(MARKER));
    assert_eq!(fixture.host.snapshot(), before);
    assert_eq!(fixture.store.persisted_addons(), Vec::<Addon>::new());
}

fn invalid(field: &str) -> DataFileError {
    DataFileError::Invalid {
        field: field.to_owned(),
    }
}

#[test]
fn a_file_that_is_not_ours_is_newer_or_is_too_large_changes_nothing() {
    refused(b"not json Zx9MARKER", DataFileError::NotOurs);
    refused(br#"{"format":1}"#, DataFileError::NotOurs);
    refused(
        &tampered(|file| file["kind"] = json!("something else")),
        DataFileError::NotOurs,
    );
    refused(
        &tampered(|file| file["format"] = json!(3)),
        DataFileError::NewerFormat {
            format: 3,
            supported: 2,
        },
    );
    refused(
        &vec![b' '; MAX_DATA_FILE_BYTES + 1],
        DataFileError::TooLarge {
            limit: MAX_DATA_FILE_BYTES,
        },
    );
}

#[test]
fn what_an_action_would_refuse_the_file_is_refused_for_naming_the_field_only() {
    refused(
        &tampered(|file| file["addons"][1]["url"] = json!(format!("ftp://{MARKER}"))),
        invalid("addons[1].url"),
    );
    refused(
        &tampered(|file| file["addons"][0]["manifest"]["id"] = json!(format!("{MARKER} x"))),
        invalid("addons[0].manifest"),
    );
    refused(
        &tampered(|file| {
            let first = file["addons"][0].clone();
            file["addons"].as_array_mut().unwrap().push(first);
        }),
        invalid("addons[2]"),
    );
    refused(
        &tampered(|file| file["preferences"]["subtitleScale"] = json!(50)),
        invalid("preferences.subtitleScale"),
    );
    refused(
        &tampered(|file| file["preferences"]["subtitleLanguages"] = json!([MARKER])),
        invalid("preferences.subtitleLanguages"),
    );
    refused(
        &tampered(|file| {
            file["preferences"]["featuredCatalog"]["catalog"]["id"] = json!(format!("{MARKER} x"))
        }),
        invalid("preferences.featuredCatalog"),
    );
    refused(
        &tampered(|file| file["preferences"]["torrentCache"] = json!(MARKER)),
        invalid("preferences"),
    );
    refused(
        &tampered(|file| file["watchProgress"][0]["video"]["id"] = json!(format!("{MARKER} x"))),
        invalid("watchProgress[0].video"),
    );
    refused(
        &tampered(|file| file["watchProgress"][0]["title"]["id"] = json!("")),
        invalid("watchProgress[0].title"),
    );
    refused(
        &tampered(|file| file["watchProgress"][0]["updatedAt"] = json!(i64::MAX)),
        invalid("watchProgress[0].updatedAt"),
    );
    refused(
        &tampered(|file| file["titleLinks"][0]["tmdbId"] = json!(0)),
        invalid("titleLinks[0]"),
    );
    refused(
        &tampered(|file| file["addons"] = json!(vec![0; 1025])),
        invalid("addons"),
    );
    refused(
        &tampered(|file| {
            file.as_object_mut().unwrap().remove("watchProgress");
        }),
        invalid("watchProgress"),
    );
    refused(
        &tampered(|file| file["credentials"] = json!({ "tmdbKey": format!("{MARKER} x") })),
        invalid("credentials.tmdbKey"),
    );
}

#[test]
fn a_copy_of_what_was_there_is_left_first_without_the_credentials() {
    let mut fixture = fixture_with(full_store(), secrets_holding(TMDB, AUTH));
    let store = fixture.store.clone();
    let mut kept: Vec<u8> = Vec::new();

    fixture
        .host
        .import_data(&tampered(|file| file["addons"] = json!([])), |copy| {
            assert_eq!(store.persisted_addons().len(), 2, "before anything moves");
            kept = copy.as_bytes().to_vec();
            Ok(())
        })
        .unwrap();

    assert!(fixture.store.persisted_addons().is_empty());
    assert!(!text(&kept).contains(TMDB) && !text(&kept).contains(AUTH));
    assert_eq!(DataFile::parse(&kept).unwrap().summary().addons, 2);
}

#[test]
fn a_copy_that_cannot_be_written_changes_nothing() {
    let mut fixture = fixture(InMemoryStore::new());

    let error = fixture
        .host
        .import_data(&exported(false), |_| {
            Err(std::io::ErrorKind::StorageFull.into())
        })
        .unwrap_err();

    assert!(matches!(error, DataFileError::Copy { .. }));
    assert!(fixture.store.persisted_addons().is_empty());
}

#[test]
fn a_store_that_fails_midway_leaves_the_host_as_it_was_credentials_and_all() {
    let secrets = secrets_holding("held-key", "held-auth");
    secrets.remove(CredentialKind::StremioAuthKey).unwrap();
    let store = InMemoryStore::new();
    store.failing_replacement();
    let mut fixture = fixture_with(store, secrets.clone());
    let before = fixture.host.snapshot();

    let error = import(&mut fixture.host, &exported(true)).unwrap_err();

    assert!(matches!(error, DataFileError::Store { .. }));
    assert_eq!(fixture.host.snapshot(), before);
    assert!(fixture.store.persisted_addons().is_empty());
    assert_eq!(
        secrets.read(CredentialKind::TmdbKey).unwrap().as_deref(),
        Some("held-key")
    );
    assert_eq!(secrets.read(CredentialKind::StremioAuthKey).unwrap(), None);
}

#[test]
fn a_credential_that_cannot_be_kept_undoes_the_one_before_it() {
    let inner = secrets_holding("held-key", "held-auth");
    let secrets = Watched::over(inner.clone());
    *secrets.refuses.lock().unwrap() = Some(CredentialKind::StremioAuthKey);
    let mut fixture = fixture_with(InMemoryStore::new(), secrets);

    let error = import(&mut fixture.host, &exported(true)).unwrap_err();

    assert!(matches!(error, DataFileError::Secret { .. }));
    assert!(fixture.store.persisted_addons().is_empty());
    assert_eq!(
        inner.read(CredentialKind::TmdbKey).unwrap().as_deref(),
        Some("held-key")
    );
}

#[test]
fn nothing_is_imported_while_something_plays() {
    let mut fixture =
        fixture(InMemoryStore::new().holding_addons(vec![addon("org.example.a", ADDRESS)]));
    let play = json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": "tt0000001" },
        "addon": "org.example.a",
        "title": {
            "addon": "org.example.a", "id": "tt0000001", "type": "movie", "name": "Film",
            "poster": null, "background": null, "logo": null,
        },
        "stream": { "name": "x", "playback": { "kind": "direct", "url": "https://s.example.org/v.mkv" } },
    });
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{play}}}"#);
    fixture
        .host
        .dispatch(Action::parse(&envelope).unwrap())
        .unwrap();

    let error = fixture
        .host
        .import_data(&exported(false), |_| panic!("nothing is copied"))
        .unwrap_err();

    assert_eq!(error, DataFileError::Playing);
    assert_eq!(fixture.store.persisted_addons().len(), 1);
}

#[test]
fn neither_half_is_an_action_so_no_client_can_ask_over_the_wire() {
    for name in ["export_data", "import_data", "export", "import"] {
        let envelope =
            format!(r#"{{"version":{ACTION_VERSION},"action":{{"type":"{name}","path":"x"}}}}"#);
        assert!(Action::parse(&envelope).is_err(), "{name} is not an Action");
    }
}

/// Every log line's fields, as one string.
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
fn no_address_or_credential_reaches_a_snapshot_a_log_line_or_debug() {
    // Global, not scoped: a callsite another test's thread reached first would
    // stay switched off for a scoped one.
    let lines = Lines::default();
    tracing::subscriber::set_global_default(lines.clone()).expect("the only subscriber");

    let file: Vec<u8> = exported(true);
    let mut fixture = fixture(InMemoryStore::new());
    let published = import(&mut fixture.host, &file).unwrap();

    assert!(!serde_json::to_string(&published).unwrap().contains(MARKER));
    let parsed = DataFile::parse(&file).unwrap();
    assert!(!format!("{parsed:?}").contains(MARKER));
    let copy: Exported = fixture.host.export_data(None).unwrap().0;
    assert!(!format!("{copy:?}").contains(MARKER));

    let lines = lines.0.lock().unwrap();
    assert!(lines.contains("addons=2"), "{lines}");
    assert!(!lines.contains(MARKER), "{lines}");
}

#[test]
fn the_list_at_the_last_addon_sync_is_not_in_the_file() {
    let store = full_store();
    store
        .write_synced_addons(Some(&host_core::SyncedList {
            account: "user-1".to_owned(),
            list: vec![host_core::Synced {
                id: host_core::AddonId::parse("org.example.synced").unwrap(),
                url: ManifestUrl::parse("https://synced.example.org/manifest.json").unwrap(),
            }],
        }))
        .unwrap();

    let file = text(fixture(store).host.export_data(None).unwrap().0.as_bytes());

    assert!(!file.contains("synced.example.org"));
}
