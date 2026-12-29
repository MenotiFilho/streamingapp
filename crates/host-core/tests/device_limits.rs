//! What a device can take (ADR-0058 §3): the shell tells the Host, and no
//! stored preference, Action or Data file goes above it. A Host told nothing is
//! a computer, and keeps what it always had.

use std::sync::Arc;

use host_core::{
    Action, ActionError, Addon, AddonProvider, DeviceLimits, FixtureClock, FixtureFetcher,
    FixturePlayer, FixtureTorrentEngine, Host, InMemorySecretStore, InMemoryStore, Manifest,
    ManifestUrl, Preferences, SecretBackend, Store, StreamBuffer, Telling, TitleCard, TitleStub,
    TorrentCache, TorrentLimits, VideoRef, WatchProgress, ACTION_VERSION,
};

/// What Android reports on a stick sold with 1 GB, and on one sold with 2 GB.
const ONE_GB_STICK: u64 = 967_000_000;
const TWO_GB_STICK: u64 = 1_900_000_000;

const CINEMETA: &str = "https://v3-cinemeta.strem.io/manifest.json";
const CINEMETA_SERIES: &str = "https://v3-cinemeta.strem.io/meta/series/tt0903747.json";
const CINEMETA_MANIFEST: &str = include_str!("fixtures/cinemeta-manifest.json");
const SERIES_BODY: &str = include_str!("fixtures/cinemeta-meta-series.json");

struct Device {
    host: Host,
    store: Arc<InMemoryStore>,
    player: Arc<FixturePlayer>,
    engine: Arc<FixtureTorrentEngine>,
    fetcher: Arc<FixtureFetcher>,
}

fn host_over(store: InMemoryStore, limits: Option<DeviceLimits>) -> Device {
    let store = Arc::new(store);
    let player = Arc::new(FixturePlayer::new());
    let engine = Arc::new(FixtureTorrentEngine::new());
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(CINEMETA, CINEMETA_MANIFEST)
            .serving(CINEMETA_SERIES, SERIES_BODY),
    );
    let mut host = Host::new(
        store.clone() as Arc<dyn Store>,
        fetcher.clone(),
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::File)),
        Arc::new(AddonProvider::new(fetcher.clone())),
        player.clone(),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host over a store starts");
    if let Some(limits) = limits {
        host = host.with_device_limits(limits);
    }
    let host = host.with_torrent_engine(engine.clone());
    Device {
        host,
        store,
        player,
        engine,
        fetcher,
    }
}

fn one_gb(store: InMemoryStore) -> Device {
    host_over(store, Some(DeviceLimits::for_memory(ONE_GB_STICK)))
}

fn holding(buffer_megabytes: u64, cache_megabytes: u64) -> InMemoryStore {
    let mut preferences = Preferences::new();
    preferences.set_stream_buffer(StreamBuffer::parse(300, buffer_megabytes).unwrap());
    preferences.set_torrent_cache(TorrentCache::parse(cache_megabytes).unwrap());
    InMemoryStore::holding(preferences)
}

fn dispatch(host: &mut Host, body: &str) -> Result<(), ActionError> {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    host.dispatch(Action::parse(&envelope).expect("an Action"))
        .map(drop)
}

/// The Stream buffer's and the Torrent cache's megabytes, as published.
fn sizes(host: &Host) -> (u64, u64) {
    let preferences = host.snapshot().preferences;
    (
        preferences.stream_buffer.megabytes(),
        preferences.torrent_cache.megabytes(),
    )
}

fn told(buffer_megabytes: u64, cache_megabytes: u64) -> TorrentLimits {
    TorrentLimits::from_preferences(
        StreamBuffer::parse(300, buffer_megabytes).unwrap(),
        TorrentCache::parse(cache_megabytes).unwrap(),
    )
}

#[test]
fn a_device_sold_with_one_gigabyte_takes_the_small_row_and_two_the_large() {
    let small = DeviceLimits::for_memory(ONE_GB_STICK);
    assert_eq!(
        (
            small.stream_buffer_megabytes(),
            small.torrent_cache_megabytes()
        ),
        (64, 256)
    );
    let large = DeviceLimits::for_memory(TWO_GB_STICK);
    assert_eq!(
        (
            large.stream_buffer_megabytes(),
            large.torrent_cache_megabytes()
        ),
        (128, 512)
    );
}

#[test]
fn a_new_device_starts_at_its_limits_and_says_so() {
    let device = one_gb(InMemoryStore::new());

    assert_eq!(sizes(&device.host), (64, 256));
    assert_eq!(
        device.host.snapshot().preferences.ceilings,
        Some(DeviceLimits::for_memory(ONE_GB_STICK))
    );
    assert_eq!(device.engine.limits().last(), Some(&told(64, 256)));
    assert_eq!(
        device
            .player
            .tellings()
            .iter()
            .rev()
            .find(|telling| matches!(telling, Telling::StreamBuffer(_))),
        Some(&Telling::StreamBuffer(
            StreamBuffer::parse(300, 64).unwrap()
        ))
    );
}

#[test]
fn a_stored_preference_above_the_ceiling_is_brought_down_and_one_below_stays() {
    let device = one_gb(holding(2048, 32000));
    assert_eq!(sizes(&device.host), (64, 256));

    let device = host_over(
        holding(64, 256),
        Some(DeviceLimits::for_memory(TWO_GB_STICK)),
    );
    assert_eq!(sizes(&device.host), (64, 256));
}

#[test]
fn an_action_above_the_ceiling_is_refused_in_words_and_changes_nothing() {
    let mut device = one_gb(InMemoryStore::new());
    let engine_told = device.engine.limits().len();

    let buffer = dispatch(
        &mut device.host,
        r#"{"type":"set_stream_buffer","seconds":300,"megabytes":128}"#,
    )
    .expect_err("above the ceiling");
    let cache = dispatch(
        &mut device.host,
        r#"{"type":"set_torrent_cache","megabytes":512}"#,
    )
    .expect_err("above the ceiling");

    assert_eq!(buffer.kind(), "invalid_stream_buffer");
    assert!(buffer.to_string().contains("at most 64 MB"), "{buffer}");
    assert_eq!(cache.kind(), "invalid_torrent_cache");
    assert!(cache.to_string().contains("at most 256 MB"), "{cache}");
    assert_eq!(sizes(&device.host), (64, 256));
    assert_eq!(device.engine.limits().len(), engine_told);
}

#[test]
fn an_imported_data_file_cannot_go_above_the_ceiling() {
    let computer = host_over(holding(2048, 32000), None);
    let file = computer.host.export_data(None).expect("a Data file");
    let mut device = one_gb(InMemoryStore::new());

    let published = device
        .host
        .import_data(file.0.as_bytes(), |_| Ok(()))
        .expect("the file is taken");

    assert_eq!(published.snapshot.preferences.stream_buffer.megabytes(), 64);
    assert_eq!(
        published.snapshot.preferences.torrent_cache.megabytes(),
        256
    );
    assert_eq!(device.store.persisted().stream_buffer().megabytes(), 64);
    assert_eq!(device.store.persisted().torrent_cache().megabytes(), 256);
    assert_eq!(device.engine.limits().last(), Some(&told(64, 256)));
}

#[test]
fn a_host_told_nothing_keeps_its_defaults_and_publishes_no_ceiling() {
    let mut computer = host_over(InMemoryStore::new(), None);

    assert_eq!(sizes(&computer.host), (512, 2000));
    assert_eq!(computer.host.snapshot().preferences.ceilings, None);
    dispatch(
        &mut computer.host,
        r#"{"type":"set_torrent_cache","megabytes":32000}"#,
    )
    .expect("a computer takes the whole range");
}

fn a_finished_episode() -> InMemoryStore {
    let title = TitleStub::parse(&TitleCard {
        addon: None,
        id: "tt0903747".to_owned(),
        r#type: "series".to_owned(),
        name: "Series".to_owned(),
        poster: None,
        background: None,
        logo: None,
    })
    .unwrap();
    let mut watched = WatchProgress::starting(
        VideoRef::parse("series", "tt0903747:1:1").unwrap(),
        title,
        Some(100.0),
        500,
    );
    watched.duration = Some(100.0);
    watched.watched = true;
    InMemoryStore::new()
        .holding_addons(vec![Addon::new(
            ManifestUrl::parse(CINEMETA).unwrap(),
            Manifest::parse(CINEMETA_MANIFEST).unwrap(),
        )])
        .holding_watch(vec![watched])
}

const PLAY: &str = r#"{"type":"play_stream","video":{"type":"movie","id":"tt0133093"},
    "addon":"community.aiostreams",
    "title":{"addon":"com.linvo.cinemeta","id":"tt0133093","type":"movie","name":"A film"},
    "stream":{"name":"1080p","playback":{"kind":"direct","url":"https://stream.example.org/v"}}}"#;

fn read_ahead_asked(device: &Device) -> bool {
    device
        .fetcher
        .asked()
        .iter()
        .any(|url| url == CINEMETA_SERIES)
}

#[test]
fn a_device_reads_no_title_ahead_while_something_plays() {
    let mut device = one_gb(a_finished_episode());
    dispatch(&mut device.host, PLAY).expect("a Stream plays");

    device.host.drain();
    assert!(!read_ahead_asked(&device));

    dispatch(&mut device.host, r#"{"type":"stop_playback"}"#).expect("a stop");
    device.host.drain();
    assert!(read_ahead_asked(&device), "held, not dropped");
}

#[test]
fn a_computer_reads_ahead_while_something_plays() {
    let mut computer = host_over(a_finished_episode(), None);
    dispatch(&mut computer.host, PLAY).expect("a Stream plays");

    computer.host.drain();

    assert!(read_ahead_asked(&computer));
}
