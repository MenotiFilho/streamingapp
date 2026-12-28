//! Finding a playable Stream and serving a torrent happen outside the change
//! lock: the newest play wins, and the Host answers everybody else meanwhile
//! (ADR-0052). Every wait is a gate the test opens, never a sleep.

use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use host_core::{
    Action, ActionError, AddonProvider, AutoplayPhase, FetchError, Fetcher, FixtureClock,
    FixturePlayer, FixtureTorrentEngine, Host, HostDoor, InMemorySecretStore, InMemoryStore,
    InfoHash, Observation, PlaybackState, Response, ServeRequest, StreamUrl, Telling,
    TorrentEngine, TorrentError, TorrentLimits, TorrentReport, ACTION_VERSION,
    AUTOPLAY_COUNTDOWN_MS,
};

/// A failure guard, not an assertion about speed.
const REACHED: Duration = Duration::from_secs(5);

const ADDON: &str = "org.example.series";
const MANIFEST_URL: &str = "https://series.example.org/manifest.json";
const SERIES_META: &str = include_str!("fixtures/cinemeta-meta-series.json");
const SERIES_ID: &str = "tt0903747";
const HASH: &str = "61065ea115b7cc3e8db9fb5ab1f6f327f08bd1c9";
const OTHER_HASH: &str = "c12fe1c06bba254a9dc9f519b335aa7c1367a88a";
/// 2026-11-17 00:00:00 UTC: after every air date the fixture lists.
const NOW: i64 = 1_794_873_600_000;

/// A needle, and the two ends a parked call reports and waits on.
type Gate = (String, mpsc::Sender<()>, mpsc::Receiver<()>);

/// Calls whose key contains a held needle park until the test releases them.
#[derive(Default)]
struct Gates(Mutex<Vec<Gate>>);

struct Held {
    entered: mpsc::Receiver<()>,
    release: mpsc::Sender<()>,
}

impl Held {
    fn wait(&self) {
        self.entered
            .recv_timeout(REACHED)
            .expect("the call was never made");
    }

    fn release(&self) {
        let _ = self.release.send(());
    }
}

impl Gates {
    /// Park the next call whose key contains `needle`.
    fn hold(&self, needle: &str) -> Held {
        let (entered, was_entered) = mpsc::channel();
        let (release, released) = mpsc::channel();
        self.0
            .lock()
            .unwrap()
            .push((needle.to_owned(), entered, released));
        Held {
            entered: was_entered,
            release,
        }
    }

    fn pass(&self, key: &str) {
        let held = {
            let mut gates = self.0.lock().unwrap();
            gates
                .iter()
                .position(|(needle, ..)| key.contains(needle.as_str()))
                .map(|at| gates.remove(at))
        };
        if let Some((_, entered, released)) = held {
            let _ = entered.send(());
            // A test that failed dropped its end: the call goes on.
            let _ = released.recv();
        }
    }
}

/// An Addon offering one Stream per Video: a direct URL naming the Video, or a
/// torrent where the test says so.
#[derive(Default)]
struct Web {
    gates: Gates,
    torrents: Mutex<Vec<(String, String)>>,
    broken: Mutex<Vec<String>>,
}

impl Fetcher for Web {
    fn fetch_with_headers(
        &self,
        url: &str,
        _headers: &[(&str, &str)],
    ) -> Result<String, FetchError> {
        if url == MANIFEST_URL {
            return Ok(format!(
                r#"{{"id":"{ADDON}","name":"{ADDON}","version":"1.0.0",
                     "resources":["meta","stream"],"types":["movie","series"],"catalogs":[]}}"#
            ));
        }
        if url.contains("/meta/") {
            return Ok(SERIES_META.to_owned());
        }
        let decoded = url.replace("%3A", ":");
        self.gates.pass(&decoded);
        let video = decoded
            .rsplit('/')
            .next()
            .and_then(|last| last.strip_suffix(".json"))
            .expect("a stream request names a Video")
            .to_owned();
        if self.broken.lock().unwrap().contains(&video) {
            return Ok("not an answer".to_owned());
        }
        let torrent = self
            .torrents
            .lock()
            .unwrap()
            .iter()
            .find(|(of, _)| *of == video)
            .map(|(_, hash)| hash.clone());
        Ok(match torrent {
            Some(hash) => format!(r#"{{"streams":[{{"name":"t","infoHash":"{hash}"}}]}}"#),
            None => format!(
                r#"{{"streams":[{{"name":"d","url":"{}"}}]}}"#,
                url_of(&video)
            ),
        })
    }
}

fn url_of(video: &str) -> String {
    format!(
        "https://stream.example.org/v/{}.mkv",
        video.replace(':', "-")
    )
}

/// The fixture engine, with gates on its serves.
#[derive(Default)]
struct Engine {
    gates: Gates,
    fixture: FixtureTorrentEngine,
}

impl TorrentEngine for Engine {
    fn serve(&self, request: &ServeRequest) -> Result<StreamUrl, TorrentError> {
        self.gates.pass(request.info_hash.as_str());
        self.fixture.serve(request)
    }
    fn let_go(&self, info_hash: &InfoHash) {
        self.fixture.let_go(info_hash);
    }
    fn set_limits(&self, limits: TorrentLimits) {
        self.fixture.set_limits(limits);
    }
    fn reports(&self) -> Vec<TorrentReport> {
        self.fixture.reports()
    }
}

struct Fixture {
    door: Arc<HostDoor>,
    web: Arc<Web>,
    engine: Arc<Engine>,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
    store: Arc<InMemoryStore>,
}

fn fixture() -> Fixture {
    let web = Arc::new(Web::default());
    let engine = Arc::new(Engine::default());
    let player = Arc::new(FixturePlayer::new());
    let clock = Arc::new(FixtureClock::new().at(NOW));
    let store = Arc::new(InMemoryStore::new());
    let host = Host::new(
        store.clone(),
        web.clone(),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(AddonProvider::new(web.clone())),
        player.clone(),
        clock.clone(),
    )
    .expect("a Host over in-memory seams starts")
    .with_torrent_engine(engine.clone());
    let door = Arc::new(HostDoor::new(host));
    door.dispatch(action(serde_json::json!({
        "type": "add_addon", "url": MANIFEST_URL,
    })))
    .expect("the Addon is configured");
    Fixture {
        door,
        web,
        engine,
        player,
        clock,
        store,
    }
}

fn action(body: serde_json::Value) -> Action {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    Action::parse(&envelope).unwrap_or_else(|error| panic!("{envelope} should parse: {error}"))
}

fn episode(number: u32) -> String {
    format!("{SERIES_ID}:1:{number}")
}

fn play_stream(number: u32, playback: serde_json::Value) -> Action {
    action(serde_json::json!({
        "type": "play_stream",
        "video": { "type": "series", "id": episode(number) },
        "addon": ADDON,
        "title": {
            "addon": ADDON, "id": SERIES_ID, "type": "series",
            "name": "A series", "poster": null,
        },
        "stream": { "name": "1080p", "playback": playback },
    }))
}

fn play_direct(number: u32) -> Action {
    play_stream(
        number,
        serde_json::json!({ "kind": "direct", "url": url_of(&episode(number)) }),
    )
}

fn play_torrent(number: u32, hash: &str) -> Action {
    play_stream(
        number,
        serde_json::json!({ "kind": "torrent", "infoHash": hash, "sources": [] }),
    )
}

fn resume(number: u32) -> Action {
    action(serde_json::json!({
        "type": "resume", "video": { "type": "series", "id": episode(number) },
    }))
}

fn simple(kind: &str) -> Action {
    action(serde_json::json!({ "type": kind }))
}

fn set_paused(paused: bool) -> Action {
    action(serde_json::json!({ "type": "set_paused", "paused": paused }))
}

type Answered = mpsc::Receiver<Result<Response, ActionError>>;

impl Fixture {
    /// Take an Action on its own thread, as a client's connection does.
    fn ask(&self, action: Action) -> Answered {
        let (answer, answered) = mpsc::channel();
        let door = self.door.clone();
        thread::spawn(move || drop(answer.send(door.dispatch(action))));
        answered
    }

    fn take(&self, action: Action) -> Response {
        answered(&self.ask(action)).expect("the Action is taken")
    }

    fn report(&self, state: PlaybackState) {
        self.report_at(state, 120.0);
    }

    fn report_at(&self, state: PlaybackState, position: f64) {
        self.player.now_reporting(Observation {
            state,
            position: Some(position),
            duration: Some(2820.0),
            ..Observation::idle()
        });
        self.sample();
    }

    /// `sample()` on its own thread: a blocked one fails rather than hangs.
    fn sample(&self) {
        let (done, finished) = mpsc::channel();
        let door = self.door.clone();
        thread::spawn(move || drop(done.send(door.sample())));
        finished
            .recv_timeout(REACHED)
            .expect("sample() waited for the play");
    }

    /// The Video playing, asked the way a greeting asks.
    fn playing(&self) -> Option<String> {
        let (done, finished) = mpsc::channel();
        let door = self.door.clone();
        thread::spawn(move || drop(done.send(door.snapshot())));
        let snapshot = finished
            .recv_timeout(REACHED)
            .expect("snapshot() waited for the play");
        snapshot.playback.now_playing.map(|now| now.video.id)
    }

    /// Episodes 1 and 2 played once each, so both can be resumed; 2 is playing.
    fn with_two_played(self) -> Self {
        self.take(play_direct(1));
        self.report(PlaybackState::Playing);
        self.take(play_direct(2));
        self.report(PlaybackState::Playing);
        self
    }

    fn opened(&self) -> usize {
        self.player.openings().len()
    }
}

fn answered(receiver: &Answered) -> Result<Response, ActionError> {
    receiver
        .recv_timeout(REACHED)
        .expect("the Action was never answered")
}

fn assert_quiet(result: Result<Response, ActionError>) {
    let response = result.expect("a play that lost raises no alert");
    assert!(response.snapshots.is_empty(), "it changed nothing");
    assert!(response.answer.is_none());
}

#[test]
fn the_host_answers_while_a_resume_looks_for_streams() {
    let fixture = fixture().with_two_played();
    let gate = fixture.web.gates.hold(&episode(1));
    let resumed = fixture.ask(resume(1));
    gate.wait();

    fixture.sample();
    assert_eq!(fixture.playing(), Some(episode(2)));
    fixture.take(set_paused(true));

    gate.release();
    answered(&resumed).expect("the resume plays");
    assert_eq!(fixture.playing(), Some(episode(1)));
}

#[test]
fn the_host_answers_while_the_engine_starts_a_torrent() {
    let fixture = fixture().with_two_played();
    let gate = fixture.engine.gates.hold(HASH);
    let played = fixture.ask(play_torrent(3, HASH));
    gate.wait();

    fixture.sample();
    assert_eq!(fixture.playing(), Some(episode(2)));
    fixture.take(set_paused(true));

    gate.release();
    answered(&played).expect("the torrent plays");
    assert_eq!(fixture.playing(), Some(episode(3)));
}

#[test]
fn a_late_answer_does_not_replace_the_newest_play() {
    let fixture = fixture().with_two_played();
    let gate = fixture.web.gates.hold(&episode(1));
    let older = fixture.ask(resume(1));
    gate.wait();

    fixture.take(play_direct(3));
    let opened = fixture.opened();
    gate.release();

    assert_quiet(answered(&older));
    assert_eq!(fixture.playing(), Some(episode(3)));
    assert_eq!(fixture.opened(), opened);
}

#[test]
fn an_older_play_answered_first_is_still_the_loser() {
    let fixture = fixture().with_two_played();
    let first = fixture.web.gates.hold(&episode(1));
    let older = fixture.ask(resume(1));
    first.wait();
    let second = fixture.web.gates.hold(&episode(2));
    let newer = fixture.ask(resume(2));
    second.wait();
    let opened = fixture.opened();

    first.release();
    assert_quiet(answered(&older));
    assert_eq!(fixture.opened(), opened, "the older one opens nothing");

    second.release();
    answered(&newer).expect("the newest plays");
    assert_eq!(fixture.opened(), opened + 1);
}

#[test]
fn a_play_that_fails_after_a_newer_one_succeeded_is_quiet() {
    let fixture = fixture().with_two_played();
    fixture.web.broken.lock().unwrap().push(episode(1));
    let gate = fixture.web.gates.hold(&episode(1));
    let older = fixture.ask(resume(1));
    gate.wait();
    fixture.take(play_direct(3));
    gate.release();

    assert_quiet(answered(&older));
    assert_eq!(fixture.playing(), Some(episode(3)));
}

#[test]
fn a_play_that_fails_alone_is_refused_as_before() {
    let fixture = fixture().with_two_played();
    fixture.web.broken.lock().unwrap().push(episode(1));

    let refused = answered(&fixture.ask(resume(1)));

    assert!(matches!(refused, Err(ActionError::Unplayable(_))));
    assert_eq!(fixture.playing(), Some(episode(2)));
}

#[test]
fn a_stop_cancels_the_play_being_resolved() {
    let fixture = fixture().with_two_played();
    let gate = fixture.web.gates.hold(&episode(1));
    let resumed = fixture.ask(resume(1));
    gate.wait();
    fixture.take(simple("stop_playback"));
    let opened = fixture.opened();
    gate.release();

    assert_quiet(answered(&resumed));
    assert_eq!(fixture.playing(), None);
    assert_eq!(fixture.opened(), opened);
}

#[test]
fn a_stop_cancels_a_first_play_with_nothing_on_screen_yet() {
    let fixture = fixture();
    let gate = fixture.engine.gates.hold(HASH);
    let played = fixture.ask(play_torrent(1, HASH));
    gate.wait();
    assert_quiet(answered(&fixture.ask(simple("stop_playback"))));
    gate.release();

    assert_quiet(answered(&played));
    assert_eq!(fixture.playing(), None);
    assert_eq!(
        fixture.engine.fixture.let_gos(),
        vec![InfoHash::parse(HASH).unwrap()],
        "the torrent it started is let go"
    );
}

#[test]
fn a_losing_torrent_is_let_go_unless_the_winner_plays_it_too() {
    for (winner, expected) in [(OTHER_HASH, 1), (HASH, 0)] {
        let fixture = fixture();
        let gate = fixture.engine.gates.hold(HASH);
        let older = fixture.ask(play_torrent(1, HASH));
        gate.wait();
        fixture.take(play_torrent(2, winner));
        gate.release();

        assert_quiet(answered(&older));
        assert_eq!(fixture.engine.fixture.let_gos().len(), expected, "{winner}");
    }
}

#[test]
fn stopping_the_stream_of_a_torrent_another_play_is_serving_releases_it_once_resolved() {
    let fixture = fixture();
    fixture.take(play_torrent(1, HASH));
    let gate = fixture.engine.gates.hold(HASH);
    let second = fixture.ask(play_torrent(2, HASH));
    gate.wait();
    fixture.take(simple("stop_playback"));
    gate.release();

    assert_quiet(answered(&second));
    assert_eq!(
        fixture.engine.fixture.let_gos(),
        vec![InfoHash::parse(HASH).unwrap()]
    );
}

/// The countdown armed and run out, with the next episode's Streams held.
fn advancing(fixture: &Fixture) -> Held {
    fixture.take(play_direct(1));
    fixture.report(PlaybackState::Playing);
    fixture.report(PlaybackState::Ended);
    // The episode list is read first, and the countdown starts from its answer.
    fixture.door.wait_for_background_plays();
    let gate = fixture.web.gates.hold(&episode(2));
    fixture.clock.tick(AUTOPLAY_COUNTDOWN_MS);
    fixture.sample();
    gate.wait();
    gate
}

#[test]
fn autoplay_resolves_without_holding_the_host_and_then_plays() {
    let fixture = fixture();
    let gate = advancing(&fixture);

    fixture.sample();
    assert_eq!(fixture.playing(), Some(episode(1)));
    gate.release();
    fixture.door.wait_for_background_plays();

    assert_eq!(fixture.playing(), Some(episode(2)));
    assert!(
        fixture.door.sample().is_some(),
        "the next tick publishes what autoplay opened"
    );
}

#[test]
fn the_owners_play_beats_autoplay() {
    let fixture = fixture();
    let gate = advancing(&fixture);
    fixture.take(play_direct(3));
    let opened = fixture.opened();
    gate.release();
    fixture.door.wait_for_background_plays();

    assert_eq!(fixture.playing(), Some(episode(3)));
    assert_eq!(fixture.opened(), opened);
}

#[test]
fn autoplay_does_not_start_while_the_owners_play_is_being_resolved() {
    let fixture = fixture();
    fixture.take(play_direct(1));
    fixture.report(PlaybackState::Playing);
    fixture.report(PlaybackState::Ended);
    fixture.door.wait_for_background_plays();
    let gate = fixture.engine.gates.hold(HASH);
    let played = fixture.ask(play_torrent(3, HASH));
    gate.wait();
    let asked_next = fixture.web.gates.hold(&episode(2));

    fixture.clock.tick(AUTOPLAY_COUNTDOWN_MS);
    fixture.sample();
    fixture.sample();
    assert!(asked_next.entered.try_recv().is_err());

    gate.release();
    answered(&played).expect("the owner's play");
    assert_eq!(fixture.playing(), Some(episode(3)));
}

#[test]
fn cancelling_autoplay_cancels_the_episode_being_resolved() {
    let fixture = fixture();
    let gate = advancing(&fixture);
    fixture.take(simple("cancel_autoplay"));
    gate.release();
    fixture.door.wait_for_background_plays();

    assert_eq!(fixture.playing(), Some(episode(1)));
    assert!(fixture.door.snapshot().playback.now_playing.is_some());
}

#[test]
fn autoplay_that_finds_no_stream_says_so() {
    let fixture = fixture();
    fixture.web.broken.lock().unwrap().push(episode(2));
    let gate = advancing(&fixture);
    gate.release();
    fixture.door.wait_for_background_plays();

    let snapshot = fixture.door.sample().expect("published");
    assert!(matches!(
        snapshot.playback.autoplay.map(|autoplay| autoplay.phase),
        Some(AutoplayPhase::NoStream { .. })
    ));
}

/// A torrent played, paused and let go for being idle.
fn released(fixture: &Fixture) {
    fixture.take(play_torrent(1, HASH));
    fixture.report(PlaybackState::Playing);
    fixture.take(set_paused(true));
    fixture.report(PlaybackState::Paused);
    fixture.clock.tick(31 * 60 * 1000);
    fixture.sample();
}

#[test]
fn the_host_answers_while_a_released_torrent_is_served_again() {
    let fixture = fixture();
    released(&fixture);
    let gate = fixture.engine.gates.hold(HASH);
    let played = fixture.ask(set_paused(false));
    gate.wait();

    fixture.sample();
    assert_eq!(fixture.playing(), Some(episode(1)));
    let opened = fixture.opened();
    gate.release();
    answered(&played).expect("it reopens");
    assert_eq!(fixture.opened(), opened + 1);
}

#[test]
fn a_stop_while_a_released_torrent_is_served_again_wins() {
    let fixture = fixture();
    released(&fixture);
    let gate = fixture.engine.gates.hold(HASH);
    let played = fixture.ask(set_paused(false));
    gate.wait();
    fixture.take(simple("stop_playback"));
    let opened = fixture.opened();
    gate.release();

    assert_quiet(answered(&played));
    assert_eq!(fixture.opened(), opened);
    assert_eq!(fixture.playing(), None);
}

#[test]
fn the_host_answers_while_the_engine_is_restarted() {
    let fixture = fixture();
    fixture.take(play_torrent(1, HASH));
    fixture.report(PlaybackState::Playing);
    let opened = fixture.opened();
    fixture.engine.fixture.report(TorrentReport::Exited);
    let gate = fixture.engine.gates.hold(HASH);
    fixture.sample();
    gate.wait();

    fixture.sample();
    assert_eq!(fixture.playing(), Some(episode(1)));
    gate.release();
    fixture.door.wait_for_background_plays();
    assert_eq!(fixture.opened(), opened + 1);
}

#[test]
fn a_torrent_let_go_for_being_idle_while_a_play_of_it_resolves_is_kept_for_that_play() {
    let fixture = fixture();
    fixture.take(play_torrent(1, HASH));
    fixture.report(PlaybackState::Playing);
    fixture.take(set_paused(true));
    fixture.report(PlaybackState::Paused);
    let gate = fixture.engine.gates.hold(HASH);
    let next = fixture.ask(play_torrent(2, HASH));
    gate.wait();
    fixture.clock.tick(31 * 60 * 1000);
    fixture.sample();
    gate.release();

    answered(&next).expect("it plays");
    assert!(fixture.engine.fixture.let_gos().is_empty());
}

#[test]
fn a_second_seek_on_a_released_torrent_seeks_the_stream_the_first_reopened() {
    let fixture = fixture();
    released(&fixture);
    let seek = |seconds: f64| {
        action(serde_json::json!({
            "type": "seek", "target": { "kind": "to", "seconds": seconds },
        }))
    };
    let first_gate = fixture.engine.gates.hold(HASH);
    let first = fixture.ask(seek(100.0));
    first_gate.wait();
    let second_gate = fixture.engine.gates.hold(HASH);
    let second = fixture.ask(seek(200.0));
    second_gate.wait();
    let opened = fixture.opened();

    first_gate.release();
    answered(&first).expect("the first seek reopens");
    second_gate.release();
    answered(&second).expect("the second seek is told to the Player");

    assert_eq!(fixture.opened(), opened + 1);
    assert!(fixture
        .player
        .tellings()
        .iter()
        .any(|telling| matches!(telling, Telling::Seek(_))));
}

// A store that refuses the Watch progress of a play (ADR-0062).

/// Where the store has a Video, or `None` where it holds nothing of it.
fn stored(fixture: &Fixture, number: u32) -> Option<Option<f64>> {
    fixture
        .store
        .persisted_watch()
        .into_iter()
        .find(|entry| entry.video.id == episode(number))
        .map(|entry| entry.position)
}

/// The play answered as one that worked, and the Host is on `number`.
fn assert_stands(fixture: &Fixture, response: &Response, number: u32) {
    assert!(!response.snapshots.is_empty(), "every client is told");
    assert_eq!(fixture.playing(), Some(episode(number)));
}

#[test]
fn a_play_the_store_refuses_stands_and_a_later_write_keeps_it() {
    let fixture = fixture().with_two_played();
    fixture.store.failing_writes();

    let response = fixture.take(play_direct(3));
    assert_stands(&fixture, &response, 3);

    fixture.report_at(PlaybackState::Playing, 30.0);
    assert_eq!(stored(&fixture, 3), None);
    assert_eq!(stored(&fixture, 2), Some(Some(120.0)));

    fixture.store.working_writes();
    fixture.report_at(PlaybackState::Playing, 40.0);
    assert_eq!(stored(&fixture, 3), Some(Some(40.0)));
    assert_eq!(stored(&fixture, 2), Some(Some(120.0)));
}

#[test]
fn a_resume_the_store_refuses_stands() {
    let fixture = fixture().with_two_played();
    fixture.store.failing_writes();

    let response = fixture.take(resume(1));
    assert_stands(&fixture, &response, 1);
}

#[test]
fn an_episode_step_the_store_refuses_stands() {
    let fixture = fixture();
    fixture.take(play_direct(1));
    fixture.report(PlaybackState::Playing);
    fixture.store.failing_writes();

    let response = fixture.take(simple("next_episode"));
    assert_stands(&fixture, &response, 2);
}

#[test]
fn a_stream_switch_the_store_refuses_stands() {
    let fixture = fixture().with_two_played();
    fixture.store.failing_writes();
    let other = "https://stream.example.org/v/other.mkv";

    let response = fixture.take(action(serde_json::json!({
        "type": "switch_stream",
        "addon": ADDON,
        "stream": { "name": "720p", "playback": { "kind": "direct", "url": other } },
    })));

    assert_stands(&fixture, &response, 2);
    assert_eq!(fixture.player.openings().last().unwrap().0, other);
}

#[test]
fn a_reopen_the_store_refuses_stands() {
    let fixture = fixture();
    released(&fixture);
    let opened = fixture.opened();
    fixture.store.failing_writes();

    let response = fixture.take(set_paused(false));

    assert_stands(&fixture, &response, 1);
    assert_eq!(fixture.opened(), opened + 1);
}

#[test]
fn autoplays_episode_stands_when_the_store_refuses_it() {
    let fixture = fixture();
    let gate = advancing(&fixture);
    fixture.store.failing_writes();
    gate.release();
    fixture.door.wait_for_background_plays();

    assert_eq!(fixture.playing(), Some(episode(2)));
    let autoplay = fixture.door.snapshot().playback.autoplay;
    assert!(autoplay.is_none(), "no failure is told");
}

#[test]
fn a_restart_after_the_engine_exits_stands_when_the_store_refuses_it() {
    let fixture = fixture();
    fixture.take(play_torrent(1, HASH));
    fixture.report(PlaybackState::Playing);
    let opened = fixture.opened();
    fixture.store.failing_writes();

    fixture.engine.fixture.report(TorrentReport::Exited);
    fixture.sample();
    fixture.door.wait_for_background_plays();

    assert_eq!(fixture.opened(), opened + 1);
    assert_eq!(fixture.playing(), Some(episode(1)));
    let playback = fixture.door.snapshot().playback;
    assert_ne!(playback.state, PlaybackState::Idle, "the Stream goes on");
}

#[test]
fn what_is_not_a_play_is_still_refused_whole_by_a_failing_store() {
    let fixture = fixture().with_two_played();
    fixture.store.failing_writes();
    let before = fixture.door.snapshot();

    // Both write Watch progress too; only a play goes on without it.
    for refused in [
        set_paused(true),
        action(serde_json::json!({
            "type": "mark_watched", "title": { "type": "series", "id": SERIES_ID },
        })),
    ] {
        assert!(matches!(
            answered(&fixture.ask(refused)),
            Err(ActionError::Store { .. })
        ));
    }

    assert_eq!(fixture.door.snapshot(), before);
}
