//! Optional Stremio account sync (#30), driven the way a client drives it. The
//! account is `FixtureStremio`; nothing here reaches a network.

use std::sync::Arc;

use host_core::{
    Action, ActionError, Buffered, CachedTitle, CredentialKind, FixtureClock, FixtureFetcher,
    FixturePlayer, FixtureProvider, FixtureStremio, Host, InMemorySecretStore, InMemoryStore,
    Observation, Playback, PlaybackState, RemoteItem, SecretBackend, Store, Stream, Title,
    TitleKey, TitleLink, TitleSource, Video, WatchedField, ACTION_VERSION,
};
use serde_json::{json, Value};

const SERIES: &str = "https://series.example.org/manifest.json";
const SERIES_ID: &str = "org.example.series";
const META_URL: &str = "https://series.example.org/meta/series/tt0903747.json";
const SERIES_META: &str = include_str!("fixtures/cinemeta-meta-series.json");
const EPISODE: &str = "https://stream.example.org/v/tt0903747.mkv";

/// 2020-01-01T00:00:00.000Z — the account's write time in these tests.
const REMOTE_AT: i64 = 1_577_836_800_000;
const REMOTE_ISO: &str = "2020-01-01T00:00:00.000Z";
const OLDER: i64 = REMOTE_AT - 1_000_000;
const NEWER: i64 = REMOTE_AT + 1_000_000;

fn order() -> Vec<String> {
    ["0:1", "1:1", "1:2", "1:3", "2:1"]
        .iter()
        .map(|n| format!("tt0903747:{n}"))
        .collect()
}

fn action(body: &Value) -> Action {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    Action::parse(&envelope).unwrap_or_else(|error| panic!("{envelope}: {error}"))
}

/// The `kind` a refusal travels as — what the window's `HOST_ERROR_KINDS` lists
/// and its `explain` reads, so a rename here that no one mirrors there is a
/// refusal a person reads as the wrong sentence.
fn wire_kind(error: ActionError) -> Value {
    serde_json::to_value(&error).expect("an ActionError serializes")["kind"].clone()
}

struct Fixture {
    host: Host,
    player: Arc<FixturePlayer>,
    clock: Arc<FixtureClock>,
    secrets: Arc<InMemorySecretStore>,
    stremio: Arc<FixtureStremio>,
}

fn fixture(stremio: FixtureStremio, at: i64) -> Fixture {
    let player = Arc::new(FixturePlayer::new());
    let clock = Arc::new(FixtureClock::new().at(at));
    let secrets = Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring));
    let stremio = Arc::new(stremio);
    let manifest = format!(
        r#"{{"id":"{SERIES_ID}","name":"Series","version":"1.0.0",
             "resources":["meta","stream"],"types":["movie","series"],"catalogs":[]}}"#
    );
    let mut host = Host::new(
        Arc::new(InMemoryStore::new()) as Arc<dyn Store>,
        Arc::new(
            FixtureFetcher::new()
                .serving(SERIES, manifest)
                .serving(META_URL, SERIES_META),
        ),
        secrets.clone(),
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
    host.dispatch(action(&json!({ "type": "add_addon", "url": SERIES })))
        .expect("configuring the Addon");

    Fixture {
        host,
        player,
        clock,
        secrets,
        stremio,
    }
}

fn sign_in(fixture: &mut Fixture) -> Result<(), ActionError> {
    fixture.host.dispatch(action(&json!({
        "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2"
    })))?;
    fixture.host.sync();
    Ok(())
}

fn account() -> FixtureStremio {
    FixtureStremio::new().with_account("me@example.org", "hunter2", "AUTHKEY")
}

fn play(fixture: &mut Fixture, video: &str) {
    fixture
        .host
        .dispatch(action(&json!({
            "type": "play_stream",
            "video": { "type": "series", "id": video },
            "addon": SERIES_ID,
            "title": { "addon": SERIES_ID, "id": "tt0903747", "type": "series",
                       "name": "Breaking Bad", "poster": null },
            "stream": { "name": "1080p",
                        "playback": { "kind": "direct", "url": EPISODE } },
        })))
        .expect("playing");
    fixture.host.sync();
}

fn watching(fixture: &mut Fixture, position: f64, at: i64) {
    fixture
        .player
        .now_reporting(Observation::playing(position, 2820.0));
    fixture.clock.set(at);
    fixture.host.sample().expect("a new report");
    fixture.host.sync();
}

fn remote(video: &str, offset_ms: i64, watched: &[usize]) -> Value {
    let flags: Vec<bool> = (0..5).map(|i| watched.contains(&i)).collect();
    json!({
        "_id": "tt0903747", "name": "Breaking Bad", "type": "series",
        "removed": false, "temp": false, "_mtime": REMOTE_ISO,
        "state": { "video_id": video, "timeOffset": offset_ms, "duration": 2_820_000,
                   "watched": WatchedField::from_flags(&flags, &order()).encode() }
    })
}

fn position(host: &Host, video: &str) -> Option<f64> {
    host.snapshot()
        .watch_progress
        .iter()
        .find(|entry| entry.video.id == video)
        .and_then(|entry| entry.position)
}

fn pause(fixture: &mut Fixture) {
    fixture
        .host
        .dispatch(action(&json!({ "type": "set_paused", "paused": true })))
        .expect("pausing");
    fixture.host.sync();
}

fn held(fixture: &Fixture) -> RemoteItem {
    let item = fixture
        .stremio
        .stored()
        .into_iter()
        .next()
        .expect("an item");
    RemoteItem::parse(item).expect("a library item")
}

#[test]
fn with_sync_off_the_host_works_and_asks_stremio_nothing() {
    let mut f = fixture(account(), OLDER);

    play(&mut f, "tt0903747:1:2");
    watching(&mut f, 400.0, OLDER + 10_000);
    pause(&mut f);
    f.host
        .dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping");
    f.host.sync();
    f.host.shutdown();
    assert!(f.host.pull_remote().is_none());

    assert_eq!(f.stremio.calls(), Vec::<String>::new());
    assert_eq!(position(&f.host, "tt0903747:1:2"), Some(400.0));
}

#[test]
fn a_host_built_without_sync_refuses_to_sign_in() {
    let mut host = Host::new(
        Arc::new(InMemoryStore::new()),
        Arc::new(FixtureFetcher::new()),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host starts");

    let refused = host.dispatch(action(&json!({
        "type": "sign_in_stremio", "email": "me@example.org", "password": "x"
    })));

    let refused = refused.expect_err("a Host without sync refuses to sign in");
    assert_eq!(refused, ActionError::SyncUnavailable);
    assert_eq!(wire_kind(refused), json!("sync_unavailable"));
}

#[test]
fn signing_in_keeps_the_key_in_the_secret_store_and_no_credential_travels() {
    let mut f = fixture(account(), OLDER);

    let response = f
        .host
        .dispatch(action(&json!({
            "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2"
        })))
        .expect("signing in");

    assert!(f.secrets.holds(CredentialKind::StremioAuthKey));
    let snapshot = &response.snapshots[0];
    assert!(snapshot.protection.stremio_held);
    let published = serde_json::to_string(snapshot).expect("serializes");
    for secret in ["AUTHKEY", "hunter2"] {
        assert!(!published.contains(secret), "{secret} reached a Snapshot");
        assert!(!format!("{response:?}").contains(secret));
    }
    let action = action(&json!({
        "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2"
    }));
    assert!(!format!("{action:?}").contains("hunter2"), "Debug leaks it");
}

#[test]
fn a_refused_sign_in_holds_nothing_and_says_why_without_the_password() {
    let mut f = fixture(account(), OLDER);

    let refused = f
        .host
        .dispatch(action(&json!({
            "type": "sign_in_stremio", "email": "me@example.org", "password": "wrong"
        })))
        .unwrap_err();

    assert!(matches!(refused, ActionError::Sync { .. }));
    assert_eq!(wire_kind(refused.clone()), json!("sync"));
    assert!(!refused.to_string().contains("wrong"));
    assert!(!f.secrets.holds(CredentialKind::StremioAuthKey));
    assert!(!f.host.snapshot().protection.stremio_held);
}

#[test]
fn a_sign_in_that_is_not_shaped_like_one_is_refused_before_anything_is_asked() {
    let mut f = fixture(account(), OLDER);

    let refused = f.host.dispatch(action(&json!({
        "type": "sign_in_stremio", "email": "nope", "password": "x"
    })));

    let refused = refused.expect_err("a sign-in that is not shaped like one is refused");
    assert!(matches!(refused, ActionError::InvalidStremioLogin(_)));
    assert_eq!(wire_kind(refused), json!("invalid_stremio_login"));
    assert_eq!(f.stremio.calls(), Vec::<String>::new());
}

#[test]
fn signing_out_takes_the_key_out_and_stops_all_calls() {
    let mut f = fixture(account(), OLDER);
    sign_in(&mut f).expect("signing in");
    let before = f.stremio.calls().len();

    f.host
        .dispatch(action(&json!({ "type": "sign_out_stremio" })))
        .expect("signing out");
    play(&mut f, "tt0903747:1:2");
    pause(&mut f);

    assert!(!f.secrets.holds(CredentialKind::StremioAuthKey));
    assert!(!f.host.snapshot().protection.stremio_held);
    assert_eq!(f.stremio.calls().len(), before);
}

#[test]
fn on_open_remote_progress_newer_than_the_local_record_is_merged_in() {
    let mut f = fixture(
        account().holding(vec![remote("tt0903747:1:2", 900_000, &[])]),
        OLDER,
    );
    play(&mut f, "tt0903747:1:2");
    watching(&mut f, 300.0, OLDER + 10);
    f.host
        .dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping");
    f.host.sync();

    sign_in(&mut f).expect("signing in pulls");

    assert_eq!(position(&f.host, "tt0903747:1:2"), Some(900.0));
}

#[test]
fn synced_watch_progress_groups_into_continue_watching_like_local_progress() {
    // The Host finished 1:1; the account played on to 1:2 afterwards. The pull
    // makes 1:2 the Title's card exactly as a local play would (#273).
    let mut f = fixture(
        account().holding(vec![remote("tt0903747:1:2", 900_000, &[1])]),
        OLDER,
    );
    play(&mut f, "tt0903747:1:1");
    watching(&mut f, 2_810.0, OLDER + 10);
    f.host
        .dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping");
    f.host.sync();

    sign_in(&mut f).expect("signing in pulls");

    let snapshot = f.host.snapshot();
    assert_eq!(
        snapshot.continue_watching.len(),
        1,
        "synced progress is grouped by Title like local progress: {:?}",
        snapshot.continue_watching
    );
    let card = &snapshot.continue_watching[0];
    assert_eq!(card.video.id, "tt0903747:1:2");
    assert_eq!(card.position, Some(900.0));
    assert_eq!(card.duration, Some(2_820.0));
    assert!(
        snapshot.watch_progress.len() >= 2,
        "both Videos keep their Watch progress: {:?}",
        snapshot.watch_progress
    );
}

#[test]
fn on_open_remote_progress_older_than_the_local_record_is_not_taken() {
    let mut f = fixture(
        account().holding(vec![remote("tt0903747:1:2", 900_000, &[])]),
        NEWER,
    );
    play(&mut f, "tt0903747:1:2");
    watching(&mut f, 300.0, NEWER + 10);

    sign_in(&mut f).expect("signing in pulls");

    assert_eq!(position(&f.host, "tt0903747:1:2"), Some(300.0));
}

#[test]
fn on_pause_local_progress_newer_than_the_account_is_pushed() {
    let mut f = fixture(
        account().holding(vec![remote("tt0903747:1:2", 900_000, &[])]),
        NEWER,
    );
    sign_in(&mut f).expect("signing in");
    play(&mut f, "tt0903747:1:2");
    watching(&mut f, 1500.0, NEWER + 10);

    pause(&mut f);

    assert_eq!(held(&f).offset_seconds(), Some(1500.0));
}

#[test]
fn on_stop_and_on_exit_local_progress_is_pushed() {
    let mut f = fixture(account(), NEWER);
    sign_in(&mut f).expect("signing in");
    play(&mut f, "tt0903747:1:2");
    watching(&mut f, 700.0, NEWER + 10);
    f.host
        .dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping");
    f.host.sync();
    assert_eq!(held(&f).offset_seconds(), Some(700.0), "stop pushes");

    play(&mut f, "tt0903747:1:3");
    watching(&mut f, 50.0, NEWER + 20);
    f.host.shutdown();
    assert_eq!(held(&f).video_id(), Some("tt0903747:1:3"), "exit pushes");
}

#[test]
fn the_watched_bitfield_is_merged_not_overwritten_by_a_position() {
    // The account has episode 1:1 watched; the Host finishes 1:3. Both end up
    // watched, and the Host's newer write does not erase the account's.
    let mut f = fixture(
        account().holding(vec![remote("tt0903747:1:1", 0, &[1])]),
        NEWER,
    );
    sign_in(&mut f).expect("signing in");
    play(&mut f, "tt0903747:1:3");
    watching(&mut f, 2810.0, NEWER + 10);

    pause(&mut f);

    let flags = held(&f).watched().expect("a field").resolve(&order());
    assert_eq!(flags, vec![false, true, false, true, false]);
}

#[test]
fn a_stremio_that_is_down_never_stops_playback_or_local_progress() {
    let mut f = fixture(account(), NEWER);
    sign_in(&mut f).expect("signing in");
    f.stremio.failing_library();
    play(&mut f, "tt0903747:1:2");
    watching(&mut f, 400.0, NEWER + 10);

    pause(&mut f);
    f.host.shutdown();
    assert!(f.host.pull_remote().is_none());

    assert_eq!(position(&f.host, "tt0903747:1:2"), Some(400.0));
}

fn play_movie(fixture: &mut Fixture, id: &str, name: &str) {
    fixture
        .host
        .dispatch(action(&json!({
            "type": "play_stream",
            "video": { "type": "movie", "id": id },
            "addon": SERIES_ID,
            "title": { "addon": SERIES_ID, "id": id, "type": "movie",
                       "name": name, "poster": null },
            "stream": { "name": "1080p",
                        "playback": { "kind": "direct", "url": EPISODE } },
        })))
        .expect("playing movie");
    fixture.host.sync();
}

fn held_for(fixture: &Fixture, id: &str) -> Option<RemoteItem> {
    fixture
        .stremio
        .stored()
        .into_iter()
        .filter_map(|item| RemoteItem::parse(item).ok())
        .find(|item| item.id() == id)
}

#[test]
fn on_ended_sample_pushes_that_title_once_and_not_on_later_ticks() {
    let mut f = fixture(account(), NEWER);
    sign_in(&mut f).expect("signing in");
    play(&mut f, "tt0903747:1:2");
    watching(&mut f, 600.0, NEWER + 10);
    assert!(
        held_for(&f, "tt0903747").is_none(),
        "mid-play sample ticks do not push to Stremio"
    );

    f.player.now_reporting(Observation {
        state: PlaybackState::Ended,
        position: Some(2820.0),
        duration: Some(2820.0),
        ..Observation::idle()
    });
    f.clock.set(NEWER + 20);
    let ended = f.host.sample().expect("reaching Ended publishes");
    f.host.sync();
    assert!(
        ended.playback.autoplay.is_some(),
        "Autoplay's countdown runs beside the push, and asks Stremio nothing of its own"
    );

    let item = held_for(&f, "tt0903747").expect("Ended pushes that Title");
    assert_eq!(item.video_id(), Some("tt0903747:1:2"));
    assert_eq!(item.offset_seconds(), Some(2820.0));
    let flags = item.watched().expect("a bitfield").resolve(&order());
    assert_eq!(flags, vec![false, false, true, false, false]);

    let calls_after_ended = f.stremio.calls().len();

    // Repeating the same Ended report returns None and calls Stremio no more.
    f.clock.set(NEWER + 30);
    assert!(f.host.sample().is_none());
    assert_eq!(f.stremio.calls().len(), calls_after_ended);

    // Even when another field moves while still Ended, Stremio is not called again.
    f.player.now_reporting(Observation {
        state: PlaybackState::Ended,
        position: Some(2820.0),
        duration: Some(2820.0),
        buffered: Some(Buffered {
            start: 0.0,
            end: 100.0,
        }),
        ..Observation::idle()
    });
    f.clock.set(NEWER + 40);
    assert!(f.host.sample().is_some());
    assert_eq!(f.stremio.calls().len(), calls_after_ended);
}

#[test]
fn a_play_action_replacing_a_loaded_stream_pushes_the_replaced_title() {
    let mut f = fixture(account(), NEWER);
    sign_in(&mut f).expect("signing in");
    f.host
        .dispatch(action(&json!({
            "type": "open_title",
            "addon": SERIES_ID,
            "title": { "type": "series", "id": "tt0903747" },
        })))
        .expect("opening the series caches its videos");

    // 1. play_stream replacing a loaded Stream pushes the replaced Title (not the new one).
    play(&mut f, "tt0903747:1:1");
    watching(&mut f, 1500.0, NEWER + 10);
    f.clock.set(NEWER + 20);
    play_movie(&mut f, "tt0133093", "The Matrix");

    let series = held_for(&f, "tt0903747").expect("replaced series was pushed");
    assert_eq!(series.video_id(), Some("tt0903747:1:1"));
    assert_eq!(series.offset_seconds(), Some(1500.0));
    assert!(
        held_for(&f, "tt0133093").is_none(),
        "the newly opened Title is not pushed on open"
    );

    // 2. Replacing The Matrix (at 120s) with Breaking Bad 1:1 via play_stream pushes The Matrix.
    watching(&mut f, 120.0, NEWER + 30);
    f.clock.set(NEWER + 40);
    play(&mut f, "tt0903747:1:1");

    let movie = held_for(&f, "tt0133093").expect("replaced movie was pushed");
    assert_eq!(movie.offset_seconds(), Some(120.0));

    // 3. next_episode replacing 1:1 (at 900s) pushes 1:1.
    watching(&mut f, 900.0, NEWER + 50);
    f.clock.set(NEWER + 60);
    f.host
        .dispatch(action(&json!({ "type": "next_episode" })))
        .expect("next_episode plays 1:2");
    f.host.sync();

    let series = held_for(&f, "tt0903747").expect("replaced 1:1 was pushed");
    assert_eq!(series.video_id(), Some("tt0903747:1:1"));
    assert_eq!(series.offset_seconds(), Some(900.0));

    // 4. previous_episode replacing 1:2 (at 400s) pushes 1:2.
    watching(&mut f, 400.0, NEWER + 70);
    f.clock.set(NEWER + 80);
    f.host
        .dispatch(action(&json!({ "type": "previous_episode" })))
        .expect("previous_episode plays 1:1");
    f.host.sync();

    let series = held_for(&f, "tt0903747").expect("replaced 1:2 was pushed");
    assert_eq!(series.video_id(), Some("tt0903747:1:2"));
    assert_eq!(series.offset_seconds(), Some(400.0));

    // 5. resume replacing 1:1 (now watched at 2810s) pushes 1:1 as watched before resuming The Matrix.
    watching(&mut f, 2810.0, NEWER + 90);
    f.clock.set(NEWER + 100);
    f.host
        .dispatch(action(&json!({
            "type": "resume",
            "video": { "type": "movie", "id": "tt0133093" },
        })))
        .expect("resuming movie");
    f.host.sync();

    let series = held_for(&f, "tt0903747").expect("replaced 1:1 was pushed on resume");
    assert_eq!(series.video_id(), Some("tt0903747:1:1"));
    assert_eq!(series.offset_seconds(), Some(2810.0));
    let flags = series.watched().expect("a bitfield").resolve(&order());
    assert_eq!(flags, vec![false, true, false, false, false]);

    // 6. play_up_next replacing The Matrix (at 250s) pushes The Matrix.
    watching(&mut f, 250.0, NEWER + 110);
    f.clock.set(NEWER + 120);
    f.host
        .dispatch(action(&json!({
            "type": "play_up_next",
            "title": { "type": "series", "id": "tt0903747" },
        })))
        .expect("playing up next for Breaking Bad");
    f.host.sync();

    let movie = held_for(&f, "tt0133093").expect("replaced movie was pushed on play_up_next");
    assert_eq!(movie.offset_seconds(), Some(250.0));
}

#[test]
fn a_play_from_idle_with_nothing_loaded_pushes_nothing_extra() {
    let mut f = fixture(account(), NEWER);
    sign_in(&mut f).expect("signing in");
    let after_sign_in = f.stremio.calls().len();

    // Play from initial idle.
    play(&mut f, "tt0903747:1:1");
    assert_eq!(
        f.stremio.calls().len(),
        after_sign_in,
        "playing from initial idle asks Stremio nothing"
    );

    // Stop (which pushes), then resume from idle -> asks nothing extra.
    watching(&mut f, 300.0, NEWER + 10);
    f.host
        .dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping");
    f.host.sync();
    let after_stop = f.stremio.calls().len();

    f.clock.set(NEWER + 20);
    f.host
        .dispatch(action(&json!({
            "type": "resume",
            "video": { "type": "series", "id": "tt0903747:1:1" },
        })))
        .expect("resuming from idle");
    assert_eq!(
        f.stremio.calls().len(),
        after_stop,
        "resuming from idle asks Stremio nothing"
    );

    // If an open fails and leaves playback Idle, a retry play pushes nothing extra.
    f.player.now_reporting(Observation {
        state: PlaybackState::Idle,
        failure: Some("404".to_owned()),
        ..Observation::idle()
    });
    f.clock.set(NEWER + 30);
    f.host.sample().expect("failure publishes");
    f.host.sync();
    let after_failure = f.stremio.calls().len();

    f.clock.set(NEWER + 40);
    play(&mut f, "tt0903747:1:2");
    assert_eq!(
        f.stremio.calls().len(),
        after_failure,
        "replacing a failed open that never loaded asks Stremio nothing"
    );
}

#[test]
fn with_no_account_ended_and_replace_ask_stremio_nothing() {
    let mut f = fixture(account(), NEWER);

    play(&mut f, "tt0903747:1:1");
    watching(&mut f, 600.0, NEWER + 10);
    f.player.now_reporting(Observation {
        state: PlaybackState::Ended,
        position: Some(2820.0),
        duration: Some(2820.0),
        ..Observation::idle()
    });
    f.clock.set(NEWER + 20);
    f.host.sample().expect("reaching Ended publishes");
    f.host.sync();

    f.clock.set(NEWER + 30);
    f.host
        .dispatch(action(&json!({ "type": "next_episode" })))
        .expect("next_episode works with no account");
    f.host.sync();

    f.clock.set(NEWER + 40);
    play_movie(&mut f, "tt0133093", "The Matrix");

    assert_eq!(f.stremio.calls(), Vec::<String>::new());
}

#[test]
fn a_stremio_that_errors_leaves_ended_tick_and_play_replacement_succeeding() {
    let mut f = fixture(account(), NEWER);
    sign_in(&mut f).expect("signing in");
    f.stremio.failing_library();

    play(&mut f, "tt0903747:1:1");
    watching(&mut f, 600.0, NEWER + 10);

    f.player.now_reporting(Observation {
        state: PlaybackState::Ended,
        position: Some(2820.0),
        duration: Some(2820.0),
        ..Observation::idle()
    });
    f.clock.set(NEWER + 20);
    let ended = f
        .host
        .sample()
        .expect("reaching Ended succeeds even when Stremio is down");
    assert_eq!(ended.playback.state, PlaybackState::Ended);
    assert!(
        ended.playback.autoplay.is_some(),
        "a Stremio that is down does not stop Autoplay's countdown"
    );

    f.clock.set(NEWER + 30);
    let next = f
        .host
        .dispatch(action(&json!({ "type": "next_episode" })))
        .expect("replacing a loaded Stream succeeds even when Stremio is down");
    assert_eq!(
        next.snapshots[0]
            .playback
            .now_playing
            .as_ref()
            .map(|playing| playing.video.id.as_str()),
        Some("tt0903747:1:2")
    );
}

// --- TMDB identity sync (#416, ADR-0048) -------------------------------------

const TMDB_KEY: &str = "0123456789abcdef0123456789abcdef";
const TMDB_EXTERNAL_IDS_MOVIE: &str =
    "https://api.themoviedb.org/3/movie/603/external_ids?api_key=0123456789abcdef0123456789abcdef";
const TMDB_EXTERNAL_IDS_SERIES: &str =
    "https://api.themoviedb.org/3/tv/1396/external_ids?api_key=0123456789abcdef0123456789abcdef";
const TMDB_EXTERNAL_IDS_MOVIE_BODY: &str = include_str!("fixtures/tmdb-external-ids-matrix.json");
const TMDB_EXTERNAL_IDS_SERIES_BODY: &str = include_str!("fixtures/tmdb-external-ids-bb.json");

fn tmdb_order() -> Vec<String> {
    ["1:1", "1:2", "1:3", "2:1", "0:1"]
        .iter()
        .map(|n| format!("tt0903747:{n}"))
        .collect()
}

fn cached_tmdb_series() -> CachedTitle {
    let ep = |season: u32, episode: u32, name: &str| Video {
        id: format!("tmdb:1396:{season}:{episode}"),
        name: Some(name.to_owned()),
        season: Some(season),
        episode: Some(episode),
        thumbnail: None,
        air_date: None,
        description: None,
    };
    CachedTitle {
        title: Title {
            addon: None,
            id: "tmdb:1396".to_owned(),
            key: TitleKey::Tmdb { id: 1396 },
            r#type: "series".to_owned(),
            name: "Breaking Bad".to_owned(),
            poster: None,
            background: None,
            logo: None,
            description: None,
            release_info: None,
            runtime: None,
            imdb_rating: None,
            genres: Vec::new(),
            videos: vec![
                ep(1, 1, "Pilot"),
                ep(1, 2, "Cat's in the Bag..."),
                ep(1, 3, "...And the Bag's in the River"),
                ep(2, 1, "Seven Thirty-Seven"),
                ep(0, 1, "Good Cop / Bad Cop"),
            ],
            ratings: Vec::new(),
            certification: None,
            tagline: None,
            cast: Vec::new(),
            directors: Vec::new(),
            writers: Vec::new(),
        },
        read_at: NEWER,
        source: TitleSource::Tmdb,
        status: None,
        next_episode: None,
    }
}

fn assert_no_tmdb_written(stremio: &FixtureStremio) {
    for raw in stremio.stored() {
        let id = raw.get("_id").and_then(Value::as_str).unwrap_or_default();
        assert!(
            !id.starts_with("tmdb:"),
            "must never write tmdb: _id to Stremio account: {raw}"
        );
        if let Some(state) = raw.get("state") {
            for field in ["video_id", "videoId", "watched"] {
                if let Some(value) = state.get(field).and_then(Value::as_str) {
                    assert!(
                        !value.starts_with("tmdb:"),
                        "must never write tmdb: {field} to Stremio account: {raw}"
                    );
                }
            }
        }
    }
}

fn tmdb_host(
    store: Arc<InMemoryStore>,
    fetcher: Arc<FixtureFetcher>,
    stremio: Arc<FixtureStremio>,
    at: i64,
) -> (Host, Arc<FixturePlayer>, Arc<FixtureClock>) {
    let player = Arc::new(FixturePlayer::new());
    let clock = Arc::new(FixtureClock::new().at(at));
    let secrets = Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring));
    let host = Host::new(
        store,
        fetcher,
        secrets,
        Arc::new(FixtureProvider::new()),
        player.clone(),
        clock.clone(),
    )
    .expect("a Host starts")
    .with_stremio(stremio);
    (host, player, clock)
}

fn play_tmdb_movie(host: &mut Host) {
    host.dispatch(action(&json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": "tmdb:603" },
        "addon": SERIES_ID,
        "title": { "addon": null, "id": "tmdb:603", "type": "movie",
                   "name": "The Matrix", "poster": null },
        "stream": { "name": "1080p",
                    "playback": { "kind": "direct", "url": EPISODE } },
    })))
    .expect("playing tmdb movie");
    host.sync();
}

fn play_tmdb_episode(host: &mut Host, video: &str) {
    host.dispatch(action(&json!({
        "type": "play_stream",
        "video": { "type": "series", "id": video },
        "addon": SERIES_ID,
        "title": { "addon": null, "id": "tmdb:1396", "type": "series",
                   "name": "Breaking Bad", "poster": null },
        "stream": { "name": "1080p",
                    "playback": { "kind": "direct", "url": EPISODE } },
    })))
    .expect("playing tmdb episode");
    host.sync();
}

fn sign_in_host(host: &mut Host) {
    host.dispatch(action(&json!({
        "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2"
    })))
    .expect("signing in");
    host.sync();
}

#[test]
fn tmdb_film_syncs_both_directions_under_imdb_id_with_no_source_addon() {
    let remote_movie = json!({
        "_id": "tt0133093", "name": "The Matrix", "type": "movie",
        "removed": false, "temp": false, "_mtime": REMOTE_ISO,
        "state": { "video_id": "tt0133093", "timeOffset": 900_000,
                   "duration": 8_160_000, "timesWatched": 1 }
    });
    let stremio = Arc::new(account().holding(vec![remote_movie]));
    let store = Arc::new(
        InMemoryStore::new().holding_title_links(vec![TitleLink::whole(
            "movie",
            "tt0133093",
            host_core::TmdbId(603),
        )]),
    );
    let fetcher = Arc::new(FixtureFetcher::new());
    let (mut host, player, clock) = tmdb_host(store, fetcher, stremio.clone(), OLDER);

    // No Addon configured at all.
    play_tmdb_movie(&mut host);
    player.now_reporting(Observation::playing(300.0, 8160.0));
    clock.set(OLDER + 10);
    host.sample().expect("watch progress recorded");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping");
    host.sync();

    // Pull: remote tt0133093 (newer) merges into local tmdb:603.
    sign_in_host(&mut host);
    let entry = host
        .snapshot()
        .watch_progress
        .into_iter()
        .find(|e| e.title.id() == "tmdb:603")
        .expect("tmdb:603 entry");
    assert_eq!(entry.position, Some(900.0));
    assert!(entry.watched);

    // Push: local tmdb:603 (newer) writes back to tt0133093, never tmdb:603.
    clock.set(NEWER);
    play_tmdb_movie(&mut host);
    player.now_reporting(Observation::playing(2400.0, 8160.0));
    clock.set(NEWER + 10);
    host.sample().expect("watch progress recorded");
    host.sync();
    host.dispatch(action(&json!({ "type": "set_paused", "paused": true })))
        .expect("pausing pushes");
    host.sync();

    let items = stremio.stored();
    assert_eq!(
        items.len(),
        1,
        "must update tt0133093 in place, not add tmdb:603"
    );
    let pushed = RemoteItem::parse(items[0].clone()).expect("a library item");
    assert_eq!(pushed.id(), "tt0133093");
    assert_eq!(pushed.video_id(), Some("tt0133093"));
    assert_eq!(pushed.offset_seconds(), Some(2400.0));
    assert_no_tmdb_written(&stremio);
}

#[test]
fn tmdb_series_syncs_both_directions_and_bitfield_with_no_source_addon() {
    let remote_item = remote("tt0903747:1:2", 600_000, &[1]); // 1:1 watched in Cinemeta order
    let stremio = Arc::new(account().holding(vec![remote_item]));
    let store = Arc::new(
        InMemoryStore::new()
            .holding_title_links(vec![TitleLink::whole(
                "series",
                "tt0903747",
                host_core::TmdbId(1396),
            )])
            .holding_titles(vec![cached_tmdb_series()]),
    );
    let fetcher = Arc::new(FixtureFetcher::new());
    let (mut host, player, clock) = tmdb_host(store, fetcher.clone(), stremio.clone(), OLDER);

    // Local has 1:1 unwatched at 100s; no source Addon is configured.
    play_tmdb_episode(&mut host, "tmdb:1396:1:1");
    player.now_reporting(Observation::playing(100.0, 2820.0));
    clock.set(OLDER + 10);
    host.sample().expect("progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping");
    host.sync();

    // Pull: remote 1:1 watched marks tmdb:1396:1:1 watched, remote 1:2 lands as tmdb:1396:1:2.
    sign_in_host(&mut host);
    let snap = host.snapshot();
    let ep1 = snap
        .watch_progress
        .iter()
        .find(|e| e.video.id == "tmdb:1396:1:1")
        .expect("1:1 entry");
    assert!(ep1.watched, "account watched 1:1");
    let ep2 = snap
        .watch_progress
        .iter()
        .find(|e| e.video.id == "tmdb:1396:1:2")
        .expect("1:2 entry pulled as tmdb spelling");
    assert_eq!(ep2.position, Some(600.0));
    assert_eq!(ep2.title.id(), "tmdb:1396");
    assert_eq!(
        snap.continue_watching.len(),
        1,
        "one Continue watching card under tmdb:1396"
    );
    assert_eq!(snap.continue_watching[0].video.id, "tmdb:1396:1:2");

    // Push: finish 1:3 locally (newer). Account item keeps tt0903747, writes
    // tt0903747:1:3, and unions watched bitfield using TMDB Videos respelled.
    clock.set(NEWER);
    play_tmdb_episode(&mut host, "tmdb:1396:1:3");
    player.now_reporting(Observation::playing(2810.0, 2820.0));
    clock.set(NEWER + 10);
    host.sample().expect("progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping pushes");
    host.sync();

    let items = stremio.stored();
    assert_eq!(items.len(), 1);
    let pushed = RemoteItem::parse(items[0].clone()).expect("a library item");
    assert_eq!(pushed.id(), "tt0903747");
    assert_eq!(pushed.video_id(), Some("tt0903747:1:3"));
    let flags = pushed.watched().expect("a bitfield").resolve(&order());
    assert_eq!(flags, vec![false, true, false, true, false]);
    assert!(
        fetcher.asked().is_empty(),
        "cached TMDB Videos and kept link required zero network calls: {:?}",
        fetcher.asked()
    );
    assert_no_tmdb_written(&stremio);
}

#[test]
fn unlinked_pulled_item_links_via_external_ids_without_querying_unrelated_library_items() {
    let remote_movie = json!({
        "_id": "tt0133093", "name": "The Matrix", "type": "movie",
        "removed": false, "temp": false, "_mtime": REMOTE_ISO,
        "state": { "video_id": "tt0133093", "timeOffset": 1_200_000,
                   "duration": 8_160_000, "timesWatched": 0 }
    });
    let unrelated = |id: &str| {
        json!({
            "_id": id, "name": format!("Other {id}"), "type": "movie",
            "removed": false, "temp": false, "_mtime": REMOTE_ISO,
            "state": { "video_id": id, "timeOffset": 50_000,
                       "duration": 5_000_000, "timesWatched": 0 }
        })
    };
    let stremio = Arc::new(account().holding(vec![
        unrelated("tt0000001"),
        unrelated("tt0000002"),
        unrelated("tt0000003"),
        remote_movie,
        unrelated("tt0000004"),
    ]));
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new().serving(TMDB_EXTERNAL_IDS_MOVIE, TMDB_EXTERNAL_IDS_MOVIE_BODY),
    );
    let (mut host, player, clock) =
        tmdb_host(store.clone(), fetcher.clone(), stremio.clone(), OLDER);
    host.dispatch(action(&json!({ "type": "set_tmdb_key", "key": TMDB_KEY })))
        .expect("key set");

    play_tmdb_movie(&mut host);
    player.now_reporting(Observation::playing(100.0, 8160.0));
    clock.set(OLDER + 10);
    host.sample().expect("progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping");
    host.sync();

    sign_in_host(&mut host);

    let entry = host
        .snapshot()
        .watch_progress
        .into_iter()
        .find(|e| e.title.id() == "tmdb:603")
        .expect("tmdb:603 entry");
    assert_eq!(entry.position, Some(1200.0));
    assert_eq!(store.persisted_title_links().len(), 1);
    assert_eq!(store.persisted_title_links()[0].source_id, "tt0133093");
    assert_eq!(store.persisted_title_links()[0].tmdb_id, 603);
    assert_eq!(
        fetcher.asked(),
        vec![TMDB_EXTERNAL_IDS_MOVIE.to_owned()],
        "must resolve only the one unlinked local TMDB entry, never per remote library item"
    );

    // Second pull reuses the kept link with no second TMDB call.
    host.pull_remote();
    assert_eq!(fetcher.asked().len(), 1);
    assert_no_tmdb_written(&stremio);
}

#[test]
fn movie_and_series_sharing_a_tmdb_number_sync_independently() {
    // TMDB movie and TV namespaces overlap (e.g. movie 1396 vs TV 1396).
    let remote_movie = json!({
        "_id": "tt0099999", "name": "Movie 1396", "type": "movie",
        "removed": false, "temp": false, "_mtime": REMOTE_ISO,
        "state": { "video_id": "tt0099999", "timeOffset": 400_000,
                   "duration": 6_000_000, "timesWatched": 0 }
    });
    let remote_series = remote("tt0903747:1:1", 900_000, &[]);
    let stremio = Arc::new(account().holding(vec![remote_movie, remote_series]));
    let store = Arc::new(InMemoryStore::new().holding_title_links(vec![
        TitleLink::whole("movie", "tt0099999", host_core::TmdbId(1396)),
        TitleLink::whole("series", "tt0903747", host_core::TmdbId(1396)),
    ]));
    let (mut host, player, clock) = tmdb_host(
        store,
        Arc::new(FixtureFetcher::new()),
        stremio.clone(),
        OLDER,
    );

    // Play movie tmdb:1396, then series tmdb:1396:1:1.
    host.dispatch(action(&json!({
        "type": "play_stream",
        "video": { "type": "movie", "id": "tmdb:1396" },
        "addon": SERIES_ID,
        "title": { "addon": null, "id": "tmdb:1396", "type": "movie",
                   "name": "Movie 1396", "poster": null },
        "stream": { "name": "1080p",
                    "playback": { "kind": "direct", "url": EPISODE } },
    })))
    .expect("movie plays");
    host.sync();
    player.now_reporting(Observation::playing(100.0, 6000.0));
    clock.set(OLDER + 10);
    host.sample().expect("movie progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("movie stops");
    host.sync();

    play_tmdb_episode(&mut host, "tmdb:1396:1:1");
    player.now_reporting(Observation::playing(200.0, 2820.0));
    clock.set(OLDER + 20);
    host.sample().expect("series progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("series stops");
    host.sync();

    // Pull merges each into its own type without cross-contamination.
    sign_in_host(&mut host);
    let snap = host.snapshot();
    let movie = snap
        .watch_progress
        .iter()
        .find(|e| e.title.r#type() == "movie" && e.title.id() == "tmdb:1396")
        .expect("movie entry");
    let series = snap
        .watch_progress
        .iter()
        .find(|e| e.title.r#type() == "series" && e.title.id() == "tmdb:1396")
        .expect("series entry");
    assert_eq!(movie.position, Some(400.0));
    assert_eq!(series.position, Some(900.0));

    // Push series tmdb:1396 writes only to tt0903747, never tt0099999.
    clock.set(NEWER);
    play_tmdb_episode(&mut host, "tmdb:1396:1:1");
    player.now_reporting(Observation::playing(1500.0, 2820.0));
    clock.set(NEWER + 10);
    host.sample().expect("series progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("series stops and pushes");
    host.sync();

    let stored = stremio.stored();
    let series_remote = RemoteItem::parse(
        stored
            .iter()
            .find(|v| v["_id"] == "tt0903747")
            .cloned()
            .expect("tt0903747"),
    )
    .unwrap();
    let movie_remote = RemoteItem::parse(
        stored
            .iter()
            .find(|v| v["_id"] == "tt0099999")
            .cloned()
            .expect("tt0099999"),
    )
    .unwrap();
    assert_eq!(series_remote.offset_seconds(), Some(1500.0));
    assert_eq!(movie_remote.offset_seconds(), Some(400.0));
    assert_no_tmdb_written(&stremio);
}

#[test]
fn tmdb_title_with_no_imdb_id_is_not_pushed_and_never_errors() {
    let stremio = Arc::new(account());
    let store = Arc::new(InMemoryStore::new());
    let fetcher = Arc::new(
        FixtureFetcher::new().serving(TMDB_EXTERNAL_IDS_MOVIE, r#"{"id":603,"imdb_id":null}"#),
    );
    let (mut host, player, clock) = tmdb_host(store, fetcher, stremio.clone(), NEWER);
    host.dispatch(action(&json!({ "type": "set_tmdb_key", "key": TMDB_KEY })))
        .expect("key set");
    sign_in_host(&mut host);

    play_tmdb_movie(&mut host);
    player.now_reporting(Observation::playing(500.0, 8160.0));
    clock.set(NEWER + 10);
    host.sample().expect("progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "set_paused", "paused": true })))
        .expect("pausing does not error when no tt id exists");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping does not error when no tt id exists");
    host.sync();
    host.shutdown();

    assert!(stremio.stored().is_empty(), "nothing pushed with no tt id");
    assert_no_tmdb_written(&stremio);
}

#[test]
fn push_learns_imdb_id_from_external_ids_and_never_writes_tmdb_id() {
    let stremio = Arc::new(account());
    let store = Arc::new(InMemoryStore::new().holding_titles(vec![cached_tmdb_series()]));
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(TMDB_EXTERNAL_IDS_MOVIE, TMDB_EXTERNAL_IDS_MOVIE_BODY)
            .serving(TMDB_EXTERNAL_IDS_SERIES, TMDB_EXTERNAL_IDS_SERIES_BODY),
    );
    let (mut host, player, clock) = tmdb_host(store, fetcher, stremio.clone(), NEWER);
    host.dispatch(action(&json!({ "type": "set_tmdb_key", "key": TMDB_KEY })))
        .expect("key set");
    sign_in_host(&mut host);

    // Push film (learns tt0133093 from /external_ids).
    play_tmdb_movie(&mut host);
    player.now_reporting(Observation::playing(420.0, 8160.0));
    clock.set(NEWER + 10);
    host.sample().expect("progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping pushes film");
    host.sync();

    // Push series (learns tt0903747 from /external_ids).
    play_tmdb_episode(&mut host, "tmdb:1396:1:2");
    player.now_reporting(Observation::playing(2810.0, 2820.0));
    clock.set(NEWER + 20);
    host.sample().expect("progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "stop_playback" })))
        .expect("stopping pushes series");
    host.sync();

    let stored = stremio.stored();
    assert_eq!(stored.len(), 2);
    let film = RemoteItem::parse(
        stored
            .iter()
            .find(|item| item["_id"] == "tt0133093")
            .cloned()
            .expect("film stored under tt0133093"),
    )
    .expect("valid item");
    assert_eq!(film.video_id(), Some("tt0133093"));
    assert_eq!(film.offset_seconds(), Some(420.0));
    assert_no_tmdb_written(&stremio);

    let series = RemoteItem::parse(
        stored
            .into_iter()
            .find(|item| item["_id"] == "tt0903747")
            .expect("series stored under tt0903747"),
    )
    .expect("valid item");
    assert_eq!(series.video_id(), Some("tt0903747:1:2"));
    assert_eq!(
        series.watched().expect("bitfield").resolve(&order()),
        vec![false, false, true, false, false]
    );
}

#[test]
fn library_item_with_kept_link_protects_tmdb_cached_copy_from_eviction() {
    let other_titles: Vec<CachedTitle> = (0..host_core::MAX_CACHED_TITLES)
        .map(|i| CachedTitle {
            title: Title {
                addon: None,
                id: format!("tmdb:{}", 10_000 + i),
                key: TitleKey::Tmdb {
                    id: 10_000 + i as u32,
                },
                r#type: "movie".to_owned(),
                name: format!("Other {i}"),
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
            read_at: OLDER + i as i64,
            source: TitleSource::Tmdb,
            status: None,
            next_episode: None,
        })
        .collect();
    let mut titles = vec![cached_tmdb_series()];
    titles[0].read_at = OLDER - 10; // oldest entry
    titles.extend(other_titles);

    let store = Arc::new(
        InMemoryStore::new()
            .holding_title_links(vec![TitleLink::whole(
                "series",
                "tt0903747",
                host_core::TmdbId(1396),
            )])
            .holding_titles(titles),
    );
    let stremio = Arc::new(account().holding(vec![remote("tt0903747:1:1", 0, &[1])]));
    let (mut host, _, _) = tmdb_host(
        store.clone(),
        Arc::new(FixtureFetcher::new()),
        stremio,
        NEWER,
    );

    sign_in_host(&mut host);

    let kept = store.persisted_titles();
    assert!(
        kept.iter()
            .any(|c| c.title.key == TitleKey::Tmdb { id: 1396 }),
        "Library item tt0903747 must protect linked tmdb:1396 cache entry"
    );
}

// What a push may do to the account's item (#546, ADR-0061 §2 and §3).

/// `{prefix}:{s}:{e}` in the cached series' order.
fn spelled_order(prefix: &str) -> Vec<String> {
    tmdb_order()
        .iter()
        .map(|id| id.replacen("tt0903747", prefix, 1))
        .collect()
}

/// An account item carrying fields the Host does not read.
fn account_item(id: &str, kind: &str, video: Option<&str>, mtime: &str) -> Value {
    json!({
        "_id": id, "name": "Held", "type": kind,
        "removed": false, "temp": false, "_mtime": mtime,
        "background": "https://img.example.org/b.jpg",
        "logo": "https://img.example.org/l.png",
        "year": "2008-2013",
        "state": { "video_id": video, "timeOffset": 60_000, "duration": 2_820_000,
                   "season": 1, "episode": 1 }
    })
}

fn watched_in(prefix: &str) -> String {
    WatchedField::from_flags(&[true, false, false, false, false], &spelled_order(prefix)).encode()
}

fn linked_store() -> Arc<InMemoryStore> {
    Arc::new(
        InMemoryStore::new()
            .holding_title_links(vec![
                TitleLink::whole("series", "tt0903747", host_core::TmdbId(1396)),
                TitleLink::whole("movie", "tt0133093", host_core::TmdbId(603)),
            ])
            .holding_titles(vec![cached_tmdb_series()]),
    )
}

/// A signed-in Host over `items`.
fn signed_in(
    items: Vec<Value>,
) -> (
    Host,
    Arc<FixturePlayer>,
    Arc<FixtureClock>,
    Arc<FixtureStremio>,
) {
    let stremio = Arc::new(account().holding(items));
    let fetcher = Arc::new(FixtureFetcher::new());
    let (mut host, player, clock) = tmdb_host(linked_store(), fetcher, stremio.clone(), NEWER);
    sign_in_host(&mut host);
    (host, player, clock, stremio)
}

fn watch_then_pause(host: &mut Host, player: &FixturePlayer, clock: &FixtureClock) {
    player.now_reporting(Observation::playing(600.0, 2820.0));
    clock.set(NEWER + 10);
    host.sample().expect("progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "set_paused", "paused": true })))
        .expect("pausing");
    host.sync();
}

fn push_episode(items: Vec<Value>) -> Vec<Value> {
    let (mut host, player, clock, stremio) = signed_in(items);
    play_tmdb_episode(&mut host, "tmdb:1396:1:2");
    watch_then_pause(&mut host, &player, &clock);
    stremio.stored()
}

fn push_film(items: Vec<Value>) -> Vec<Value> {
    let (mut host, player, clock, stremio) = signed_in(items);
    play_tmdb_movie(&mut host);
    watch_then_pause(&mut host, &player, &clock);
    stremio.stored()
}

fn by_id<'a>(items: &'a [Value], id: &str) -> &'a Value {
    items
        .iter()
        .find(|item| item["_id"] == id)
        .unwrap_or_else(|| panic!("{id} is held: {items:?}"))
}

#[test]
fn watching_a_title_never_held_creates_it_outside_the_library() {
    let stored = push_episode(Vec::new());

    assert_eq!(stored.len(), 1);
    let item = by_id(&stored, "tt0903747");
    assert_eq!(item["removed"], json!(true));
    assert_eq!(item["temp"], json!(true));
}

#[test]
fn a_push_to_a_removed_item_leaves_it_removed_and_marks_it_temporary() {
    let mut held = account_item("tt0903747", "series", Some("tt0903747:1:1"), REMOTE_ISO);
    held["removed"] = json!(true);

    let stored = push_episode(vec![held]);

    let item = by_id(&stored, "tt0903747");
    assert_eq!(item["state"]["video_id"], json!("tt0903747:1:2"));
    assert_eq!(item["removed"], json!(true));
    assert_eq!(item["temp"], json!(true));
}

#[test]
fn a_push_to_a_saved_item_keeps_it_saved_and_keeps_what_the_host_does_not_read() {
    let held = account_item("tt0903747", "series", Some("tt0903747:1:1"), REMOTE_ISO);

    let stored = push_episode(vec![held]);

    let item = by_id(&stored, "tt0903747");
    assert_eq!(item["state"]["video_id"], json!("tt0903747:1:2"));
    assert_eq!(item["removed"], json!(false));
    assert_eq!(item["temp"], json!(false));
    assert_eq!(item["background"], json!("https://img.example.org/b.jpg"));
    assert_eq!(item["logo"], json!("https://img.example.org/l.png"));
    assert_eq!(item["year"], json!("2008-2013"));
    assert_eq!(item["state"]["season"], json!(1));
    assert_eq!(item["state"]["episode"], json!(1));
}

#[test]
fn a_film_held_by_its_tmdb_id_is_the_one_written_to() {
    let held = account_item("tmdb:603", "movie", Some("tmdb:603"), REMOTE_ISO);

    let stored = push_film(vec![held]);

    assert_eq!(stored.len(), 1, "no second item: {stored:?}");
    let item = by_id(&stored, "tmdb:603");
    assert_eq!(item["state"]["video_id"], json!("tmdb:603"));
    assert_eq!(item["state"]["timeOffset"], json!(600_000));
    assert_eq!(item["year"], json!("2008-2013"));
}

#[test]
fn a_tmdb_series_item_is_written_in_the_spelling_it_shows() {
    for prefix in ["tmdb:1396", "tt0903747"] {
        let video = format!("{prefix}:1:1");
        let mut held = account_item("tmdb:1396", "series", Some(&video), REMOTE_ISO);
        held["state"]["watched"] = json!(watched_in(prefix));

        let stored = push_episode(vec![held]);

        assert_eq!(stored.len(), 1, "{prefix}: {stored:?}");
        let item = RemoteItem::parse(stored[0].clone()).expect("an item");
        assert_eq!(item.id(), "tmdb:1396");
        assert_eq!(item.video_id(), Some(format!("{prefix}:1:2").as_str()));
        let field = item.watched().expect("a bitfield");
        assert!(field.encode().starts_with(&format!("{prefix}:1:1:")));
        assert_eq!(
            field.resolve(&spelled_order(prefix)),
            vec![true, false, false, false, false]
        );
    }
}

#[test]
fn a_tmdb_series_item_with_only_a_watched_anchor_is_spelled_from_it() {
    let mut held = account_item("tmdb:1396", "series", None, REMOTE_ISO);
    held["state"]["watched"] = json!(watched_in("tmdb:1396"));

    let stored = push_episode(vec![held]);

    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0]["state"]["video_id"], json!("tmdb:1396:1:2"));
}

#[test]
fn a_tmdb_series_item_whose_spelling_cannot_be_read_is_left_alone() {
    let mut mixed = account_item("tmdb:1396", "series", Some("tmdb:1396:1:1"), REMOTE_ISO);
    mixed["state"]["watched"] = json!(watched_in("tt0903747"));
    let mut garbled = account_item("tmdb:1396", "series", Some("tmdb:1396:1:1"), REMOTE_ISO);
    garbled["state"]["watched"] = json!("not a field");

    for held in [
        account_item("tmdb:1396", "series", None, REMOTE_ISO),
        account_item("tmdb:1396", "series", Some("kitsu:12:3"), REMOTE_ISO),
        account_item("tmdb:1396", "series", Some("tt9999999:1:1"), REMOTE_ISO),
        mixed,
        garbled,
    ] {
        let stored = push_episode(vec![held.clone()]);
        assert_eq!(stored, vec![held]);
    }
}

#[test]
fn a_title_held_under_both_ids_is_written_to_the_one_touched_last() {
    let older = "2019-01-01T00:00:00.000Z";
    for (imdb_at, tmdb_at, written, untouched) in [
        (older, REMOTE_ISO, "tmdb:1396", "tt0903747"),
        (REMOTE_ISO, older, "tt0903747", "tmdb:1396"),
    ] {
        let imdb = account_item("tt0903747", "series", Some("tt0903747:1:1"), imdb_at);
        let tmdb = account_item("tmdb:1396", "series", Some("tmdb:1396:1:1"), tmdb_at);

        let stored = push_episode(vec![imdb.clone(), tmdb.clone()]);

        assert_eq!(stored.len(), 2);
        assert_eq!(
            by_id(&stored, written)["state"]["timeOffset"],
            json!(600_000)
        );
        let before = if untouched == "tt0903747" { imdb } else { tmdb };
        assert_eq!(by_id(&stored, untouched), &before);
    }
}

#[test]
fn an_unreadable_tmdb_item_touched_last_does_not_stop_the_imdb_one() {
    let imdb = account_item(
        "tt0903747",
        "series",
        Some("tt0903747:1:1"),
        "2019-01-01T00:00:00Z",
    );
    let tmdb = account_item("tmdb:1396", "series", None, REMOTE_ISO);

    let stored = push_episode(vec![imdb, tmdb.clone()]);

    assert_eq!(stored.len(), 2);
    assert_eq!(by_id(&stored, "tmdb:1396"), &tmdb);
    assert_eq!(
        by_id(&stored, "tt0903747")["state"]["video_id"],
        json!("tt0903747:1:2")
    );
}

#[test]
fn a_tmdb_item_of_another_type_or_of_none_is_not_the_title() {
    let film = account_item("tmdb:1396", "movie", Some("tmdb:1396"), REMOTE_ISO);
    let mut untyped = account_item("tmdb:1396", "series", Some("tmdb:1396:1:1"), REMOTE_ISO);
    untyped.as_object_mut().expect("an object").remove("type");

    for held in [film, untyped] {
        let stored = push_episode(vec![held.clone()]);

        assert_eq!(stored.len(), 2, "{stored:?}");
        assert_eq!(by_id(&stored, "tmdb:1396"), &held);
        assert_eq!(by_id(&stored, "tt0903747")["removed"], json!(true));
    }
}

#[test]
fn an_item_of_another_type_under_the_imdb_id_is_not_overwritten_by_creating() {
    let held = account_item("tt0903747", "movie", Some("tt0903747"), REMOTE_ISO);

    let stored = push_episode(vec![held.clone()]);

    assert_eq!(stored, vec![held]);
}

#[test]
fn a_title_known_by_imdb_id_is_written_to_the_tmdb_item_that_holds_it() {
    let held = account_item("tmdb:1396", "series", Some("tmdb:1396:1:1"), REMOTE_ISO);
    let (mut host, player, clock, stremio) = signed_in(vec![held]);

    play_tmdb_title(&mut host, "tt0903747", "tt0903747:1:2");
    watch_then_pause(&mut host, &player, &clock);

    let stored = stremio.stored();
    assert_eq!(stored.len(), 1, "no second item: {stored:?}");
    assert_eq!(stored[0]["state"]["video_id"], json!("tmdb:1396:1:2"));
}

#[test]
fn a_pulled_tmdb_item_lands_on_local_videos_and_a_push_writes_nothing_back() {
    for local in ["tmdb:1396", "tt0903747"] {
        let mut held = account_item("tmdb:1396", "series", Some("tmdb:1396:1:2"), REMOTE_ISO);
        held["state"]["timeOffset"] = json!(900_000);
        held["state"]["watched"] = json!(watched_in("tmdb:1396"));
        let stremio = Arc::new(account().holding(vec![held.clone()]));
        // An IMDb Title's episode order comes from its Addon's `meta`.
        let manifest = format!(
            r#"{{"id":"{SERIES_ID}","name":"Series","version":"1.0.0",
                 "resources":["meta"],"types":["series"],"catalogs":[]}}"#
        );
        let fetcher = FixtureFetcher::new()
            .serving(SERIES, manifest)
            .serving(META_URL, SERIES_META);
        let (mut host, player, clock) =
            tmdb_host(linked_store(), Arc::new(fetcher), stremio.clone(), OLDER);
        host.dispatch(action(&json!({ "type": "add_addon", "url": SERIES })))
            .expect("configuring the Addon");
        play_tmdb_title(&mut host, local, &format!("{local}:1:1"));
        player.now_reporting(Observation::playing(100.0, 2820.0));
        clock.set(OLDER + 10);
        host.sample().expect("progress");
        host.sync();
        host.dispatch(action(&json!({ "type": "stop_playback" })))
            .expect("stopping");
        host.sync();

        sign_in_host(&mut host);

        let watch = host.snapshot().watch_progress;
        let video = |id: String| {
            watch
                .iter()
                .find(|entry| entry.video.id == id)
                .unwrap_or_else(|| panic!("{id}: {watch:?}"))
        };
        assert!(video(format!("{local}:1:1")).watched);
        assert_eq!(video(format!("{local}:1:2")).position, Some(900.0));

        // Played on from where the account left it, the push has nothing to say.
        clock.set(NEWER);
        play_tmdb_title(&mut host, local, &format!("{local}:1:2"));
        player.now_reporting(Observation::playing(900.0, 2820.0));
        clock.set(NEWER + 10);
        host.sample().expect("progress");
        host.sync();
        let asked = stremio.calls().len();
        host.dispatch(action(&json!({ "type": "set_paused", "paused": true })))
            .expect("pausing");
        host.sync();
        assert!(stremio.calls().len() > asked, "the push read the account");
        assert_eq!(stremio.stored(), vec![held], "{local}");
    }
}

fn play_tmdb_title(host: &mut Host, title: &str, video: &str) {
    host.dispatch(action(&json!({
        "type": "play_stream",
        "video": { "type": "series", "id": video },
        "addon": SERIES_ID,
        "title": { "addon": SERIES_ID, "id": title, "type": "series",
                   "name": "Breaking Bad", "poster": null },
        "stream": { "name": "1080p",
                    "playback": { "kind": "direct", "url": EPISODE } },
    })))
    .expect("playing an episode");
    host.sync();
}

// The watched field is in stremio-core's order: specials first (#546).

/// The episodes of `video`s the Host has as watched, after an account holding
/// `field` is pulled over entries for each of them.
fn watched_after_pull(field: &WatchedField) -> Vec<String> {
    let mut held = account_item("tt0903747", "series", None, REMOTE_ISO);
    held["state"]["watched"] = json!(field.encode());
    let stremio = Arc::new(account().holding(vec![held]));
    let (mut host, player, clock) = tmdb_host(
        linked_store(),
        Arc::new(FixtureFetcher::new()),
        stremio,
        OLDER,
    );
    for video in ["tmdb:1396:0:1", "tmdb:1396:1:1", "tmdb:1396:1:2"] {
        play_tmdb_episode(&mut host, video);
        player.now_reporting(Observation::playing(100.0, 2820.0));
        clock.set(OLDER + 10);
        host.sample().expect("progress");
        host.sync();
        host.dispatch(action(&json!({ "type": "stop_playback" })))
            .expect("stopping");
        host.sync();
    }
    sign_in_host(&mut host);
    let mut watched: Vec<String> = host
        .snapshot()
        .watch_progress
        .into_iter()
        .filter(|entry| entry.watched)
        .map(|entry| entry.video.id)
        .collect();
    watched.sort();
    watched
}

#[test]
fn episodes_and_specials_the_account_watched_are_read_in_its_order() {
    let field = |flags: [bool; 5]| WatchedField::from_flags(&flags, &order());

    assert_eq!(
        watched_after_pull(&field([false, true, true, false, false])),
        vec!["tmdb:1396:1:1", "tmdb:1396:1:2"]
    );
    assert_eq!(
        watched_after_pull(&field([true, false, false, false, false])),
        vec!["tmdb:1396:0:1"]
    );
    assert_eq!(
        watched_after_pull(&field([true, true, false, false, false])),
        vec!["tmdb:1396:0:1", "tmdb:1396:1:1"]
    );
}

#[test]
fn a_field_written_with_specials_last_still_reads_its_regular_episodes() {
    let earlier = WatchedField::from_flags(&[true, true, false, false, false], &tmdb_order());

    assert_eq!(
        watched_after_pull(&earlier),
        vec!["tmdb:1396:1:1", "tmdb:1396:1:2"]
    );
}

#[test]
fn an_episode_finished_here_is_written_as_stremio_would_write_it() {
    // 1:2 is the third of 0:1, 1:1, 1:2, 1:3, 2:1.
    let expected = WatchedField::from_flags(&[false, false, true, false, false], &order()).encode();
    assert!(expected.starts_with("tt0903747:1:2:3:"), "{expected}");

    // A TMDB Title, and one whose order comes from its Addon.
    let (mut host, player, clock, stremio) = signed_in(Vec::new());
    play_tmdb_episode(&mut host, "tmdb:1396:1:2");
    player.now_reporting(Observation::playing(2810.0, 2820.0));
    clock.set(NEWER + 10);
    host.sample().expect("progress");
    host.sync();
    host.dispatch(action(&json!({ "type": "set_paused", "paused": true })))
        .expect("pausing");
    host.sync();
    assert_eq!(stremio.stored()[0]["state"]["watched"], json!(expected));

    let mut f = fixture(account(), NEWER);
    sign_in(&mut f).expect("signing in");
    play(&mut f, "tt0903747:1:2");
    watching(&mut f, 2810.0, NEWER + 10);
    pause(&mut f);
    assert_eq!(f.stremio.stored()[0]["state"]["watched"], json!(expected));
}
