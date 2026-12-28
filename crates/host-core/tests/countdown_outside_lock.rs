//! The episode list read when an episode ends is read outside the change lock:
//! everybody else is answered meanwhile, the end is told together with what
//! comes after it, and a late answer counts down only to the episode still
//! waiting for it (ADR-0040). Every wait is a gate the test opens.

use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use host_core::{
    Action, AddonProvider, AutoplayPhase, FetchError, Fetcher, FixtureClock, FixturePlayer, Host,
    HostDoor, InMemorySecretStore, InMemoryStore, Observation, PlaybackState, Response, Snapshot,
    ACTION_VERSION, AUTOPLAY_COUNTDOWN_MS,
};

/// A failure guard, not an assertion about speed.
const REACHED: Duration = Duration::from_secs(5);

const ADDON: &str = "org.example.series";
const MANIFEST_URL: &str = "https://series.example.org/manifest.json";
const SERIES_ID: &str = "tt0903747";

/// 2026-11-17 00:00:00 UTC: after every air date listed.
const NOW: i64 = 1_794_873_600_000;

type Gate = (mpsc::Sender<()>, mpsc::Receiver<()>);

/// An Addon whose next `meta` answer can be held, fail or panic.
#[derive(Default)]
struct Web {
    held: Mutex<Option<Gate>>,
    asks: Mutex<usize>,
    broken: Mutex<Option<Broken>>,
}

#[derive(Clone, Copy)]
enum Broken {
    Fails,
    Panics,
}

struct Held {
    entered: mpsc::Receiver<()>,
    release: mpsc::Sender<()>,
}

impl Held {
    fn wait(&self) {
        self.entered
            .recv_timeout(REACHED)
            .expect("the Addon was never asked");
    }
}

impl Web {
    fn hold(&self) -> Held {
        let (entered, was_entered) = mpsc::channel();
        let (release, released) = mpsc::channel();
        *self.held.lock().unwrap() = Some((entered, released));
        Held {
            entered: was_entered,
            release,
        }
    }

    fn asks(&self) -> usize {
        *self.asks.lock().unwrap()
    }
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
                     "resources":["meta","stream"],"types":["series"],"catalogs":[]}}"#
            ));
        }
        if url.contains("/stream/") {
            return Ok(
                r#"{"streams":[{"name":"1080p","url":"https://stream.example.org/v/next.mkv"}]}"#
                    .to_owned(),
            );
        }
        assert!(url.contains("/meta/"), "{url}");
        *self.asks.lock().unwrap() += 1;
        let held = self.held.lock().unwrap().take();
        if let Some((entered, released)) = held {
            let _ = entered.send(());
            // A test that failed dropped its end: the call goes on.
            let _ = released.recv();
        }
        let broken = *self.broken.lock().unwrap();
        match broken {
            Some(Broken::Fails) => {
                return Err(FetchError::Unreachable {
                    detail: "away".to_owned(),
                })
            }
            Some(Broken::Panics) => panic!("a lookup that panics"),
            None => {}
        }
        let videos: Vec<String> = (1..=6)
            .map(|episode| {
                format!(
                    r#"{{"id":"{SERIES_ID}:1:{episode}","title":"E{episode}","season":1,
                         "episode":{episode},"released":"2020-01-01T00:00:00.000Z"}}"#
                )
            })
            .collect();
        Ok(format!(
            r#"{{"meta":{{"id":"{SERIES_ID}","type":"series","name":"A series",
                 "videos":[{}]}}}}"#,
            videos.join(",")
        ))
    }
}

struct Fixture {
    door: Arc<HostDoor>,
    web: Arc<Web>,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
}

fn action(body: serde_json::Value) -> Action {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    Action::parse(&envelope).unwrap_or_else(|error| panic!("{envelope} should parse: {error}"))
}

fn simple(kind: &str) -> Action {
    action(serde_json::json!({ "type": kind }))
}

fn set_autoplay(autoplay: bool) -> Action {
    action(serde_json::json!({ "type": "set_autoplay", "autoplay": autoplay }))
}

/// A change that says nothing about Autoplay or about what is open.
fn set_show_cast() -> Action {
    action(serde_json::json!({ "type": "set_show_cast", "show": false }))
}

fn play_first() -> Action {
    let video = format!("{SERIES_ID}:1:1");
    action(serde_json::json!({
        "type": "play_stream",
        "video": { "type": "series", "id": video },
        "addon": ADDON,
        "title": {
            "addon": ADDON, "id": video, "type": "series",
            "name": "A series", "poster": null,
        },
        "stream": {
            "name": "1080p",
            "playback": { "kind": "direct", "url": "https://stream.example.org/v/1.mkv" },
        },
    }))
}

fn fixture() -> Fixture {
    let web = Arc::new(Web::default());
    let player = Arc::new(FixturePlayer::new());
    let clock = Arc::new(FixtureClock::new().at(NOW));
    let host = Host::new(
        Arc::new(InMemoryStore::new()),
        web.clone(),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(AddonProvider::new(web.clone())),
        player.clone(),
        clock.clone(),
    )
    .expect("a Host over in-memory seams starts");
    let door = Arc::new(HostDoor::new(host));
    door.dispatch(action(serde_json::json!({
        "type": "add_addon", "url": MANIFEST_URL,
    })))
    .expect("the Addon is configured");
    Fixture {
        door,
        web,
        player,
        clock,
    }
}

/// Run a call on its own thread: a blocked one fails rather than hangs.
fn in_time<T: Send + 'static>(what: &str, call: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, finished) = mpsc::channel();
    thread::spawn(move || drop(done.send(call())));
    finished
        .recv_timeout(REACHED)
        .unwrap_or_else(|_| panic!("{what} waited for the Addon"))
}

impl Fixture {
    fn take(&self, action: Action) -> Response {
        let door = self.door.clone();
        in_time("the change", move || door.dispatch(action)).expect("the Action is taken")
    }

    fn snapshot(&self) -> Snapshot {
        let door = self.door.clone();
        in_time("the Snapshot", move || door.snapshot())
    }

    fn tick(&self) -> Option<Snapshot> {
        let door = self.door.clone();
        in_time("the tick", move || door.sample())
    }

    fn reports(&self, state: PlaybackState) {
        self.player.now_reporting(Observation {
            state,
            position: Some(600.0),
            duration: Some(600.0),
            ..Observation::idle()
        });
    }

    /// The first episode reaches its end and the tick notices.
    fn end(&self) -> Option<Snapshot> {
        self.take(play_first());
        self.reports(PlaybackState::Playing);
        self.tick();
        self.reports(PlaybackState::Ended);
        self.tick()
    }

    /// An ended episode whose list is being read.
    fn looking(&self) -> Held {
        let gate = self.web.hold();
        self.end();
        gate.wait();
        gate
    }

    fn answer(&self, gate: Held) {
        let _ = gate.release.send(());
        self.door.wait_for_background_plays();
    }
}

/// The episode counted down to, and the seconds left.
fn countdown(snapshot: &Snapshot) -> Option<(String, f64)> {
    let autoplay = snapshot.playback.autoplay.as_ref()?;
    let AutoplayPhase::Countdown { remaining, .. } = autoplay.phase else {
        return None;
    };
    Some((autoplay.next.video.id.clone(), remaining))
}

fn second() -> Option<(String, f64)> {
    Some((
        format!("{SERIES_ID}:1:2"),
        AUTOPLAY_COUNTDOWN_MS as f64 / 1000.0,
    ))
}

#[test]
fn the_host_answers_while_the_episode_list_is_read() {
    let fixture = fixture();
    let gate = fixture.web.hold();
    let published = fixture.end().expect("the last position is published");
    gate.wait();

    // The end is not told before what comes after it is known.
    assert_eq!(published.playback.state, PlaybackState::Playing);
    fixture.take(set_show_cast());
    let meanwhile = fixture.snapshot();
    assert_eq!(meanwhile.playback.state, PlaybackState::Playing);
    assert!(meanwhile.playback.autoplay.is_none());

    fixture.clock.tick(20_000);
    fixture.answer(gate);
    let published = fixture.tick().expect("the countdown is published");
    assert_eq!(published.playback.state, PlaybackState::Ended);
    assert_eq!(countdown(&published), second(), "counted from when shown");
    assert!(fixture.tick().is_none());
}

#[test]
fn a_late_answer_starts_nothing_once_the_owner_moved_on() {
    for leave in [
        simple("stop_playback"),
        play_first(),
        simple("next_episode"),
        simple("cancel_autoplay"),
        set_autoplay(false),
    ] {
        let fixture = fixture();
        let gate = fixture.looking();

        fixture.take(leave);
        fixture.answer(gate);

        // No tick: the Player still reports `Ended`, which would end a new
        // Stream and start a read of its own.
        assert!(fixture.snapshot().playback.autoplay.is_none());
    }
}

#[test]
fn cancelling_while_the_list_is_read_tells_the_end_at_once() {
    let fixture = fixture();
    let gate = fixture.looking();

    let response = fixture.take(simple("cancel_autoplay"));
    assert_eq!(response.snapshots[0].playback.state, PlaybackState::Ended,);
    fixture.answer(gate);
}

#[test]
fn a_read_dropped_before_it_started_is_never_made() {
    let fixture = fixture();
    fixture.take(set_autoplay(false));
    fixture.end();

    fixture.take(set_autoplay(true));
    fixture.take(simple("cancel_autoplay"));
    fixture.tick();
    fixture.door.wait_for_background_plays();

    assert_eq!(fixture.web.asks(), 0);
}

#[test]
fn an_episode_that_came_back_is_not_counted_down_from() {
    let fixture = fixture();
    let gate = fixture.looking();

    fixture.reports(PlaybackState::Playing);
    fixture.tick();
    fixture.answer(gate);

    fixture.tick();
    assert!(fixture.snapshot().playback.autoplay.is_none());
}

#[test]
fn autoplay_turned_off_and_on_counts_down_once_from_the_newer_read() {
    let fixture = fixture();
    let gate = fixture.looking();

    fixture.take(set_autoplay(false));
    let response = fixture.take(set_autoplay(true));
    assert!(response.snapshots[0].playback.autoplay.is_none());
    fixture.tick();
    fixture.answer(gate);

    assert_eq!(countdown(&fixture.snapshot()), second());
    assert_eq!(fixture.web.asks(), 2);
}

#[test]
fn autoplay_turned_on_after_the_end_finds_the_next_episode_once() {
    let fixture = fixture();
    fixture.take(set_autoplay(false));
    fixture.end();
    assert_eq!(fixture.web.asks(), 0);

    let gate = fixture.web.hold();
    let response = fixture.take(set_autoplay(true));
    assert_eq!(response.snapshots[0].playback.state, PlaybackState::Ended);
    fixture.tick();
    gate.wait();
    fixture.take(set_autoplay(true));
    fixture.tick();
    fixture.answer(gate);

    let published = fixture.tick().expect("the countdown is published");
    assert_eq!(countdown(&published), second());
    assert_eq!(fixture.web.asks(), 1);
}

#[test]
fn a_read_that_fails_or_panics_tells_the_end_and_is_not_repeated() {
    for broken in [Broken::Fails, Broken::Panics] {
        let fixture = fixture();
        *fixture.web.broken.lock().unwrap() = Some(broken);
        fixture.end();
        fixture.door.wait_for_background_plays();

        let published = fixture.tick().expect("the end is told");
        assert_eq!(published.playback.state, PlaybackState::Ended);
        assert!(published.playback.autoplay.is_none());
        assert!(fixture.tick().is_none());
        fixture.door.wait_for_background_plays();
        assert_eq!(fixture.web.asks(), 1);
    }
}

#[test]
fn the_unattended_limit_is_the_count_as_the_episode_ended() {
    let fixture = fixture();
    // One episode a person started, then three that play on their own.
    fixture.end();
    let mut gate = None;
    for round in 0..3 {
        fixture.door.wait_for_background_plays();
        fixture.tick();
        fixture.clock.tick(AUTOPLAY_COUNTDOWN_MS);
        fixture.tick();
        fixture.door.wait_for_background_plays();
        // Before the tick, so the new Stream is not seen as ended too.
        fixture.reports(PlaybackState::Playing);
        fixture.tick();
        fixture.reports(PlaybackState::Ended);
        if round == 2 {
            gate = Some(fixture.web.hold());
        }
        fixture.tick();
    }
    let gate = gate.expect("the last read is held");
    gate.wait();
    // Somebody touching the Host now is too late for this episode, as before.
    fixture.take(set_show_cast());
    fixture.answer(gate);

    let held = fixture.snapshot();
    assert_eq!(
        held.playback.autoplay.map(|autoplay| autoplay.phase),
        Some(AutoplayPhase::UnattendedLimit {})
    );
}
