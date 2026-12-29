//! The two Changes a Continue watching card's menu takes (#457): removing a
//! Title from the row and marking its card's Video watched, both owed to the
//! account. The account is `FixtureStremio`; nothing here reaches a network.

use std::sync::Arc;

use host_core::{
    Action, ActionError, ContinueEntry, FixtureClock, FixtureFetcher, FixturePlayer,
    FixtureProvider, FixtureStremio, Host, InMemorySecretStore, InMemoryStore, Observation,
    Playback, SecretBackend, Store, Stream, WatchedField, ACTION_VERSION,
};
use serde_json::{json, Value};

const SERIES: &str = "https://series.example.org/manifest.json";
const SERIES_ID: &str = "org.example.series";
const META_URL: &str = "https://series.example.org/meta/series/tt0903747.json";
const SERIES_META: &str = include_str!("fixtures/cinemeta-meta-series.json");
const EPISODE: &str = "https://stream.example.org/v/tt0903747.mkv";
const SHOW: &str = "tt0903747";
const FILM: &str = "tt0111161";

/// 2020-01-01T00:00:00.000Z.
const START: i64 = 1_577_836_800_000;

fn order() -> Vec<String> {
    ["0:1", "1:1", "1:2", "1:3", "2:1"]
        .iter()
        .map(|n| format!("{SHOW}:{n}"))
        .collect()
}

fn action(body: &Value) -> Action {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    Action::parse(&envelope).unwrap_or_else(|error| panic!("{envelope}: {error}"))
}

struct Fixture {
    host: Host,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
    stremio: Arc<FixtureStremio>,
    store: Arc<InMemoryStore>,
}

fn fixture() -> Fixture {
    let player = Arc::new(FixturePlayer::new());
    let clock = Arc::new(FixtureClock::new().at(START));
    let store = Arc::new(InMemoryStore::new());
    let stremio =
        Arc::new(FixtureStremio::new().with_account("me@example.org", "hunter2", "AUTHKEY"));
    let manifest = format!(
        r#"{{"id":"{SERIES_ID}","name":"Series","version":"1.0.0",
             "resources":["meta","stream"],"types":["movie","series"],"catalogs":[]}}"#
    );
    let mut host = Host::new(
        store.clone() as Arc<dyn Store>,
        Arc::new(
            FixtureFetcher::new()
                .serving(SERIES, manifest)
                .serving(META_URL, SERIES_META),
        ),
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
        Arc::new(FixtureProvider::new().offering(
            SERIES_ID,
            vec![Stream {
                name: None,
                description: None,
                playback: Playback::Direct {
                    url: EPISODE.to_owned(),
                },
                filename: None,
                binge_group: None,
                video_size: None,
            }],
        )),
        player.clone(),
        clock.clone(),
    )
    .expect("a Host starts")
    .with_stremio(stremio.clone());
    for body in [
        json!({ "type": "add_addon", "url": SERIES }),
        json!({ "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2" }),
        json!({ "type": "open_title", "addon": SERIES_ID,
                "title": { "type": "series", "id": SHOW } }),
    ] {
        host.dispatch(action(&body)).expect("setting up");
    }
    host.sync();

    Fixture {
        host,
        player,
        clock,
        stremio,
        store,
    }
}

impl Fixture {
    fn take(&mut self, body: Value) -> Result<(), ActionError> {
        self.clock.set(self.clock_now() + 1_000);
        self.host.dispatch(action(&body))?;
        self.host.sync();
        Ok(())
    }

    fn clock_now(&self) -> i64 {
        host_core::Clock::now_millis(self.clock.as_ref())
    }

    fn play(&mut self, kind: &str, title: &str, video: &str) {
        self.take(json!({
            "type": "play_stream",
            "video": { "type": kind, "id": video },
            "addon": SERIES_ID,
            "title": { "addon": SERIES_ID, "id": title, "type": kind,
                       "name": "A Title", "poster": null },
            "stream": { "name": "1080p",
                        "playback": { "kind": "direct", "url": EPISODE } },
        }))
        .expect("playing");
    }

    /// Play `video` to `position` and stop.
    fn watch(&mut self, kind: &str, title: &str, video: &str, position: f64) {
        self.play(kind, title, video);
        self.player
            .now_reporting(Observation::playing(position, 2820.0));
        self.clock.set(self.clock_now() + 1_000);
        self.host.sample().expect("a new report");
        self.take(json!({ "type": "stop_playback" }))
            .expect("stopping");
    }

    fn remove(&mut self, kind: &str, id: &str) -> Result<(), ActionError> {
        self.take(json!({ "type": "remove_from_continue_watching",
                          "title": { "type": kind, "id": id } }))
    }

    fn mark(&mut self, kind: &str, id: &str) -> Result<(), ActionError> {
        self.take(json!({ "type": "mark_watched", "title": { "type": kind, "id": id } }))
    }

    fn row(&self) -> Vec<ContinueEntry> {
        self.host.snapshot().continue_watching
    }

    fn document(&self, id: &str) -> Option<Value> {
        self.stremio
            .stored()
            .into_iter()
            .find(|item| item["_id"] == id)
    }

    /// A read of the account some time after what was last written.
    fn pull(&mut self) {
        self.clock.set(self.clock_now() + 60_000);
        self.host.pull_remote();
    }
}

#[test]
fn removing_a_series_takes_the_title_off_the_row_and_keeps_its_watch_progress() {
    let mut f = fixture();
    f.watch("series", SHOW, &format!("{SHOW}:1:1"), 2800.0);
    f.watch("series", SHOW, &format!("{SHOW}:1:2"), 400.0);

    f.remove("series", SHOW).expect("removing");

    assert_eq!(f.row(), vec![]);
    let progress = f.host.snapshot().watch_progress;
    assert!(progress
        .iter()
        .any(|entry| entry.video.id == format!("{SHOW}:1:1") && entry.watched));
    let open = f.store.read_profiles().unwrap().open.expect("one in use");
    assert!(f
        .store
        .for_profile(&open)
        .read_watch_progress()
        .unwrap()
        .iter()
        .any(|entry| entry.dismissed));
}

#[test]
fn removing_writes_the_accounts_position_as_zero_and_deletes_nothing() {
    let mut f = fixture();
    f.watch("series", SHOW, &format!("{SHOW}:1:2"), 400.0);
    let mut before = f.document(SHOW).expect("the account holds it");
    before["behaviorHints"] = json!({ "defaultVideoId": "x" });
    f.stremio.replace_library(vec![before.clone()]);

    f.remove("series", SHOW).expect("removing");

    let after = f.document(SHOW).expect("the document stays");
    assert_eq!(after["state"]["timeOffset"], 0);
    let mut expected = before;
    expected["state"]["timeOffset"] = json!(0);
    expected["_mtime"] = after["_mtime"].clone();
    assert_eq!(after, expected, "only the position and the mtime move");
}

#[test]
fn removing_makes_no_document_the_account_never_held() {
    let mut f = fixture();
    f.play("series", SHOW, &format!("{SHOW}:1:2"));
    f.stremio.replace_library(vec![]);

    f.remove("series", SHOW).expect("removing");

    assert_eq!(f.document(SHOW), None);
}

#[test]
fn a_later_pull_does_not_restore_a_removed_title() {
    let mut f = fixture();
    f.watch("series", SHOW, &format!("{SHOW}:1:2"), 400.0);
    let stale = f.document(SHOW).expect("the account holds it");
    f.remove("series", SHOW).expect("removing");

    f.pull();
    assert_eq!(f.row(), vec![], "the account that took the write");

    // The write never arrived: the account still holds the old position.
    f.stremio.replace_library(vec![stale]);
    f.pull();
    assert_eq!(f.row(), vec![], "the account that did not");
}

#[test]
fn an_account_that_touched_the_item_without_a_position_restores_nothing() {
    let mut f = fixture();
    f.watch("series", SHOW, &format!("{SHOW}:1:2"), 400.0);
    f.remove("series", SHOW).expect("removing");

    let mut item = f.document(SHOW).expect("the document");
    item["state"]["video_id"] = json!(format!("{SHOW}:1:3"));
    item["_mtime"] = json!("2030-01-01T00:00:00.000Z");
    f.stremio.replace_library(vec![item]);
    f.pull();

    assert_eq!(f.row(), vec![]);
}

#[test]
fn progress_the_account_gained_elsewhere_brings_a_removed_title_back() {
    let mut f = fixture();
    f.watch("series", SHOW, &format!("{SHOW}:1:2"), 400.0);
    f.remove("series", SHOW).expect("removing");

    let mut item = f.document(SHOW).expect("the document");
    item["state"]["timeOffset"] = json!(600_000);
    item["_mtime"] = json!("2030-01-01T00:00:00.000Z");
    f.stremio.replace_library(vec![item]);
    f.pull();

    assert_eq!(f.row().len(), 1);
    assert_eq!(f.row()[0].position, Some(600.0));
}

#[test]
fn playing_a_removed_title_again_brings_it_back() {
    let mut f = fixture();
    f.watch("series", SHOW, &format!("{SHOW}:1:2"), 400.0);
    f.remove("series", SHOW).expect("removing");

    f.play("series", SHOW, &format!("{SHOW}:1:2"));

    assert_eq!(f.row().len(), 1);
    assert_eq!(f.row()[0].video.id, format!("{SHOW}:1:2"));
}

#[test]
fn progress_of_a_stream_still_loaded_does_not_bring_a_removed_title_back() {
    let mut f = fixture();
    f.watch("series", SHOW, &format!("{SHOW}:1:2"), 40.0);
    f.play("series", SHOW, &format!("{SHOW}:1:2"));
    f.remove("series", SHOW).expect("removing");

    f.player.now_reporting(Observation::playing(100.0, 2820.0));
    f.clock.set(f.clock_now() + 1_000);
    f.host.sample();
    f.take(json!({ "type": "stop_playback" }))
        .expect("stopping");

    assert_eq!(f.host.snapshot().watch_progress[0].position, Some(100.0));
    assert_eq!(f.row(), vec![]);
    assert_eq!(f.document(SHOW).expect("held")["state"]["timeOffset"], 0);
}

#[test]
fn marking_a_film_watched_takes_it_off_the_row_and_tells_the_account() {
    let mut f = fixture();
    f.watch("movie", FILM, FILM, 400.0);
    let stale = f.document(FILM).expect("the account holds it");

    f.mark("movie", FILM).expect("marking");

    assert_eq!(f.row(), vec![]);
    assert!(f.host.snapshot().watch_progress[0].watched);
    let item = f.document(FILM).expect("the document");
    assert_eq!(item["state"]["timesWatched"], 1);
    assert_eq!(item["state"]["timeOffset"], 0);

    f.stremio.replace_library(vec![stale]);
    f.pull();
    assert_eq!(f.row(), vec![]);
}

#[test]
fn marking_a_series_moves_the_card_on_to_the_up_next() {
    let mut f = fixture();
    f.watch("series", SHOW, &format!("{SHOW}:1:1"), 400.0);

    f.mark("series", SHOW).expect("marking");

    let row = f.row();
    assert_eq!(row.len(), 1);
    assert_eq!(row[0].video.id, format!("{SHOW}:1:2"));
    assert!(row[0].up_next);
    let watched = f.document(SHOW).expect("held")["state"]["watched"]
        .as_str()
        .map(WatchedField::parse)
        .expect("a bitfield")
        .expect("that parses");
    assert_eq!(
        watched.resolve(&order()),
        vec![false, true, false, false, false]
    );

    f.pull();
    assert_eq!(f.row()[0].video.id, format!("{SHOW}:1:2"));
    // The Up next is still the same release: continuity has its Addon.
    f.take(json!({ "type": "play_up_next", "title": { "type": "series", "id": SHOW } }))
        .expect("playing the Up next");
}

#[test]
fn marking_an_up_next_card_marks_that_episode() {
    let mut f = fixture();
    f.watch("series", SHOW, &format!("{SHOW}:1:1"), 2800.0);
    assert_eq!(f.row()[0].video.id, format!("{SHOW}:1:2"));

    f.mark("series", SHOW).expect("marking");

    assert_eq!(f.row()[0].video.id, format!("{SHOW}:1:3"));
}

#[test]
fn a_title_that_is_not_on_the_row_is_refused() {
    let mut f = fixture();

    for error in [f.remove("series", SHOW), f.mark("series", SHOW)] {
        let error = error.expect_err("nothing to act on");
        assert_eq!(
            serde_json::to_value(&error).expect("serializes")["kind"],
            "not_on_continue_watching"
        );
    }
}
