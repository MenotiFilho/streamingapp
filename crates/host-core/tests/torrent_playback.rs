//! A torrent Stream played the way a client plays any Stream, driven through
//! the Action surface and the fakes at the Host's seams: `FixtureTorrentEngine`
//! for the engine, `FixturePlayer` for mpv, `FixturePreviewer` for the Seek
//! preview, `FixtureClock` for time (ADR-0042 §2, §6). No swarm is ever joined.
//!
//! What is decided here is when the Host asks the engine to `serve` a torrent
//! (before the Player is told to open, on every path that opens a Stream, and
//! never to list one), when it lets a torrent go, and that no loopback URL is
//! ever published.

use std::sync::Arc;

use host_core::{
    Action, ActionError, Chapter, ChapterStep, FailureKind, FixtureClock, FixtureFetcher,
    FixturePlayer, FixturePreviewer, FixtureProvider, FixtureTorrentEngine, Host,
    InMemorySecretStore, InMemoryStore, InfoHash, Observation, Playback, PlaybackError,
    PlaybackState, Previewer, SecretBackend, ServeHints, ServeRequest, Store, Stream, Telling,
    TorrentEngine, TorrentPhase, TorrentReport, TorrentStatus, Track, TrackId, TrackKind,
    ACTION_VERSION,
};

const SERIES: &str = "https://series.example.org/manifest.json";
const SERIES_ID: &str = "org.example.series";
const META_URL: &str = "https://series.example.org/meta/series/tt0903747.json";
const SERIES_META: &str = include_str!("fixtures/cinemeta-meta-series.json");

const HASH: &str = "61065ea115b7cc3e8db9fb5ab1f6f327f08bd1c9";
const OTHER_HASH: &str = "c12fe1c06bba254a9dc9f519b335aa7c1367a88a";
const DIRECT: &str = "https://stream.example.org/v/tt0903747-1-1.mkv";

/// 2026-11-17 00:00:00 UTC: after every air date the fixture lists.
const NOW: i64 = 1_794_873_600_000;

/// The loopback URL a fixture engine answers with, whatever it is: the tests
/// look for this prefix, never for a particular token.
const LOOPBACK: &str = "http://127.0.0.1:9/fixture-token/";

fn action(body: &serde_json::Value) -> Action {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    Action::parse(&envelope).unwrap_or_else(|error| panic!("{envelope} should parse: {error}"))
}

fn direct(name: &str, url: &str) -> Stream {
    Stream {
        name: Some(name.to_owned()),
        description: None,
        playback: Playback::Direct {
            url: url.to_owned(),
        },
        warnings: Vec::new(),
        filename: None,
        binge_group: None,
        video_size: None,
    }
}

fn torrent(name: &str, info_hash: &str, file_idx: Option<u32>, filename: Option<&str>) -> Stream {
    Stream {
        playback: Playback::Torrent {
            info_hash: InfoHash::parse(info_hash).expect("a valid infoHash"),
            file_idx,
            sources: vec!["tracker:udp://tracker.example.org:1337".to_owned()],
        },
        filename: filename.map(str::to_owned),
        ..direct(name, DIRECT)
    }
}

struct Fixture {
    host: Host,
    player: Arc<FixturePlayer>,
    previewer: Arc<FixturePreviewer>,
    engine: Arc<FixtureTorrentEngine>,
    clock: Arc<FixtureClock>,
    store: Arc<InMemoryStore>,
}

fn fixture_with(engine: FixtureTorrentEngine, candidates: Vec<Stream>) -> Fixture {
    let player = Arc::new(FixturePlayer::new());
    let previewer = Arc::new(FixturePreviewer::new());
    let engine = Arc::new(engine);
    let clock = Arc::new(FixtureClock::new().at(NOW));
    let store = Arc::new(InMemoryStore::new());
    let fetcher = FixtureFetcher::new()
        .serving(
            SERIES,
            format!(
                r#"{{"id":"{SERIES_ID}","name":"{SERIES_ID}","version":"1.0.0",
                     "resources":["meta","stream"],"types":["movie","series"],"catalogs":[]}}"#
            ),
        )
        .serving(META_URL, SERIES_META);
    let mut host = Host::new(
        store.clone() as Arc<dyn Store>,
        Arc::new(fetcher),
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
        Arc::new(FixtureProvider::new().offering(SERIES_ID, candidates)),
        player.clone(),
        clock.clone(),
    )
    .expect("a Host over a store starts")
    .with_previewer(previewer.clone() as Arc<dyn Previewer>)
    .with_torrent_engine(engine.clone());
    host.dispatch(action(
        &serde_json::json!({ "type": "add_addon", "url": SERIES }),
    ))
    .expect("configuring the Addon should work");

    Fixture {
        host,
        player,
        previewer,
        engine,
        clock,
        store,
    }
}

fn fixture() -> Fixture {
    fixture_with(FixtureTorrentEngine::new(), vec![torrent_of(HASH)])
}

/// The Addon's one torrent for every Video of the series, a season pack that
/// `fileIdx` points into.
fn torrent_of(info_hash: &str) -> Stream {
    torrent("Torrentio\n1080p", info_hash, Some(3), None)
}

fn stream_json(stream: &Stream) -> serde_json::Value {
    serde_json::to_value(stream).expect("a Stream is JSON")
}

fn play_json(video: &str, stream: &Stream) -> serde_json::Value {
    serde_json::json!({
        "type": "play_stream",
        "video": { "type": "series", "id": video },
        "addon": SERIES_ID,
        "title": {
            "addon": SERIES_ID,
            "id": "tt0903747",
            "type": "series",
            "name": "Breaking Bad",
            "poster": null,
        },
        "stream": stream_json(stream),
    })
}

fn play(
    fixture: &mut Fixture,
    video: &str,
    stream: &Stream,
) -> Result<host_core::Response, ActionError> {
    fixture.host.dispatch(action(&play_json(video, stream)))
}

fn dispatch(fixture: &mut Fixture, body: serde_json::Value) -> host_core::Response {
    fixture
        .host
        .dispatch(action(&body))
        .unwrap_or_else(|error| panic!("{body} should work: {error}"))
}

fn hash(raw: &str) -> InfoHash {
    InfoHash::parse(raw).expect("a valid infoHash")
}

fn is_playing(fixture: &Fixture, position: f64) {
    fixture
        .player
        .now_reporting(Observation::playing(position, 2820.0));
}

fn reach_the_end(fixture: &mut Fixture) {
    fixture.player.now_reporting(Observation {
        state: PlaybackState::Ended,
        position: Some(2820.0),
        duration: Some(2820.0),
        ..Observation::idle()
    });
    fixture.host.sample();
}

fn open_series(fixture: &mut Fixture) {
    dispatch(
        fixture,
        serde_json::json!({
            "type": "open_title",
            "addon": SERIES_ID,
            "title": { "type": "series", "id": "tt0903747" },
        }),
    );
}

// ── Serving ─────────────────────────────────────────────────────────────────

#[test]
fn a_torrent_is_served_and_the_player_opens_what_the_engine_answered() {
    let mut fixture = fixture();

    let response = play(&mut fixture, "tt0903747:2:5", &torrent_of(HASH)).expect("a torrent plays");

    assert_eq!(
        fixture.engine.serves(),
        vec![ServeRequest {
            info_hash: hash(HASH),
            file_idx: Some(3),
            sources: vec!["tracker:udp://tracker.example.org:1337".to_owned()],
            hints: ServeHints {
                filename: None,
                season: Some(2),
                episode: Some(5),
            },
        }]
    );
    let opened = fixture.player.opened();
    assert_eq!(opened.len(), 1, "the Player opens one thing");
    assert!(
        opened[0].starts_with(LOOPBACK) && opened[0].contains(HASH),
        "what the Player opens is what the engine answered, not the infoHash: {opened:?}"
    );
    assert_eq!(
        response.snapshots[0].playback.state,
        PlaybackState::Opening,
        "the open is in flight, as for any Stream"
    );
}

#[test]
fn the_addons_filename_is_a_hint_and_a_film_has_no_season_or_episode() {
    let mut fixture = fixture();
    let stream = torrent("Torrentio", HASH, None, Some("The.Matrix.1999.1080p.mkv"));
    let body = serde_json::json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": "tt0133093" },
        "addon": SERIES_ID,
        "title": {
            "addon": SERIES_ID, "id": "tt0133093", "type": "movie",
            "name": "The Matrix", "poster": null,
        },
        "stream": stream_json(&stream),
    });

    dispatch(&mut fixture, body);

    assert_eq!(
        fixture.engine.serves()[0].hints,
        ServeHints {
            filename: Some("The.Matrix.1999.1080p.mkv".to_owned()),
            season: None,
            episode: None,
        }
    );
    assert_eq!(fixture.engine.serves()[0].file_idx, None);
}

#[test]
fn a_direct_stream_never_asks_the_engine() {
    let mut fixture = fixture();

    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("a direct Stream plays");

    assert!(fixture.engine.serves().is_empty());
    assert_eq!(fixture.player.opened(), vec![DIRECT.to_owned()]);
}

#[test]
fn a_refused_serve_is_a_playback_error_in_the_engines_own_words_and_nothing_is_opened() {
    let mut fixture = fixture_with(
        FixtureTorrentEngine::new().refusing("The torrent engine did not answer."),
        vec![torrent_of(HASH)],
    );
    let before = fixture.host.snapshot();

    let refused = play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH));

    assert_eq!(
        refused.expect_err("the serve was refused"),
        ActionError::Playback {
            detail: "The torrent engine did not answer.".to_owned()
        }
    );
    assert!(
        fixture.player.opened().is_empty(),
        "the Player is never told"
    );
    assert_eq!(fixture.host.snapshot(), before, "and nothing changed");
    assert_eq!(fixture.previewer.armings(), Vec::<String>::new());
}

#[test]
fn a_host_without_an_engine_refuses_a_torrent_with_the_builds_sentence() {
    let player = Arc::new(FixturePlayer::new());
    // A Host the shell built without an engine keeps `NoTorrentEngine`.
    let mut bare = Host::new(
        Arc::new(InMemoryStore::new()) as Arc<dyn Store>,
        Arc::new(FixtureFetcher::new()),
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
        Arc::new(FixtureProvider::new()),
        player.clone(),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host starts");

    let refused = bare.dispatch(action(&play_json("tt0903747:1:1", &torrent_of(HASH))));

    assert_eq!(
        refused.expect_err("refused"),
        ActionError::Playback {
            detail: "The torrent engine is not part of this build.".to_owned()
        }
    );
    assert!(player.opened().is_empty());
}

#[test]
fn a_refused_serve_leaves_the_stream_that_was_playing_alone() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    fixture.engine.refuse("No.");
    let before = fixture.host.snapshot();

    let refused = play(&mut fixture, "tt0903747:1:2", &torrent_of(OTHER_HASH));

    assert!(matches!(refused, Err(ActionError::Playback { .. })));
    assert_eq!(
        fixture.host.snapshot(),
        before,
        "the Stream playing plays on"
    );
    assert!(
        fixture.engine.let_gos().is_empty(),
        "and its torrent is not let go of for a Stream that never opened"
    );
}

#[test]
fn listing_streams_and_a_look_hint_never_serve_a_torrent() {
    let mut fixture = fixture();
    open_series(&mut fixture);

    dispatch(
        &mut fixture,
        serde_json::json!({
            "type": "find_streams",
            "video": { "type": "series", "id": "tt0903747:1:1" },
        }),
    );
    dispatch(
        &mut fixture,
        serde_json::json!({
            "type": "look_hint",
            "addon": SERIES_ID,
            "title": { "type": "series", "id": "tt0903747" },
        }),
    );

    assert!(fixture.engine.serves().is_empty());
}

#[test]
fn resume_takes_the_first_playable_candidate_even_a_torrent_and_serves_it_at_the_position() {
    let mut fixture = fixture_with(
        FixtureTorrentEngine::new(),
        vec![torrent_of(HASH), direct("1080p", DIRECT)],
    );
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 600.0);
    fixture.clock.tick(10_000);
    fixture.host.sample();
    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));

    dispatch(
        &mut fixture,
        serde_json::json!({
            "type": "resume",
            "video": { "type": "series", "id": "tt0903747:1:1" },
        }),
    );

    assert_eq!(
        fixture.engine.serves().len(),
        2,
        "served again after the stop"
    );
    assert_eq!(fixture.engine.serves()[1].hints.season, Some(1));
    let (opened, start) = fixture.player.openings().pop().expect("opened");
    assert!(
        opened.starts_with(LOOPBACK),
        "the first candidate is the torrent"
    );
    assert_eq!(start, Some(600.0), "where the Watch progress left it");
}

#[test]
fn an_up_next_that_is_a_torrent_is_served_with_the_next_episodes_hints() {
    let mut fixture = fixture();
    open_series(&mut fixture);
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    reach_the_end(&mut fixture);

    dispatch(
        &mut fixture,
        serde_json::json!({
            "type": "play_up_next",
            "title": { "type": "series", "id": "tt0903747" },
        }),
    );

    let serves = fixture.engine.serves();
    assert_eq!(serves.len(), 2);
    assert_eq!(
        (serves[1].hints.season, serves[1].hints.episode),
        (Some(1), Some(2))
    );
    assert_eq!(fixture.player.opened().len(), 2);
}

#[test]
fn both_episode_steps_serve_the_neighbouring_episode() {
    let mut fixture = fixture();
    open_series(&mut fixture);
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();

    dispatch(&mut fixture, serde_json::json!({ "type": "next_episode" }));
    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "previous_episode" }),
    );

    let episodes: Vec<_> = fixture
        .engine
        .serves()
        .iter()
        .map(|serve| (serve.hints.season, serve.hints.episode))
        .collect();
    assert_eq!(
        episodes,
        vec![(Some(1), Some(2)), (Some(1), Some(3)), (Some(1), Some(2))]
    );
}

#[test]
fn autoplay_serves_the_next_episode_when_its_countdown_runs_out() {
    let mut fixture = fixture();
    open_series(&mut fixture);
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    reach_the_end(&mut fixture);

    fixture.clock.tick(5_000);
    fixture.host.sample().expect("the countdown ran out");

    let serves = fixture.engine.serves();
    assert_eq!(serves.len(), 2, "the next episode was served");
    assert_eq!(
        (serves[1].hints.season, serves[1].hints.episode),
        (Some(1), Some(2))
    );
    assert!(
        fixture.engine.let_gos().is_empty(),
        "the same torrent carries the next episode, so it is kept"
    );
}

#[test]
fn autoplay_whose_serve_is_refused_stays_on_the_ended_state_and_says_so() {
    let mut fixture = fixture_with(
        FixtureTorrentEngine::new().refusing("The torrent engine did not answer."),
        vec![torrent_of(HASH)],
    );
    open_series(&mut fixture);
    // The first episode is a direct Stream, so the refusing engine is only
    // asked for the next one, which Autoplay's continuity finds a torrent.
    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("a direct Stream plays");
    reach_the_end(&mut fixture);

    fixture.clock.tick(5_000);
    let published = fixture.host.sample().expect("the failure is published");

    assert_eq!(published.playback.state, PlaybackState::Ended);
    assert_eq!(fixture.player.opened(), vec![DIRECT.to_owned()]);
}

// ── Letting go ──────────────────────────────────────────────────────────────

#[test]
fn a_stop_lets_the_torrent_go_when_the_previewer_is_disarmed() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    assert!(fixture.engine.let_gos().is_empty());

    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
    assert_eq!(fixture.host.snapshot().playback.state, PlaybackState::Idle);
}

#[test]
fn a_stop_of_a_direct_stream_lets_nothing_go() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("plays");

    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));

    assert!(fixture.engine.let_gos().is_empty());
}

#[test]
fn a_second_stop_does_not_let_go_twice() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));

    let again = fixture
        .host
        .dispatch(action(&serde_json::json!({ "type": "stop_playback" })));

    assert!(again.is_err(), "nothing is playing to stop");
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn a_stream_of_a_different_info_hash_lets_the_first_torrent_go_once_the_new_one_opens() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");

    play(&mut fixture, "tt0903747:1:2", &torrent_of(OTHER_HASH)).expect("another plays");

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
    assert_eq!(
        fixture.engine.serves().len(),
        2,
        "the new one was served as well"
    );
}

#[test]
fn another_file_of_the_same_info_hash_keeps_the_torrent() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");

    let pack = torrent("Torrentio\n1080p", HASH, Some(4), None);
    play(&mut fixture, "tt0903747:1:2", &pack).expect("the next file of the pack plays");

    assert!(
        fixture.engine.let_gos().is_empty(),
        "a season pack is one torrent"
    );
    assert_eq!(fixture.engine.serves().len(), 2);
}

#[test]
fn a_direct_stream_replacing_a_torrent_lets_it_go() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");

    play(&mut fixture, "tt0903747:1:2", &direct("1080p", DIRECT)).expect("a direct Stream plays");

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn a_torrent_replacing_a_direct_stream_lets_nothing_go() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("plays");

    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");

    assert!(fixture.engine.let_gos().is_empty());
}

#[test]
fn the_torrent_is_kept_across_the_end_of_its_stream() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");

    reach_the_end(&mut fixture);

    assert!(fixture.engine.let_gos().is_empty(), "Ended is not a let go");
}

#[test]
fn a_torrent_whose_open_the_player_refuses_is_let_go_unless_it_was_already_held() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    fixture.player.now_refusing(PlaybackError::Open {
        detail: "no mpv".to_owned(),
    });

    // The same torrent: it is held, and stays held.
    let same = play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH));
    assert!(matches!(same, Err(ActionError::Playback { .. })));
    assert!(fixture.engine.let_gos().is_empty());

    // Another torrent that never opened is no one's: it goes, the held one stays.
    let other = play(&mut fixture, "tt0903747:1:2", &torrent_of(OTHER_HASH));
    assert!(matches!(other, Err(ActionError::Playback { .. })));
    assert_eq!(fixture.engine.let_gos(), vec![hash(OTHER_HASH)]);
}

// ── Storage failures ────────────────────────────────────────────────────────

const DISK_FULL: &str = "The disk is full, so the torrent could not be kept.";

fn storage_failed(fixture: &Fixture, info_hash: &str, sentence: &str) {
    fixture.engine.report(TorrentReport::Failed {
        info_hash: hash(info_hash),
        kind: FailureKind::Storage,
        sentence: sentence.to_owned(),
    });
}

#[test]
fn a_storage_failure_ends_the_stream_at_once_and_says_why_in_the_engines_words() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 120.0);
    fixture.host.sample();
    storage_failed(&fixture, HASH, DISK_FULL);

    let snapshot = fixture
        .host
        .sample()
        .expect("the end of a Stream is something every client is told");

    let playback = snapshot.playback;
    assert_eq!(playback.state, PlaybackState::Idle);
    assert_eq!(playback.failure.as_deref(), Some(DISK_FULL));
    assert!(
        playback.now_playing.is_some(),
        "the client that pressed play is told which Stream failed"
    );
    assert_eq!(fixture.player.stopped(), 1, "the Player is told to stop");
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn a_storage_failure_never_restarts_the_stream() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    storage_failed(&fixture, HASH, DISK_FULL);

    fixture.host.sample();
    fixture.host.sample();

    assert_eq!(fixture.engine.serves().len(), 1, "nothing is served again");
    assert_eq!(fixture.player.opened().len(), 1, "nothing is opened again");
}

#[test]
fn an_unwritable_directorys_sentence_is_published_as_the_engine_wrote_it() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    storage_failed(
        &fixture,
        HASH,
        "The torrents directory cannot be written to.",
    );

    let snapshot = fixture.host.sample().expect("the Stream ended");

    assert_eq!(
        snapshot.playback.failure.as_deref(),
        Some("The torrents directory cannot be written to.")
    );
}

#[test]
fn a_storage_failure_without_a_sentence_falls_back_to_the_full_disk_one() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    storage_failed(&fixture, HASH, "  ");

    let snapshot = fixture.host.sample().expect("the Stream ended");

    assert_eq!(snapshot.playback.failure.as_deref(), Some(DISK_FULL));
}

#[test]
fn the_players_next_report_does_not_undo_a_storage_failure() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    storage_failed(&fixture, HASH, DISK_FULL);
    fixture.host.sample();

    // The Player has not caught up: it still says it is playing.
    is_playing(&fixture, 130.0);

    assert!(fixture.host.sample().is_none(), "nothing moved");
    let playback = fixture.host.snapshot().playback;
    assert_eq!(playback.state, PlaybackState::Idle);
    assert_eq!(playback.failure.as_deref(), Some(DISK_FULL));
}

#[test]
fn a_stop_after_a_storage_failure_clears_it_without_letting_go_twice() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    storage_failed(&fixture, HASH, DISK_FULL);
    fixture.host.sample();

    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));

    let playback = fixture.host.snapshot().playback;
    assert_eq!(playback.failure, None);
    assert_eq!(playback.now_playing, None);
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn another_play_after_a_storage_failure_starts_clean() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    storage_failed(&fixture, HASH, DISK_FULL);
    fixture.host.sample();

    play(&mut fixture, "tt0903747:1:3", &torrent_of(OTHER_HASH)).expect("another plays");

    let playback = fixture.host.snapshot().playback;
    assert_eq!(playback.state, PlaybackState::Opening);
    assert_eq!(playback.failure, None);
    assert_eq!(
        fixture.engine.let_gos(),
        vec![hash(HASH)],
        "the failed torrent was let go once, at the failure"
    );
}

#[test]
fn a_storage_failure_of_a_torrent_that_is_not_held_changes_nothing() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    storage_failed(&fixture, OTHER_HASH, DISK_FULL);

    fixture.host.sample();

    assert_ne!(fixture.host.snapshot().playback.state, PlaybackState::Idle);
    assert!(fixture.engine.let_gos().is_empty());
    assert_eq!(fixture.player.stopped(), 0);
}

#[test]
fn a_failure_of_another_kind_does_not_end_the_stream() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    fixture.engine.report(TorrentReport::Failed {
        info_hash: hash(HASH),
        kind: FailureKind::NoFile,
        sentence: "This torrent holds no files.".to_owned(),
    });

    fixture.host.sample();

    assert_ne!(fixture.host.snapshot().playback.state, PlaybackState::Idle);
    assert!(fixture.engine.let_gos().is_empty());
}

// ── The Seek preview ────────────────────────────────────────────────────────

#[test]
fn the_previewer_is_never_armed_for_a_torrent_and_a_preview_is_absent() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();

    let response = dispatch(
        &mut fixture,
        serde_json::json!({ "type": "preview", "at": 42.0 }),
    );

    assert!(fixture.previewer.armings().is_empty(), "never armed");
    assert_eq!(response.preview(), Some((42.0, None)), "absent");
    assert_eq!(fixture.previewer.asks(), 0, "and no worker is asked");
}

#[test]
fn a_torrent_replacing_a_direct_stream_lets_the_previewer_go_of_the_old_url() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("plays");
    assert_eq!(fixture.previewer.armed().as_deref(), Some(DIRECT));

    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");

    assert_eq!(fixture.previewer.armed(), None);
}

#[test]
fn a_direct_stream_arms_the_previewer_as_before() {
    let mut fixture = fixture();

    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("plays");

    assert_eq!(fixture.previewer.armings(), vec![DIRECT.to_owned()]);
}

// ── What a client is told ───────────────────────────────────────────────────

#[test]
fn the_loopback_url_is_in_no_snapshot() {
    let mut fixture = fixture();

    let response = play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    let sampled = fixture.host.sample();

    let published = serde_json::to_string(&(response.snapshots, sampled, fixture.host.snapshot()))
        .expect("Snapshots are JSON");
    assert!(
        !published.contains("127.0.0.1") && !published.contains("fixture-token"),
        "the loopback URL and its token never travel outward: {published}"
    );
    let now_playing = fixture
        .host
        .snapshot()
        .playback
        .now_playing
        .expect("something is playing");
    assert_eq!(now_playing.name.as_deref(), Some("Torrentio\n1080p"));
}

// ── The reports ─────────────────────────────────────────────────────────────

#[test]
fn a_chosen_report_is_drained_on_the_tick_and_publishes_nothing() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    fixture.engine.report(TorrentReport::Chosen {
        info_hash: hash(HASH),
        file_idx: 3,
        name: "Show.S01E01.mkv".to_owned(),
    });
    let before = fixture.host.snapshot();

    let published = fixture.host.sample();

    assert_eq!(
        published, None,
        "a Chosen report is logged and goes nowhere else"
    );
    assert_eq!(fixture.host.snapshot(), before);
    assert!(
        fixture.engine.reports().is_empty(),
        "the tick took what was reported"
    );
}

// ── The idle let go ─────────────────────────────────────────────────────────

const MINUTE: i64 = 60 * 1000;

fn paused_at(fixture: &mut Fixture, position: f64) {
    dispatch(
        fixture,
        serde_json::json!({ "type": "set_paused", "paused": true }),
    );
    fixture.player.now_reporting(Observation {
        state: PlaybackState::Paused,
        position: Some(position),
        duration: Some(2820.0),
        ..Observation::idle()
    });
    fixture.host.sample();
}

fn audio_track(id: i64, language: &str, selected: bool) -> Track {
    Track {
        id: TrackId(id),
        kind: TrackKind::Audio,
        language: Some(language.to_owned()),
        title: None,
        codec: Some("aac".to_owned()),
        embedded: true,
        selected,
        default: selected,
        forced: false,
        hearing_impaired: false,
    }
}

/// A torrent whose Stream was paused at `position`, then left for `minutes`, and
/// let go by the tick that found it idle long enough.
fn released_while_paused(position: f64) -> Fixture {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, position);
    fixture.host.sample();
    paused_at(&mut fixture, position);
    fixture.clock.tick(30 * MINUTE);
    fixture.host.sample();
    fixture
}

#[test]
fn a_torrent_paused_for_thirty_minutes_is_let_go_and_the_stream_stays_paused() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 600.0);
    let before = fixture.host.snapshot();

    fixture.clock.tick(30 * MINUTE);
    let published = fixture.host.sample();

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
    assert_eq!(published, None, "nothing a client draws moved");
    assert_eq!(
        fixture.host.snapshot().playback,
        before.playback,
        "the Stream is still Now playing, still paused, at the same position"
    );
}

#[test]
fn idle_let_go_clears_torrent_status_and_publishes_the_cleared_snapshot() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 12, 4_200_000));
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 600.0);
    assert!(
        fixture.host.snapshot().playback.torrent.is_some(),
        "the torrent status was published before the pause went idle"
    );

    fixture.clock.tick(30 * MINUTE);
    let published = fixture
        .host
        .sample()
        .expect("clearing stale Torrent status on idle let-go publishes a Snapshot");

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
    assert_eq!(published.playback.state, PlaybackState::Paused);
    assert_eq!(
        published.playback.torrent, None,
        "Statistics must not show stale peers/rate after the torrent is let go"
    );
    assert_eq!(fixture.host.snapshot().playback.torrent, None);
}

#[test]
fn a_torrent_paused_for_under_thirty_minutes_is_kept() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 600.0);

    fixture.clock.tick(30 * MINUTE - 1);
    fixture.host.sample();

    assert!(fixture.engine.let_gos().is_empty());
}

#[test]
fn ten_minutes_paused_is_not_enough() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 600.0);

    fixture.clock.tick(10 * MINUTE);
    fixture.host.sample();

    assert!(
        fixture.engine.let_gos().is_empty(),
        "ten minutes is Ended's"
    );
}

#[test]
fn a_torrent_ended_for_ten_minutes_is_let_go_and_the_stream_stays_ended() {
    let mut fixture = fixture();
    // No countdown to a next episode is running: the Stream is idle, not leaving.
    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_autoplay", "autoplay": false }),
    );
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    reach_the_end(&mut fixture);
    let before = fixture.host.snapshot();

    fixture.clock.tick(10 * MINUTE);
    fixture.host.sample();

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
    assert_eq!(fixture.host.snapshot().playback, before.playback);
    assert_eq!(fixture.host.snapshot().playback.state, PlaybackState::Ended);
}

#[test]
fn a_torrent_ended_for_under_ten_minutes_is_kept() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    reach_the_end(&mut fixture);

    fixture.clock.tick(10 * MINUTE - 1);
    fixture.host.sample();

    assert!(fixture.engine.let_gos().is_empty());
}

#[test]
fn a_torrent_that_plays_is_never_let_go_however_long_it_takes() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 600.0);
    fixture.host.sample();

    fixture.clock.tick(300 * MINUTE);
    fixture.host.sample();

    assert!(fixture.engine.let_gos().is_empty());
}

#[test]
fn playing_again_starts_the_pause_measure_over() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 600.0);
    fixture.clock.tick(29 * MINUTE);
    fixture.host.sample();
    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_paused", "paused": false }),
    );
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 640.0);

    fixture.clock.tick(29 * MINUTE);
    fixture.host.sample();

    assert!(
        fixture.engine.let_gos().is_empty(),
        "29 minutes since the second pause"
    );
}

#[test]
fn a_direct_stream_left_idle_lets_nothing_go() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("plays");
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 600.0);

    fixture.clock.tick(300 * MINUTE);
    fixture.host.sample();

    assert!(fixture.engine.let_gos().is_empty());
    assert!(fixture.player.stopped() == 0, "nothing was stopped either");
}

#[test]
fn a_released_torrent_is_let_go_only_once_and_the_stream_is_not_read_again() {
    let mut fixture = released_while_paused(600.0);
    let before = fixture.host.snapshot();

    // The Player still holds a URL nobody serves: whatever it now says about it
    // is not about the Stream the owner left.
    fixture.player.now_reporting(Observation::idle());
    fixture.clock.tick(300 * MINUTE);
    let published = fixture.host.sample();

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
    assert_eq!(published, None);
    assert_eq!(fixture.host.snapshot().playback, before.playback);
}

#[test]
fn a_stop_after_the_let_go_lets_nothing_go_again() {
    let mut fixture = released_while_paused(600.0);

    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
    assert_eq!(fixture.host.snapshot().playback.state, PlaybackState::Idle);
}

#[test]
fn another_stream_replacing_a_released_one_lets_nothing_go_again_and_wakes_nothing() {
    let mut fixture = released_while_paused(600.0);

    play(&mut fixture, "tt0903747:1:2", &torrent_of(OTHER_HASH)).expect("another plays");

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
    assert_eq!(
        fixture.engine.serves().len(),
        2,
        "only the new one was served"
    );
    assert_eq!(fixture.engine.serves()[1].info_hash, hash(OTHER_HASH));
}

#[test]
fn play_on_a_released_torrent_serves_again_and_reopens_at_the_held_position() {
    let mut fixture = released_while_paused(600.0);
    assert_eq!(fixture.engine.serves().len(), 1);

    let response = dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_paused", "paused": false }),
    );

    assert_eq!(fixture.engine.serves().len(), 2, "served again");
    assert_eq!(fixture.engine.serves()[1], fixture.engine.serves()[0]);
    let openings = fixture.player.openings();
    assert_eq!(openings.len(), 2);
    assert!(openings[1].0.starts_with(LOOPBACK));
    assert_eq!(openings[1].1, Some(600.0), "at the held position");
    let playback = &response.snapshots.last().expect("a Snapshot").playback;
    assert_eq!(playback.state, PlaybackState::Opening, "opening meanwhile");
    assert_eq!(
        playback
            .now_playing
            .as_ref()
            .map(|now| now.video.id.as_str()),
        Some("tt0903747:1:1"),
        "the same Stream"
    );
}

#[test]
fn a_woken_torrent_is_held_again_and_goes_idle_again() {
    let mut fixture = released_while_paused(600.0);
    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_paused", "paused": false }),
    );
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 700.0);

    fixture.clock.tick(30 * MINUTE);
    fixture.host.sample();

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH), hash(HASH)]);
}

#[test]
fn a_woken_torrent_is_let_go_at_a_stop() {
    let mut fixture = released_while_paused(600.0);
    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_paused", "paused": false }),
    );
    is_playing(&fixture, 601.0);
    fixture.host.sample();

    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));

    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH), hash(HASH)]);
}

#[test]
fn play_on_an_ended_released_torrent_serves_again_and_starts_the_stream_over() {
    let mut fixture = fixture();
    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_autoplay", "autoplay": false }),
    );
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    reach_the_end(&mut fixture);
    fixture.clock.tick(10 * MINUTE);
    fixture.host.sample();

    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_paused", "paused": false }),
    );

    assert_eq!(fixture.engine.serves().len(), 2);
    let (_, start) = fixture.player.openings().pop().expect("opened");
    assert_eq!(
        start, None,
        "a finished Stream has no position left to hold"
    );
    assert_eq!(
        fixture.host.snapshot().playback.state,
        PlaybackState::Opening
    );
}

#[test]
fn play_on_an_ended_torrent_that_is_still_held_is_refused_as_before() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    reach_the_end(&mut fixture);

    let refused = fixture.host.dispatch(action(
        &serde_json::json!({ "type": "set_paused", "paused": false }),
    ));

    assert!(matches!(refused, Err(ActionError::NothingPlaying { .. })));
    assert_eq!(fixture.engine.serves().len(), 1);
}

#[test]
fn pausing_a_released_torrent_does_not_wake_it() {
    let mut fixture = released_while_paused(600.0);

    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_paused", "paused": true }),
    );

    assert_eq!(fixture.engine.serves().len(), 1);
    assert_eq!(fixture.player.openings().len(), 1);
}

#[test]
fn a_refused_serve_on_wake_leaves_the_stream_released_and_a_second_play_wakes_it() {
    let mut fixture = released_while_paused(600.0);
    fixture.engine.refuse("Nobody answers.");

    let refused = fixture.host.dispatch(action(
        &serde_json::json!({ "type": "set_paused", "paused": false }),
    ));

    match refused {
        Err(ActionError::Playback { detail }) => assert_eq!(detail, "Nobody answers."),
        other => panic!("a refused serve is a playback error: {other:?}"),
    }
    assert_eq!(fixture.player.openings().len(), 1, "nothing was opened");
    assert_eq!(
        fixture.host.snapshot().playback.state,
        PlaybackState::Paused,
        "the Stream is as it was"
    );
    assert_eq!(
        fixture.engine.let_gos(),
        vec![hash(HASH)],
        "nothing more to let go"
    );

    fixture.engine.allow();
    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_paused", "paused": false }),
    );
    assert_eq!(fixture.player.openings().len(), 2);
}

#[test]
fn a_seek_on_a_released_torrent_reopens_it_at_where_the_seek_lands() {
    let mut fixture = released_while_paused(600.0);

    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "seek", "target": { "kind": "to", "seconds": 1200.0 } }),
    );

    assert_eq!(fixture.engine.serves().len(), 2, "reopened first");
    let (url, start) = fixture.player.openings().pop().expect("opened");
    assert!(url.starts_with(LOOPBACK));
    assert_eq!(start, Some(1200.0));
    assert!(
        !fixture
            .player
            .tellings()
            .iter()
            .any(|telling| matches!(telling, Telling::Seek(_))),
        "the open is already there, so the Player is not told to seek"
    );
    assert_eq!(
        fixture.host.snapshot().playback.state,
        PlaybackState::Opening
    );
}

#[test]
fn a_relative_seek_on_a_released_torrent_lands_from_the_held_position() {
    let mut fixture = released_while_paused(600.0);

    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "seek", "target": { "kind": "by", "seconds": -10.0 } }),
    );

    let (_, start) = fixture.player.openings().pop().expect("opened");
    assert_eq!(start, Some(590.0));
}

#[test]
fn an_audio_track_change_on_a_released_torrent_reopens_it_first_then_applies() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    fixture.player.now_reporting(Observation {
        tracks: Some(vec![
            audio_track(1, "eng", true),
            audio_track(2, "por", false),
        ]),
        ..Observation::playing(600.0, 2820.0)
    });
    fixture.host.sample();
    paused_at(&mut fixture, 600.0);
    fixture.clock.tick(30 * MINUTE);
    fixture.host.sample();
    fixture.player.forget();

    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_audio_track", "track": 2 }),
    );

    assert_eq!(fixture.engine.serves().len(), 2, "reopened first");
    let (_, start) = fixture.player.openings().pop().expect("opened");
    assert_eq!(start, Some(600.0), "at the held position");
    assert!(
        fixture
            .player
            .tellings()
            .contains(&Telling::AudioTrack(TrackId(2))),
        "and the Player is told the choice once it is open"
    );
}

#[test]
fn an_unknown_track_on_a_released_torrent_is_refused_without_reopening() {
    let mut fixture = released_while_paused(600.0);

    let refused = fixture.host.dispatch(action(
        &serde_json::json!({ "type": "set_audio_track", "track": 9 }),
    ));

    assert!(matches!(refused, Err(ActionError::UnknownTrack { .. })));
    assert_eq!(fixture.engine.serves().len(), 1, "nothing was served");
}

#[test]
fn a_subtitle_track_change_on_a_released_torrent_reopens_it_first() {
    let mut fixture = released_while_paused(600.0);

    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_subtitle_track", "track": null }),
    );

    assert_eq!(fixture.engine.serves().len(), 2);
    assert!(fixture
        .player
        .tellings()
        .contains(&Telling::SubtitleTrack(None)));
}

#[test]
fn a_seek_on_a_torrent_that_is_still_held_does_not_reopen() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 600.0);
    fixture.host.sample();

    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "seek", "target": { "kind": "to", "seconds": 1200.0 } }),
    );

    assert_eq!(fixture.engine.serves().len(), 1);
    assert_eq!(fixture.player.openings().len(), 1);
    assert!(fixture
        .player
        .tellings()
        .iter()
        .any(|telling| matches!(telling, Telling::Seek(_))));
}

fn chapters() -> Vec<Chapter> {
    [0.0, 300.0, 900.0, 1500.0]
        .into_iter()
        .enumerate()
        .map(|(index, time)| Chapter {
            index,
            title: None,
            time,
        })
        .collect()
}

/// A torrent paused in its second chapter, left for thirty minutes and let go.
fn released_in_the_second_chapter() -> Fixture {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    fixture.player.now_reporting(Observation {
        chapters: chapters(),
        chapter: Some(1),
        ..Observation::playing(600.0, 2820.0)
    });
    fixture.host.sample();
    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_paused", "paused": true }),
    );
    fixture.player.now_reporting(Observation {
        state: PlaybackState::Paused,
        chapters: chapters(),
        chapter: Some(1),
        ..Observation::playing(600.0, 2820.0)
    });
    fixture.host.sample();
    fixture.clock.tick(30 * MINUTE);
    fixture.host.sample();
    fixture.player.forget();
    fixture
}

fn a_chapter_action_on_a_released_torrent_reopens_at(body: serde_json::Value, start: f64) {
    let mut fixture = released_in_the_second_chapter();

    dispatch(&mut fixture, body);

    assert_eq!(fixture.engine.serves().len(), 2, "served again");
    let (url, opened_at) = fixture.player.openings().pop().expect("opened");
    assert!(url.starts_with(LOOPBACK));
    assert_eq!(opened_at, Some(start), "at the chapter's start");
    assert!(
        !fixture
            .player
            .tellings()
            .iter()
            .any(|telling| matches!(telling, Telling::Chapter(_))),
        "the open is already there, so the Player is not told to jump"
    );
    assert_eq!(
        fixture.host.snapshot().playback.state,
        PlaybackState::Opening
    );
}

#[test]
fn next_chapter_on_a_released_torrent_reopens_at_the_next_chapters_start() {
    a_chapter_action_on_a_released_torrent_reopens_at(
        serde_json::json!({ "type": "next_chapter" }),
        900.0,
    );
}

#[test]
fn previous_chapter_on_a_released_torrent_reopens_at_the_previous_chapters_start() {
    a_chapter_action_on_a_released_torrent_reopens_at(
        serde_json::json!({ "type": "previous_chapter" }),
        0.0,
    );
}

#[test]
fn set_chapter_on_a_released_torrent_reopens_at_that_chapters_start() {
    a_chapter_action_on_a_released_torrent_reopens_at(
        serde_json::json!({ "type": "set_chapter", "index": 3 }),
        1500.0,
    );
}

#[test]
fn a_refused_serve_on_a_chapter_jump_leaves_the_stream_released() {
    for body in [
        serde_json::json!({ "type": "next_chapter" }),
        serde_json::json!({ "type": "previous_chapter" }),
        serde_json::json!({ "type": "set_chapter", "index": 2 }),
    ] {
        let mut fixture = released_in_the_second_chapter();
        fixture.engine.refuse("Nobody answers.");

        let refused = fixture.host.dispatch(action(&body));

        match refused {
            Err(ActionError::Playback { detail }) => assert_eq!(detail, "Nobody answers."),
            other => panic!("a refused serve is a playback error: {other:?}"),
        }
        assert_eq!(fixture.player.openings().len(), 0, "nothing was opened");
        assert_eq!(
            fixture.host.snapshot().playback.state,
            PlaybackState::Paused,
            "the Stream is as it was"
        );

        fixture.engine.allow();
        dispatch(&mut fixture, body);
        assert_eq!(fixture.player.openings().len(), 1, "a second try wakes it");
    }
}

#[test]
fn an_unknown_chapter_on_a_released_torrent_is_refused_without_reopening() {
    let mut fixture = released_in_the_second_chapter();

    let refused = fixture.host.dispatch(action(
        &serde_json::json!({ "type": "set_chapter", "index": 9 }),
    ));

    assert!(matches!(
        refused,
        Err(ActionError::UnknownChapter { index: 9 })
    ));
    assert_eq!(fixture.engine.serves().len(), 1, "nothing was served");
}

#[test]
fn the_chapter_actions_on_a_torrent_that_is_still_held_do_not_reopen() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    fixture.player.now_reporting(Observation {
        chapters: chapters(),
        chapter: Some(1),
        ..Observation::playing(600.0, 2820.0)
    });
    fixture.host.sample();

    for (body, step) in [
        (
            serde_json::json!({ "type": "next_chapter" }),
            ChapterStep::Next,
        ),
        (
            serde_json::json!({ "type": "previous_chapter" }),
            ChapterStep::Previous,
        ),
        (
            serde_json::json!({ "type": "set_chapter", "index": 2 }),
            ChapterStep::At { index: 2 },
        ),
    ] {
        dispatch(&mut fixture, body);
        assert!(
            fixture.player.tellings().contains(&Telling::Chapter(step)),
            "the Player is told {step:?}"
        );
    }

    assert_eq!(fixture.engine.serves().len(), 1);
    assert_eq!(fixture.player.openings().len(), 1);
}

// ── Torrent status ──────────────────────────────────────────────────────────

fn status(info_hash: &str, phase: TorrentPhase, peers: u32, rate: u64) -> TorrentReport {
    TorrentReport::Status {
        info_hash: hash(info_hash),
        phase,
        peers,
        rate,
    }
}

fn torrent_status(peers: u32, rate: u64) -> TorrentStatus {
    TorrentStatus {
        phase: TorrentPhase::Fetching,
        peers,
        rate,
    }
}

fn opening(fixture: &Fixture) {
    fixture.player.now_reporting(Observation {
        state: PlaybackState::Opening,
        ..Observation::idle()
    });
}

#[test]
fn a_direct_stream_has_no_torrent_status() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 12, 4_200_000));

    fixture.host.sample();

    assert_eq!(fixture.host.snapshot().playback.torrent, None);
}

#[test]
fn a_torrent_stream_has_none_until_the_engine_reports() {
    let mut fixture = fixture();

    let response = play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");

    assert_eq!(fixture.host.snapshot().playback.torrent, None);
    assert!(response
        .snapshots
        .iter()
        .all(|snapshot| snapshot.playback.torrent.is_none()));
}

#[test]
fn a_status_report_is_published_while_the_stream_opens() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    opening(&fixture);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Finding, 5, 0));

    let published = fixture.host.sample().expect("a new reading is news");

    assert_eq!(published.playback.state, PlaybackState::Opening);
    assert_eq!(
        published.playback.torrent,
        Some(TorrentStatus {
            phase: TorrentPhase::Finding,
            peers: 5,
            rate: 0,
        })
    );
    assert_eq!(fixture.host.snapshot(), published);
}

#[test]
fn a_status_report_is_published_while_playing_paused_and_ended() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    let mut peers = 0;
    let mut say = |fixture: &mut Fixture| {
        peers += 1;
        fixture.clock.tick(1_000);
        fixture
            .engine
            .report(status(HASH, TorrentPhase::Fetching, peers, 1_000));
        fixture.host.sample().expect("a new reading is news")
    };

    let playing = say(&mut fixture);
    fixture.player.now_reporting(Observation {
        state: PlaybackState::Paused,
        ..Observation::playing(10.0, 2820.0)
    });
    fixture.host.sample();
    let paused = say(&mut fixture);
    fixture.player.now_reporting(Observation {
        state: PlaybackState::Ended,
        position: Some(2820.0),
        duration: Some(2820.0),
        ..Observation::idle()
    });
    fixture.host.sample();
    let ended = say(&mut fixture);

    assert_eq!(playing.playback.torrent, Some(torrent_status(1, 1_000)));
    assert_eq!(paused.playback.state, PlaybackState::Paused);
    assert_eq!(paused.playback.torrent, Some(torrent_status(2, 1_000)));
    assert_eq!(ended.playback.state, PlaybackState::Ended);
    assert_eq!(ended.playback.torrent, Some(torrent_status(3, 1_000)));
}

#[test]
fn the_status_is_published_at_most_once_a_second_and_the_latest_reading_wins() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 1, 100));
    fixture.host.sample().expect("the first reading publishes");

    // Two readings inside the second: neither is published, and the later one
    // is the one held back.
    fixture.clock.tick(300);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 2, 200));
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 3, 300));
    assert_eq!(fixture.host.sample(), None);
    fixture.clock.tick(600);
    assert_eq!(fixture.host.sample(), None, "900 ms is not yet a second");
    assert_eq!(
        fixture.host.snapshot().playback.torrent,
        Some(torrent_status(1, 100))
    );

    fixture.clock.tick(100);
    let published = fixture.host.sample().expect("the second has passed");

    assert_eq!(published.playback.torrent, Some(torrent_status(3, 300)));
}

#[test]
fn an_unchanged_reading_publishes_nothing() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 4, 400));
    fixture.host.sample().expect("the first reading publishes");
    let before = fixture.host.snapshot();

    fixture.clock.tick(1_000);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 4, 400));
    let published = fixture.host.sample();

    assert_eq!(published, None);
    assert_eq!(fixture.host.snapshot(), before);
}

#[test]
fn a_reading_of_another_torrent_is_not_this_streams() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    fixture
        .engine
        .report(status(OTHER_HASH, TorrentPhase::Fetching, 9, 900));

    assert_eq!(fixture.host.sample(), None);

    assert_eq!(fixture.host.snapshot().playback.torrent, None);
}

#[test]
fn the_status_goes_with_the_stream() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 4, 400));
    fixture.host.sample().expect("the reading publishes");

    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));
    assert_eq!(fixture.host.snapshot().playback.torrent, None);

    // A reading held back for a Stream that is gone is not the next Stream's.
    fixture.clock.tick(100);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 7, 700));
    fixture.host.sample();
    play(&mut fixture, "tt0903747:1:2", &direct("1080p", DIRECT)).expect("plays");
    is_playing(&fixture, 1.0);
    fixture.clock.tick(5_000);
    fixture.host.sample();
    assert_eq!(fixture.host.snapshot().playback.torrent, None);
}

#[test]
fn the_next_torrent_streams_first_reading_is_not_held_by_the_throttle() {
    let mut fixture = fixture_with(
        FixtureTorrentEngine::new(),
        vec![torrent_of(HASH), torrent_of(OTHER_HASH)],
    );
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 4, 400));
    fixture.host.sample().expect("the reading publishes");

    play(&mut fixture, "tt0903747:1:2", &torrent_of(OTHER_HASH)).expect("another torrent plays");
    assert_eq!(
        fixture.host.snapshot().playback.torrent,
        None,
        "the last torrent's reading is not this one's"
    );
    opening(&fixture);
    fixture
        .engine
        .report(status(OTHER_HASH, TorrentPhase::Finding, 0, 0));
    let published = fixture.host.sample().expect("its first reading is news");

    assert_eq!(
        published.playback.torrent,
        Some(TorrentStatus {
            phase: TorrentPhase::Finding,
            peers: 0,
            rate: 0,
        })
    );
}

// ── A torrent with no file to play ──────────────────────────────────────────

const NO_FILE: &str = "This torrent holds 24 videos and none is S01E03.";
const MPV_WORDS: &str = "That Stream could not be opened — mpv could not load it.";

fn mpv_could_not_open(fixture: &Fixture) {
    fixture.player.now_reporting(Observation {
        state: PlaybackState::Idle,
        failure: Some(MPV_WORDS.to_owned()),
        ..Observation::idle()
    });
}

fn no_file(info_hash: &str) -> TorrentReport {
    TorrentReport::Failed {
        info_hash: hash(info_hash),
        kind: FailureKind::NoFile,
        sentence: NO_FILE.to_owned(),
    }
}

#[test]
fn a_no_file_report_is_the_failed_opens_sentence_in_place_of_the_players() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:3", &torrent_of(HASH)).expect("a torrent plays");
    fixture.engine.report(no_file(HASH));
    mpv_could_not_open(&fixture);

    let published = fixture.host.sample().expect("a failed open is published");

    assert_eq!(published.playback.state, PlaybackState::Idle);
    assert_eq!(
        published.playback.failure.as_deref(),
        Some(NO_FILE),
        "the engine's words, not mpv's"
    );
}

#[test]
fn the_engines_sentence_wins_when_the_players_failure_was_published_first() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:3", &torrent_of(HASH)).expect("a torrent plays");
    mpv_could_not_open(&fixture);
    let first = fixture.host.sample().expect("a failed open is published");
    assert_eq!(first.playback.failure.as_deref(), Some(MPV_WORDS));

    fixture.engine.report(no_file(HASH));
    let second = fixture.host.sample().expect("the sentence replaces mpv's");

    assert_eq!(second.playback.failure.as_deref(), Some(NO_FILE));
    assert_eq!(second.playback.state, PlaybackState::Idle);
}

#[test]
fn a_no_file_failure_writes_no_watch_progress() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:3", &torrent_of(HASH)).expect("a torrent plays");
    let before = fixture.store.persisted_watch();
    fixture.engine.report(no_file(HASH));
    mpv_could_not_open(&fixture);

    fixture.host.sample();

    assert_eq!(
        fixture.store.persisted_watch(),
        before,
        "an open that failed is not progress"
    );
}

#[test]
fn a_no_file_report_for_a_torrent_that_is_not_held_changes_nothing() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:3", &torrent_of(HASH)).expect("a torrent plays");
    fixture.engine.report(no_file(OTHER_HASH));
    mpv_could_not_open(&fixture);

    let published = fixture.host.sample().expect("a failed open is published");

    assert_eq!(
        published.playback.failure.as_deref(),
        Some(MPV_WORDS),
        "the report was about another torrent"
    );
}

#[test]
fn the_sentence_of_one_open_is_not_the_failure_of_the_next() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:3", &torrent_of(HASH)).expect("a torrent plays");
    fixture.engine.report(no_file(HASH));
    mpv_could_not_open(&fixture);
    fixture.host.sample();

    play(&mut fixture, "tt0903747:1:4", &torrent_of(HASH)).expect("another episode plays");
    mpv_could_not_open(&fixture);
    let published = fixture.host.sample().expect("a failed open is published");

    assert_eq!(
        published.playback.failure.as_deref(),
        Some(MPV_WORDS),
        "a new open starts without the last one's sentence"
    );
}

#[test]
fn a_no_file_failed_open_lets_go_of_the_held_torrent_and_keeps_the_engines_sentence() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:3", &torrent_of(HASH)).expect("a torrent plays");
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Finding, 4, 0));
    opening(&fixture);
    fixture.host.sample();
    assert!(fixture.host.snapshot().playback.torrent.is_some());

    fixture.engine.report(no_file(HASH));
    mpv_could_not_open(&fixture);
    let published = fixture.host.sample().expect("a failed open is published");

    assert_eq!(published.playback.state, PlaybackState::Idle);
    assert_eq!(published.playback.failure.as_deref(), Some(NO_FILE));
    assert_eq!(
        published.playback.torrent, None,
        "a failed open clears the Torrent status"
    );
    assert_eq!(
        fixture.engine.let_gos(),
        vec![hash(HASH)],
        "a failed open lets go of the held torrent so its cache does not sit on disk"
    );

    // A later sample tick keeps the engine's sentence and does not let go twice.
    assert_eq!(fixture.host.sample(), None);
    assert_eq!(
        fixture.host.snapshot().playback.failure.as_deref(),
        Some(NO_FILE)
    );
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn an_mpv_open_failure_lets_go_of_the_held_torrent_and_clears_torrent_status() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:3", &torrent_of(HASH)).expect("a torrent plays");
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 6, 1_500_000));
    opening(&fixture);
    fixture.host.sample();
    assert!(fixture.host.snapshot().playback.torrent.is_some());

    mpv_could_not_open(&fixture);
    let published = fixture.host.sample().expect("a failed open is published");

    assert_eq!(published.playback.state, PlaybackState::Idle);
    assert_eq!(published.playback.failure.as_deref(), Some(MPV_WORDS));
    assert_eq!(published.playback.torrent, None);
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);

    // Stopping after the failed open does not let go a second time.
    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

// ── The give-up while opening ───────────────────────────────────────────────

const SECOND: i64 = 1000;
const NOBODY_SHARING: &str = "Nobody is sharing this torrent right now.";

/// A torrent served and still opening: the Player says so, and nothing has
/// been reported by the engine yet.
fn opening_torrent() -> Fixture {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &torrent_of(HASH)).expect("a torrent plays");
    opening(&fixture);
    fixture
}

fn gave_up(fixture: &Fixture) -> bool {
    fixture.host.snapshot().playback.failure.as_deref() == Some(NOBODY_SHARING)
}

#[test]
fn a_torrent_with_no_fetching_report_for_sixty_seconds_is_given_up_while_opening() {
    let mut fixture = opening_torrent();

    fixture.clock.tick(60 * SECOND);
    let snapshot = fixture
        .host
        .sample()
        .expect("the end of a Stream is something every client is told");

    let playback = snapshot.playback;
    assert_eq!(playback.state, PlaybackState::Idle);
    assert_eq!(playback.failure.as_deref(), Some(NOBODY_SHARING));
    assert!(
        playback.now_playing.is_some(),
        "the client that pressed play is told which Stream failed"
    );
    assert_eq!(fixture.player.stopped(), 1, "the Player is stopped");
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn fifty_nine_seconds_without_a_fetching_report_is_not_yet_a_give_up() {
    let mut fixture = opening_torrent();

    fixture.clock.tick(59 * SECOND);
    fixture.host.sample();

    assert!(!gave_up(&fixture));
    assert_eq!(fixture.player.stopped(), 0);
    assert!(fixture.engine.let_gos().is_empty());
}

#[test]
fn the_sixty_seconds_are_counted_from_the_serve_not_from_the_first_tick() {
    let mut fixture = opening_torrent();

    // Nothing ticked for a while; the first tick finds the minute long gone.
    fixture.clock.tick(5 * MINUTE);
    fixture.host.sample();

    assert!(gave_up(&fixture));
}

#[test]
fn finding_reports_do_not_count_as_fetching() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(30 * SECOND);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Finding, 4, 0));
    fixture.host.sample();

    fixture.clock.tick(30 * SECOND);
    fixture.host.sample();

    assert!(
        gave_up(&fixture),
        "peers were found, but nothing is fetched"
    );
}

#[test]
fn a_fetching_report_with_peers_ends_the_wait_for_one_for_good() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(10 * SECOND);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 3, 100_000));
    fixture.host.sample();

    fixture.clock.tick(10 * MINUTE);
    fixture.host.sample();

    assert!(!gave_up(&fixture));
    assert_eq!(fixture.player.stopped(), 0);
}

#[test]
fn fetching_with_no_peers_for_sixty_seconds_straight_is_given_up() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(10 * SECOND);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 0, 0));
    fixture.host.sample();

    fixture.clock.tick(59 * SECOND);
    fixture.host.sample();
    assert!(!gave_up(&fixture), "59 s of no peers is not enough");

    fixture.clock.tick(SECOND);
    fixture.host.sample();
    assert!(gave_up(&fixture));
    assert_eq!(fixture.player.stopped(), 1);
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn the_zero_peer_minute_runs_on_through_readings_that_keep_saying_zero() {
    let mut fixture = opening_torrent();
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 0, 0));
    fixture.host.sample();

    for _ in 0..59 {
        fixture.clock.tick(SECOND);
        fixture
            .engine
            .report(status(HASH, TorrentPhase::Fetching, 0, 0));
        fixture.host.sample();
    }
    assert!(!gave_up(&fixture));

    fixture.clock.tick(SECOND);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 0, 0));
    fixture.host.sample();
    assert!(gave_up(&fixture));
}

#[test]
fn any_peer_resets_the_zero_peer_minute() {
    let mut fixture = opening_torrent();
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 0, 0));
    fixture.host.sample();
    fixture.clock.tick(50 * SECOND);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 1, 20_000));
    fixture.host.sample();
    fixture.clock.tick(10 * SECOND);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 0, 0));
    fixture.host.sample();

    // 69 s since the first zero, but only 59 s since the peers went again.
    fixture.clock.tick(59 * SECOND);
    fixture.host.sample();
    assert!(!gave_up(&fixture));

    fixture.clock.tick(SECOND);
    fixture.host.sample();
    assert!(gave_up(&fixture));
}

#[test]
fn a_status_of_another_torrent_does_not_count() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(10 * SECOND);
    fixture
        .engine
        .report(status(OTHER_HASH, TorrentPhase::Fetching, 9, 1_000_000));
    fixture.host.sample();

    fixture.clock.tick(50 * SECOND);
    fixture.host.sample();

    assert!(gave_up(&fixture), "a reading of another torrent is no news");
}

#[test]
fn a_torrent_that_is_playing_is_never_given_up_on_however_long_it_waits() {
    let mut fixture = opening_torrent();
    is_playing(&fixture, 1.0);
    fixture.host.sample();

    fixture.clock.tick(30 * MINUTE);
    fixture.host.sample();

    assert!(!gave_up(&fixture));
    assert_eq!(
        fixture.host.snapshot().playback.state,
        PlaybackState::Playing
    );
    assert_eq!(fixture.player.stopped(), 0);
    assert!(fixture.engine.let_gos().is_empty());
}

#[test]
fn zero_peers_while_playing_never_gives_up() {
    let mut fixture = opening_torrent();
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 0, 0));
    fixture.host.sample();
    fixture.clock.tick(10 * SECOND);
    is_playing(&fixture, 1.0);
    fixture.host.sample();

    for _ in 0..10 {
        fixture.clock.tick(MINUTE);
        fixture
            .engine
            .report(status(HASH, TorrentPhase::Fetching, 0, 0));
        fixture.host.sample();
    }

    assert!(!gave_up(&fixture));
    assert_eq!(
        fixture.host.snapshot().playback.state,
        PlaybackState::Playing
    );
    assert_eq!(fixture.player.stopped(), 0);
}

#[test]
fn a_report_that_the_stream_is_playing_in_the_tick_the_minute_ends_wins() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(61 * SECOND);
    is_playing(&fixture, 0.5);

    fixture.host.sample();

    assert!(!gave_up(&fixture));
    assert_eq!(
        fixture.host.snapshot().playback.state,
        PlaybackState::Playing
    );
}

#[test]
fn a_paused_or_ended_torrent_is_never_given_up_on_either() {
    let mut fixture = opening_torrent();
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 600.0);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 0, 0));
    fixture.host.sample();

    fixture.clock.tick(5 * MINUTE);
    fixture.host.sample();
    assert!(!gave_up(&fixture), "paused");

    reach_the_end(&mut fixture);
    fixture.clock.tick(2 * MINUTE);
    fixture.host.sample();
    assert!(!gave_up(&fixture), "ended");
}

#[test]
fn a_direct_stream_never_gives_up_however_long_it_opens() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("plays");
    opening(&fixture);

    fixture.clock.tick(10 * MINUTE);
    fixture.host.sample();

    assert!(!gave_up(&fixture));
    assert_eq!(fixture.player.stopped(), 0);
}

#[test]
fn a_direct_stream_never_gives_up_mid_play() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("plays");
    is_playing(&fixture, 5.0);
    fixture.host.sample();

    fixture.clock.tick(30 * MINUTE);
    fixture.host.sample();

    assert!(!gave_up(&fixture));
    assert_eq!(fixture.player.stopped(), 0);
}

#[test]
fn a_player_that_failed_the_open_keeps_its_own_failure() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(61 * SECOND);
    fixture.player.now_reporting(Observation {
        failure: Some("Could not open the Stream.".to_owned()),
        ..Observation::idle()
    });

    fixture.host.sample();

    assert_eq!(
        fixture.host.snapshot().playback.failure.as_deref(),
        Some("Could not open the Stream.")
    );
}

#[test]
fn the_give_up_is_published_once_and_never_restarts_the_stream() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(60 * SECOND);
    assert!(fixture.host.sample().is_some());

    fixture.clock.tick(5 * MINUTE);
    assert!(fixture.host.sample().is_none(), "nothing more to tell");

    assert_eq!(fixture.engine.serves().len(), 1);
    assert_eq!(fixture.player.opened().len(), 1);
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn a_stop_after_a_give_up_clears_the_failure_without_letting_go_twice() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(60 * SECOND);
    fixture.host.sample();

    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));

    assert_eq!(fixture.host.snapshot().playback.failure, None);
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn a_stream_played_after_a_give_up_gets_its_own_sixty_seconds() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(60 * SECOND);
    fixture.host.sample();

    play(&mut fixture, "tt0903747:1:2", &torrent_of(OTHER_HASH)).expect("another plays");
    opening(&fixture);
    fixture.clock.tick(59 * SECOND);
    fixture.host.sample();
    assert!(!gave_up(&fixture), "the clock began again at this serve");

    fixture.clock.tick(SECOND);
    fixture.host.sample();
    assert!(gave_up(&fixture));
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH), hash(OTHER_HASH)]);
}

#[test]
fn a_stream_that_replaces_an_opening_one_measures_from_its_own_serve() {
    let mut fixture = opening_torrent();
    fixture.clock.tick(40 * SECOND);
    fixture.host.sample();

    play(&mut fixture, "tt0903747:1:2", &torrent_of(OTHER_HASH)).expect("another plays");
    opening(&fixture);
    fixture.clock.tick(30 * SECOND);
    fixture.host.sample();

    assert!(
        !gave_up(&fixture),
        "30 s after its own serve, 70 s after the first"
    );
}

// ── The engine exiting ──────────────────────────────────────────────────────

const STOPPED_TWICE: &str = "The torrent engine stopped twice while playing this Stream.";

fn engine_exits(fixture: &Fixture) {
    fixture.engine.report(TorrentReport::Exited);
}

/// A torrent playing at `position`, the Player having said so.
fn playing_torrent_at(position: f64) -> Fixture {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, position);
    fixture.host.sample();
    fixture
}

#[test]
fn the_engine_exiting_while_a_torrent_plays_serves_it_again_and_reopens_at_the_position() {
    let mut fixture = playing_torrent_at(600.0);
    let limits_before = fixture.engine.limits().len();
    engine_exits(&fixture);

    let published = fixture
        .host
        .sample()
        .expect("opening again is something every client is told");

    let serves = fixture.engine.serves();
    assert_eq!(serves.len(), 2, "served again");
    assert_eq!(
        serves[1], serves[0],
        "the same torrent, with the same hints"
    );
    let openings = fixture.player.openings();
    assert_eq!(openings.len(), 2);
    assert!(openings[1].0.starts_with(LOOPBACK));
    assert_ne!(openings[1].0, openings[0].0, "the fresh engine's own URL");
    assert_eq!(openings[1].1, Some(600.0), "at the held position");
    assert_eq!(published.playback.state, PlaybackState::Opening);
    assert_eq!(
        published.playback.torrent,
        Some(TorrentStatus {
            phase: TorrentPhase::Finding,
            peers: 0,
            rate: 0,
        }),
        "the opening block draws as normal, finding the torrent"
    );
    assert_eq!(
        published
            .playback
            .now_playing
            .as_ref()
            .map(|now| now.video.id.as_str()),
        Some("tt0903747:1:2"),
        "the same Stream"
    );
    assert_eq!(fixture.engine.let_gos(), Vec::<InfoHash>::new());
    assert_eq!(fixture.player.stopped(), 0, "no stop, no end");
    assert!(
        fixture.engine.limits().len() > limits_before,
        "the engine is told the limits again, so the fresh child has them"
    );
    assert_eq!(
        fixture.engine.limits().last(),
        fixture.engine.limits().first(),
        "the current limits, as the preferences make them"
    );
}

#[test]
fn the_limits_told_again_are_the_current_ones() {
    let mut fixture = playing_torrent_at(600.0);
    dispatch(
        &mut fixture,
        serde_json::json!({ "type": "set_torrent_cache", "megabytes": 8000 }),
    );
    let told = *fixture.engine.limits().last().expect("limits were told");
    engine_exits(&fixture);

    fixture.host.sample();

    let after = fixture.engine.limits();
    assert!(after.len() >= 2);
    assert_eq!(after.last(), Some(&told));
    assert_eq!(told.cache_bytes, 8_000_000_000);
}

#[test]
fn a_paused_stream_reopens_paused() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    is_playing(&fixture, 600.0);
    fixture.host.sample();
    paused_at(&mut fixture, 600.0);
    let told_before = fixture.player.tellings().len();
    engine_exits(&fixture);

    fixture.host.sample().expect("opening again");

    assert_eq!(fixture.player.openings()[1].1, Some(600.0));
    assert_eq!(
        fixture.player.tellings()[told_before..],
        [Telling::Pause(true)],
        "the Player is told to hold the picture, as it was"
    );
}

#[test]
fn a_playing_stream_reopens_playing() {
    let mut fixture = playing_torrent_at(600.0);
    let told_before = fixture.player.tellings().len();
    engine_exits(&fixture);

    fixture.host.sample().expect("opening again");

    assert_eq!(
        fixture.player.tellings()[told_before..],
        [] as [Telling; 0],
        "a Stream that was playing is not told to pause"
    );
}

#[test]
fn a_stream_still_opening_when_the_engine_exits_is_opened_again() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("a torrent plays");
    opening(&fixture);
    fixture.host.sample();
    engine_exits(&fixture);

    let published = fixture.host.sample().expect("opening again");

    assert_eq!(fixture.engine.serves().len(), 2);
    assert_eq!(fixture.player.openings().len(), 2);
    assert_eq!(published.playback.state, PlaybackState::Opening);
}

#[test]
fn a_restarted_stream_goes_on_from_what_the_player_reports_next() {
    let mut fixture = playing_torrent_at(600.0);
    engine_exits(&fixture);
    fixture.host.sample().expect("opening again");

    is_playing(&fixture, 601.0);
    let published = fixture.host.sample().expect("the Player reports again");

    assert_eq!(published.playback.state, PlaybackState::Playing);
    assert_eq!(published.playback.failure, None);
}

#[test]
fn a_second_exit_during_the_same_stream_ends_it_with_a_sentence() {
    let mut fixture = playing_torrent_at(600.0);
    engine_exits(&fixture);
    fixture.host.sample().expect("the one restart");
    is_playing(&fixture, 605.0);
    fixture.host.sample();
    engine_exits(&fixture);

    let published = fixture
        .host
        .sample()
        .expect("the end of a Stream is something every client is told");

    assert_eq!(published.playback.state, PlaybackState::Idle);
    assert_eq!(published.playback.failure.as_deref(), Some(STOPPED_TWICE));
    assert!(
        published.playback.now_playing.is_some(),
        "the client is told which Stream failed"
    );
    assert_eq!(fixture.engine.serves().len(), 2, "not restarted again");
    assert_eq!(fixture.player.openings().len(), 2, "not reopened again");
    assert_eq!(fixture.player.stopped(), 1, "the Player is told to stop");
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn a_second_exit_straight_after_the_first_is_the_second() {
    let mut fixture = playing_torrent_at(600.0);
    engine_exits(&fixture);
    fixture.host.sample().expect("the one restart");
    engine_exits(&fixture);

    let published = fixture.host.sample().expect("the end");

    assert_eq!(published.playback.failure.as_deref(), Some(STOPPED_TWICE));
}

#[test]
fn two_exit_reports_in_one_tick_are_one_dead_engine_and_one_restart() {
    let mut fixture = playing_torrent_at(600.0);
    engine_exits(&fixture);
    engine_exits(&fixture);

    let published = fixture.host.sample().expect("a Snapshot");

    assert_eq!(published.playback.state, PlaybackState::Opening);
    assert_eq!(published.playback.failure, None);
    assert_eq!(
        fixture.engine.serves().len(),
        2,
        "served once more, not twice"
    );
}

#[test]
fn a_stream_that_ended_this_way_stays_ended_and_later_exits_are_nothing() {
    let mut fixture = playing_torrent_at(600.0);
    engine_exits(&fixture);
    fixture.host.sample();
    engine_exits(&fixture);
    fixture.host.sample().expect("the end");
    engine_exits(&fixture);

    assert_eq!(fixture.host.sample(), None);
    assert_eq!(fixture.engine.serves().len(), 2);
}

#[test]
fn a_new_stream_starts_the_count_over() {
    let mut fixture = playing_torrent_at(600.0);
    engine_exits(&fixture);
    fixture.host.sample().expect("the one restart");

    play(&mut fixture, "tt0903747:1:3", &torrent_of(OTHER_HASH)).expect("another torrent plays");
    is_playing(&fixture, 30.0);
    fixture.host.sample();
    engine_exits(&fixture);
    let published = fixture.host.sample().expect("restarted once more");

    assert_eq!(published.playback.state, PlaybackState::Opening);
    assert_eq!(published.playback.failure, None);
    assert_eq!(
        fixture.engine.serves().last().unwrap().info_hash,
        hash(OTHER_HASH)
    );
}

#[test]
fn another_file_of_the_same_torrent_is_a_new_stream_for_the_count() {
    let mut fixture = playing_torrent_at(600.0);
    engine_exits(&fixture);
    fixture.host.sample().expect("the one restart");
    play(&mut fixture, "tt0903747:1:3", &torrent_of(HASH)).expect("the next episode plays");
    is_playing(&fixture, 30.0);
    fixture.host.sample();
    engine_exits(&fixture);

    let published = fixture.host.sample().expect("restarted");

    assert_eq!(published.playback.state, PlaybackState::Opening);
}

#[test]
fn an_exit_with_nothing_playing_is_ignored() {
    let mut fixture = fixture();
    engine_exits(&fixture);

    assert_eq!(fixture.host.sample(), None);

    assert!(fixture.engine.serves().is_empty());
    assert!(fixture.player.openings().is_empty());
    assert_eq!(fixture.host.snapshot().playback.failure, None);
}

#[test]
fn an_exit_while_a_direct_stream_plays_is_ignored() {
    let mut fixture = fixture();
    play(&mut fixture, "tt0903747:1:1", &direct("1080p", DIRECT)).expect("plays");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    engine_exits(&fixture);

    assert_eq!(fixture.host.sample(), None);

    assert!(fixture.engine.serves().is_empty());
    assert_eq!(fixture.player.openings().len(), 1);
}

#[test]
fn an_exit_after_a_stop_is_ignored_and_the_next_serve_starts_the_engine_as_on_first_use() {
    let mut fixture = playing_torrent_at(600.0);
    dispatch(&mut fixture, serde_json::json!({ "type": "stop_playback" }));
    engine_exits(&fixture);

    assert_eq!(fixture.host.sample(), None);
    assert_eq!(fixture.engine.serves().len(), 1);

    play(&mut fixture, "tt0903747:1:2", &torrent_of(HASH)).expect("plays again");
    assert_eq!(fixture.engine.serves().len(), 2, "an ordinary serve");
    is_playing(&fixture, 10.0);
    fixture.host.sample();
    engine_exits(&fixture);
    let published = fixture.host.sample().expect("a restart is still owed");
    assert_eq!(published.playback.state, PlaybackState::Opening);
}

#[test]
fn an_exit_while_the_stream_is_ended_is_ignored() {
    let mut fixture = playing_torrent_at(600.0);
    reach_the_end(&mut fixture);
    let before = fixture.host.snapshot().playback;
    engine_exits(&fixture);

    assert_eq!(fixture.host.sample(), None);

    assert_eq!(fixture.host.snapshot().playback, before);
    assert_eq!(fixture.engine.serves().len(), 1);
}

#[test]
fn an_exit_after_the_torrent_was_let_go_for_being_idle_is_ignored() {
    let mut fixture = released_while_paused(600.0);
    engine_exits(&fixture);

    assert_eq!(fixture.host.sample(), None);

    assert_eq!(fixture.engine.serves().len(), 1, "nothing is held to serve");
    assert_eq!(fixture.host.snapshot().playback.failure, None);
}

#[test]
fn a_restart_whose_serve_is_refused_ends_the_stream_in_the_engines_words() {
    let mut fixture = playing_torrent_at(600.0);
    fixture
        .engine
        .refuse("The torrent engine could not be started.");
    engine_exits(&fixture);

    let published = fixture.host.sample().expect("the end");

    assert_eq!(published.playback.state, PlaybackState::Idle);
    assert_eq!(
        published.playback.failure.as_deref(),
        Some("The torrent engine could not be started.")
    );
    assert_eq!(fixture.player.stopped(), 1);
    assert_eq!(fixture.engine.let_gos(), vec![hash(HASH)]);
}

#[test]
fn a_restart_does_not_lose_the_position_in_watch_progress() {
    let mut fixture = playing_torrent_at(600.0);
    engine_exits(&fixture);

    fixture.host.sample().expect("opening again");

    let kept = fixture
        .store
        .read_watch_progress()
        .expect("the store reads");
    let entry = kept
        .iter()
        .find(|entry| entry.video.id == "tt0903747:1:2")
        .expect("the Video is in Watch progress");
    assert_eq!(entry.position, Some(600.0));
}

#[test]
fn a_status_of_the_old_engine_does_not_survive_the_restart() {
    let mut fixture = playing_torrent_at(600.0);
    fixture
        .engine
        .report(status(HASH, TorrentPhase::Fetching, 12, 4_200_000));
    fixture.host.sample();
    engine_exits(&fixture);

    let published = fixture.host.sample().expect("opening again");

    assert_eq!(
        published.playback.torrent.map(|torrent| torrent.phase),
        Some(TorrentPhase::Finding)
    );
}
