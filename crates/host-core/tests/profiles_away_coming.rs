//! A TV left does not close its profile under a Stream on its way (#601).
//! Every wait is a gate the test opens, never a sleep.

use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use host_core::{
    AccountProfile, Action, Addon, AddonProvider, FetchError, Fetcher, FixtureClock, FixturePlayer,
    FixtureTorrentEngine, Host, HostDoor, InMemorySecretStore, InMemoryStore, InfoHash, Manifest,
    ManifestUrl, Moment, Observation, PlaybackState, ProfileId, ProfileRecord, ServeRequest, Store,
    StreamUrl, TorrentEngine, TorrentError, TorrentLimits, TorrentReport, ACTION_VERSION,
    AUTOPLAY_COUNTDOWN_MS,
};
use serde_json::{json, Value};

const REACHED: Duration = Duration::from_secs(5);
const HALF_HOUR: i64 = 30 * 60_000;
const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const ADDON: &str = "org.example.series";
const MANIFEST_URL: &str = "https://series.example.org/manifest.json";
const SERIES_ID: &str = "tt0903747";
const HASH: &str = "61065ea115b7cc3e8db9fb5ab1f6f327f08bd1c9";

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

/// The needle held for, and the two ends a parked call reports and waits on.
type Parked = (String, mpsc::Sender<()>, mpsc::Receiver<()>);

/// The next call whose key holds the needle parks until released.
#[derive(Default)]
struct Gate(Mutex<Option<Parked>>);

struct Held {
    entered: mpsc::Receiver<()>,
    release: mpsc::Sender<()>,
}

impl Gate {
    fn hold(&self, needle: &str) -> Held {
        let (entered, was_entered) = mpsc::channel();
        let (release, released) = mpsc::channel();
        *self.0.lock().unwrap() = Some((needle.to_owned(), entered, released));
        Held {
            entered: was_entered,
            release,
        }
    }

    fn pass(&self, key: &str) {
        let held = self
            .0
            .lock()
            .unwrap()
            .take_if(|(needle, ..)| key.contains(needle.as_str()));
        if let Some((_, entered, released)) = held {
            let _ = entered.send(());
            let _ = released.recv();
        }
    }
}

impl Held {
    fn wait(&self) {
        self.entered
            .recv_timeout(REACHED)
            .expect("the call was never made");
    }
}

/// A series of six episodes with one direct Stream each.
#[derive(Default)]
struct Web(Gate);

impl Fetcher for Web {
    fn fetch_with_headers(&self, url: &str, _: &[(&str, &str)]) -> Result<String, FetchError> {
        self.0.pass(&url.replace("%3A", ":"));
        if url.contains("/stream/") {
            return Ok(
                r#"{"streams":[{"name":"d","url":"https://stream.example.org/v/next.mkv"}]}"#
                    .to_owned(),
            );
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

#[derive(Default)]
struct Engine {
    gate: Gate,
    fixture: FixtureTorrentEngine,
}

impl TorrentEngine for Engine {
    fn serve(&self, request: &ServeRequest) -> Result<StreamUrl, TorrentError> {
        self.gate.pass(request.info_hash.as_str());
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

struct Tv {
    door: Arc<HostDoor>,
    web: Arc<Web>,
    engine: Arc<Engine>,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
    store: Arc<InMemoryStore>,
}

fn action(body: Value) -> Action {
    Action::parse(&json!({ "version": ACTION_VERSION, "action": body }).to_string())
        .expect("an Action")
}

fn play(playback: Value) -> Action {
    let video = format!("{SERIES_ID}:1:1");
    action(json!({
        "type": "play_stream",
        "video": { "type": "series", "id": video },
        "addon": ADDON,
        "title": { "addon": ADDON, "id": SERIES_ID, "type": "series",
                   "name": "A series", "poster": null },
        "stream": { "name": "1080p", "playback": playback },
    }))
}

fn direct() -> Action {
    play(json!({ "kind": "direct", "url": "https://stream.example.org/v/1.mkv" }))
}

fn torrent() -> Action {
    play(json!({ "kind": "torrent", "infoHash": HASH, "sources": [] }))
}

impl Tv {
    /// On screen, the main profile of two open.
    fn new() -> Self {
        let profile = |raw: &str| AccountProfile {
            id: id(raw),
            name: String::new(),
            has_pin: false,
            can_manage_addons: true,
            main: raw == MAIN,
            picture: None,
        };
        let store = Arc::new(InMemoryStore::new());
        let addon = Addon::new(
            ManifestUrl::parse(MANIFEST_URL).unwrap(),
            Manifest::parse(&format!(
                r#"{{"id":"{ADDON}","name":"{ADDON}","version":"1.0.0",
                     "resources":["meta","stream"],"types":["series"],"catalogs":[]}}"#
            ))
            .unwrap(),
        );
        store.for_profile(&id(MAIN)).write_addons(&[addon]).unwrap();
        store
            .write_profiles(&ProfileRecord {
                account: Some(MAIN.to_owned()),
                owner_known: true,
                local_adopted: true,
                list: vec![profile(MAIN), profile(OTHER)],
                open: Some(id(MAIN)),
                left_at: Some(Moment {
                    boot: 1,
                    millis: 100_000,
                }),
                ..ProfileRecord::default()
            })
            .unwrap();
        let web = Arc::new(Web::default());
        let engine = Arc::new(Engine::default());
        let player = Arc::new(FixturePlayer::new());
        let clock = Arc::new(FixtureClock::new().on_tv());
        let host = Host::new(
            store.clone(),
            web.clone(),
            Arc::new(InMemorySecretStore::new()),
            Arc::new(AddonProvider::new(web.clone())),
            player.clone(),
            clock.clone(),
        )
        .expect("a Host starts")
        .with_torrent_engine(engine.clone());
        let door = Arc::new(HostDoor::new(host));
        door.return_to_screen();
        Self {
            door,
            web,
            engine,
            player,
            clock,
            store,
        }
    }

    fn report(&self, state: PlaybackState) {
        self.player.now_reporting(Observation {
            state,
            position: Some(600.0),
            duration: Some(600.0),
            ..Observation::idle()
        });
        self.door.sample();
    }

    /// A client's Action on its connection's own thread.
    fn ask(&self, action: Action) -> JoinHandle<()> {
        let door = self.door.clone();
        thread::spawn(move || {
            door.dispatch(action).expect("taken");
        })
    }

    /// An hour of ticks, and the profile is still open.
    fn stays_open(&self) {
        for _ in 0..4 {
            self.clock.tick(HALF_HOUR / 2);
            self.door.sample();
        }
        assert_eq!(self.store.read_profiles().unwrap().open, Some(id(MAIN)));
    }
}

#[test]
fn a_play_still_being_served_holds_the_profile() {
    let tv = Tv::new();
    tv.door.left_screen();
    let gate = tv.engine.gate.hold(HASH);
    let played = tv.ask(torrent());
    gate.wait();

    tv.stays_open();

    drop(gate.release);
    played.join().unwrap();
}

#[test]
fn an_episode_list_being_read_holds_the_profile() {
    let tv = Tv::new();
    tv.door.dispatch(direct()).expect("plays");
    tv.report(PlaybackState::Playing);
    tv.door.left_screen();
    let gate = tv.web.0.hold("/meta/");
    tv.report(PlaybackState::Ended);
    gate.wait();

    tv.stays_open();

    drop(gate.release);
    tv.door.wait_for_background_plays();
}

#[test]
fn the_next_episode_being_found_holds_the_profile() {
    let tv = Tv::new();
    tv.door.dispatch(direct()).expect("plays");
    tv.report(PlaybackState::Playing);
    tv.report(PlaybackState::Ended);
    tv.door.wait_for_background_plays();
    tv.door.left_screen();
    let gate = tv.web.0.hold("/stream/");
    tv.clock.tick(AUTOPLAY_COUNTDOWN_MS);
    tv.door.sample();
    gate.wait();

    tv.stays_open();

    drop(gate.release);
    tv.door.wait_for_background_plays();
}

#[test]
fn a_paused_torrent_being_served_again_holds_the_profile() {
    let tv = Tv::new();
    tv.door.dispatch(torrent()).expect("plays");
    tv.report(PlaybackState::Playing);
    tv.door
        .dispatch(action(json!({ "type": "set_paused", "paused": true })))
        .expect("pauses");
    tv.report(PlaybackState::Paused);
    tv.door.left_screen();
    let gate = tv.engine.gate.hold(HASH);
    tv.engine.fixture.report(TorrentReport::Exited);
    tv.door.sample();
    gate.wait();

    tv.stays_open();

    drop(gate.release);
    tv.door.wait_for_background_plays();
}
