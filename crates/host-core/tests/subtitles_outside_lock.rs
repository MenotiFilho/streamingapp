//! The subtitles the clock asks Addons for are asked outside the change lock:
//! everybody else is answered meanwhile, and what comes back is added only to
//! the Stream that asked (ADR-0014). Every wait is a gate the test opens.

use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use host_core::{
    Action, AddonProvider, FetchError, Fetcher, FixtureClock, FixturePlayer, FixtureTorrentEngine,
    Host, HostDoor, InMemorySecretStore, InMemoryStore, Observation, PlaybackState, Telling, Track,
    TrackId, TrackKind, ACTION_VERSION,
};

/// A failure guard, not an assertion about speed.
const REACHED: Duration = Duration::from_secs(5);

const ADDON: &str = "org.example.subs";
const MANIFEST_URL: &str = "https://subs.example.org/manifest.json";
const HASH: &str = "61065ea115b7cc3e8db9fb5ab1f6f327f08bd1c9";

type Gate = (mpsc::Sender<()>, mpsc::Receiver<()>);

/// An Addon whose next `subtitles` answer can be held.
#[derive(Default)]
struct Web {
    held: Mutex<Option<Gate>>,
    asks: Mutex<usize>,
    /// How many subtitles the Addon offers, where not one.
    offered: Mutex<usize>,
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

    fn release(&self) {
        let _ = self.release.send(());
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
                     "resources":["subtitles"],"types":["movie"],"catalogs":[]}}"#
            ));
        }
        assert!(url.contains("/subtitles/"), "{url}");
        *self.asks.lock().unwrap() += 1;
        let held = self.held.lock().unwrap().take();
        if let Some((entered, released)) = held {
            let _ = entered.send(());
            // A test that failed dropped its end: the call goes on.
            let _ = released.recv();
        }
        let offered: Vec<String> = ["a", "b"]
            .iter()
            .take((*self.offered.lock().unwrap()).max(1))
            .map(|id| {
                format!(r#"{{"id":"{id}","url":"https://subs.example.org/{id}.srt","lang":"por"}}"#)
            })
            .collect();
        Ok(format!(r#"{{"subtitles":[{}]}}"#, offered.join(",")))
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

fn set_paused(paused: bool) -> Action {
    action(serde_json::json!({ "type": "set_paused", "paused": paused }))
}

fn play(playback: serde_json::Value) -> Action {
    action(serde_json::json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": "tt0133093" },
        "addon": ADDON,
        "title": {
            "addon": ADDON, "id": "tt0133093", "type": "movie",
            "name": "The Matrix", "poster": null,
        },
        "stream": { "name": "1080p", "playback": playback },
    }))
}

fn direct() -> serde_json::Value {
    serde_json::json!({ "kind": "direct", "url": "https://stream.example.org/v/x.mkv" })
}

fn fixture() -> Fixture {
    let web = Arc::new(Web::default());
    let player = Arc::new(FixturePlayer::new());
    let clock = Arc::new(FixtureClock::new());
    let host = Host::new(
        Arc::new(InMemoryStore::new()),
        web.clone(),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(AddonProvider::new(web.clone())),
        player.clone(),
        clock.clone(),
    )
    .expect("a Host over in-memory seams starts")
    .with_torrent_engine(Arc::new(FixtureTorrentEngine::default()));
    let door = Arc::new(HostDoor::new(host));
    door.dispatch(action(serde_json::json!({
        "type": "add_addon", "url": MANIFEST_URL,
    })))
    .expect("the Addon is configured");
    door.dispatch(action(serde_json::json!({
        "type": "set_subtitle_languages", "languages": ["pt-BR"],
    })))
    .expect("Subtitle languages are set");
    Fixture {
        door,
        web,
        player,
        clock,
    }
}

fn track(id: i64, kind: TrackKind, language: &str, embedded: bool) -> Track {
    Track {
        id: TrackId::new(id).unwrap(),
        kind,
        language: Some(language.to_owned()),
        title: None,
        codec: Some("x".to_owned()),
        embedded,
        selected: kind == TrackKind::Audio,
        default: false,
        forced: false,
        hearing_impaired: false,
    }
}

fn audio_only() -> Vec<Track> {
    vec![track(1, TrackKind::Audio, "eng", true)]
}

fn with_added() -> Vec<Track> {
    vec![
        track(1, TrackKind::Audio, "eng", true),
        track(2, TrackKind::Subtitle, "por", false),
    ]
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
    fn take(&self, action: Action) {
        let door = self.door.clone();
        in_time("the change", move || door.dispatch(action)).expect("the Action is taken");
    }

    fn snapshot(&self) {
        let door = self.door.clone();
        in_time("the Snapshot", move || drop(door.snapshot()));
    }

    fn report(&self, state: PlaybackState, tracks: Vec<Track>) {
        self.player.now_reporting(Observation {
            state,
            position: Some(12.5),
            duration: Some(600.0),
            tracks: Some(tracks),
            ..Observation::idle()
        });
        let door = self.door.clone();
        in_time("the tick", move || drop(door.sample()));
    }

    /// A Stream playing, its subtitles asked for and not yet answered.
    fn asking(&self, playback: serde_json::Value) -> Held {
        let gate = self.web.hold();
        self.take(play(playback));
        self.report(PlaybackState::Playing, audio_only());
        gate.wait();
        gate
    }

    fn answer(&self, gate: Held) {
        gate.release();
        self.door.wait_for_background_plays();
    }

    /// What the Host told the Player about subtitles, in order.
    fn told(&self) -> Vec<String> {
        self.player
            .tellings()
            .into_iter()
            .filter_map(|telling| match telling {
                Telling::AddSubtitle { title, .. } => {
                    Some(format!("+{}", title.unwrap_or_default()))
                }
                Telling::SubtitleTrack(Some(id)) => Some(format!("s{}", id.get())),
                Telling::SubtitleTrack(None) => Some("s-".to_owned()),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn the_host_answers_while_an_addon_is_asked_for_subtitles() {
    let fixture = fixture();
    let gate = fixture.asking(direct());

    fixture.take(set_paused(true));
    fixture.snapshot();
    fixture.report(PlaybackState::Paused, audio_only());

    fixture.answer(gate);
    assert_eq!(fixture.told(), ["+a"]);
    assert_eq!(fixture.web.asks(), 1, "later ticks do not ask again");

    fixture.report(PlaybackState::Paused, with_added());
    assert_eq!(fixture.told(), ["+a", "s2"]);
}

#[test]
fn a_file_the_player_gave_up_on_is_not_waited_for() {
    let fixture = fixture();
    *fixture.web.offered.lock().unwrap() = 2;
    let gate = fixture.asking(direct());
    fixture.answer(gate);

    fixture.report(PlaybackState::Playing, with_added());
    assert_eq!(fixture.told(), ["+a", "+b"], "one add is still out");

    fixture.player.now_reporting(Observation {
        tracks: Some(with_added()),
        failed_subtitles: 1,
        ..Observation::playing(14.0, 600.0)
    });
    let door = fixture.door.clone();
    in_time("the tick", move || drop(door.sample()));
    assert_eq!(fixture.told(), ["+a", "+b", "s2"]);
}

#[test]
fn a_subtitle_picked_by_hand_while_the_addon_is_asked_stays() {
    for pick in [None, Some(2)] {
        let fixture = fixture();
        let gate = fixture.web.hold();
        fixture.take(play(direct()));
        let mut tracks = audio_only();
        tracks.push(track(2, TrackKind::Subtitle, "eng", true));
        fixture.report(PlaybackState::Playing, tracks.clone());
        gate.wait();

        fixture.take(action(serde_json::json!({
            "type": "set_subtitle_track", "track": pick,
        })));
        fixture.answer(gate);
        let before = fixture.told();
        tracks.push(track(3, TrackKind::Subtitle, "por", false));
        fixture.report(PlaybackState::Playing, tracks);

        assert_eq!(fixture.told(), before, "{pick:?}");
        assert!(before.contains(&"+a".to_owned()));
    }
}

#[test]
fn subtitles_for_a_stream_no_longer_open_are_not_added() {
    for leave in [simple("stop_playback"), play(direct())] {
        let fixture = fixture();
        let gate = fixture.asking(direct());

        fixture.take(leave);
        fixture.answer(gate);

        assert!(fixture.told().is_empty(), "{:?}", fixture.told());
    }
}

#[test]
fn a_reopened_stream_drops_the_old_answer_and_asks_for_itself() {
    let fixture = fixture();
    let gate = fixture.asking(serde_json::json!({
        "kind": "torrent", "infoHash": HASH, "sources": [],
    }));
    fixture.take(set_paused(true));
    fixture.report(PlaybackState::Paused, audio_only());
    fixture.clock.tick(31 * 60 * 1000);
    let door = fixture.door.clone();
    in_time("the tick", move || drop(door.sample()));
    fixture.take(set_paused(false));

    fixture.answer(gate);
    assert!(fixture.told().is_empty(), "{:?}", fixture.told());

    fixture.report(PlaybackState::Playing, audio_only());
    fixture.door.wait_for_background_plays();
    assert_eq!(fixture.told(), ["+a"]);
    assert_eq!(fixture.web.asks(), 2);
}
