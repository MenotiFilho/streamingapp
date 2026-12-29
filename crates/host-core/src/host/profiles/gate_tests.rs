//! What a list read again does to the profile in use, and what was asked under
//! it (#595). Reading it again is the next ticket's, so it is handed in here.

use std::sync::Arc;

use super::*;
use crate::action::{Action, ACTION_VERSION};
use crate::background::{Job, Work};
use crate::library::LibraryCache;
use crate::response::Answer;
use crate::{
    FixtureClock, FixtureFetcher, FixturePlayer, FixtureProvider, FixtureStremio,
    InMemorySecretStore, InMemoryStore, LibraryEntry, SecretStore,
};

const MAIN: &str = "aaaa";
const EXTRA: &str = "bbbb";
const THIRD: &str = "cccc";
const ADDON: &str = "https://added.example.org/manifest.json";

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).unwrap()
}

fn profile(raw: &str) -> AccountProfile {
    AccountProfile {
        id: id(raw),
        name: "Invented".to_owned(),
        has_pin: true,
        can_manage_addons: true,
        main: raw == MAIN,
    }
}

fn action(body: &str) -> ValidatedAction {
    Action::parse(&format!(
        r#"{{"version":{ACTION_VERSION},"action":{body}}}"#
    ))
    .unwrap()
    .validate()
    .unwrap()
}

/// A Host with `open` in use out of the three listed.
fn host(open: &str) -> (Host, Arc<FixtureStremio>) {
    let store = InMemoryStore::new();
    let secrets = InMemorySecretStore::new();
    secrets
        .write(CredentialKind::StremioAuthKey, "fixture-main-key")
        .unwrap();
    let account =
        FixtureStremio::new().with_account("ada@example.org", "secret", "fixture-main-key");
    let stremio = Arc::new(account.holding(vec![serde_json::json!({
        "_id": "tt9000001", "name": "Theirs", "type": "movie", "removed": false,
        "temp": false, "_mtime": "2020-01-01T00:00:00.000Z",
        "state": {"timeOffset": 0, "duration": 0}
    })]));
    let mut host = Host::new(
        Arc::new(store),
        Arc::new(FixtureFetcher::new().serving(
            ADDON,
            r#"{"id":"org.example.added","name":"Added","version":"1.0.0",
                "resources":["meta"],"types":["movie"],"catalogs":[]}"#,
        )),
        Arc::new(secrets),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .unwrap()
    .with_stremio(stremio.clone());
    // Set behind the gate: choosing is the next ticket's.
    host.store = host.store.for_profile(&id(open));
    host.profiles = ProfileRecord {
        account: Some(MAIN.to_owned()),
        owner_known: true,
        list: [MAIN, EXTRA, THIRD].map(profile).into(),
        open: Some(id(open)),
        ..ProfileRecord::default()
    };
    (host, stremio)
}

fn read_again(host: &mut Host, list: &[&str]) -> bool {
    host.keep_list(Owned {
        main: id(MAIN),
        profile: id(MAIN),
        list: Some(list.iter().map(|raw| profile(raw)).collect()),
    })
}

fn play(host: &mut Host) {
    host.dispatch(
        Action::parse(&format!(
            r#"{{"version":{ACTION_VERSION},"action":{{"type":"play_stream",
            "video":{{"type":"movie","id":"tt9000009"}},"addon":"org.example.added",
            "title":{{"addon":null,"id":"tt9000009","type":"movie","name":"A Film","poster":null}},
            "stream":{{"name":null,"description":null,"filename":null,"bingeGroup":null,
            "playback":{{"kind":"direct","url":"https://stream.example.org/x.mkv"}}}}}}}}"#
        ))
        .unwrap(),
    )
    .unwrap();
}

#[test]
fn the_profile_in_use_gone_from_the_list_stops_its_stream_and_closes() {
    let (mut host, _) = host(EXTRA);
    play(&mut host);

    assert!(read_again(&mut host, &[MAIN, THIRD]));

    assert_eq!(host.profiles.open, None);
    let snapshot = host.snapshot();
    assert!(snapshot.playback.now_playing.is_none());
    assert!(snapshot.watch_progress.is_empty());
    // Where it got to is in its own rows.
    let kept = host.store.for_profile(&id(EXTRA)).read_watch_progress();
    assert_eq!(kept.unwrap().len(), 1);
}

#[test]
fn a_single_profile_left_opens_pin_or_not() {
    for open in [Some(EXTRA), None] {
        let (mut host, _) = host(EXTRA);
        host.profiles.open = open.map(id);

        assert!(read_again(&mut host, &[MAIN]));

        assert_eq!(host.profiles.open, Some(id(MAIN)));
    }
}

#[test]
fn a_list_that_keeps_the_profile_in_use_changes_nothing_in_front() {
    let (mut host, _) = host(EXTRA);

    assert!(!read_again(&mut host, &[MAIN, EXTRA]));

    assert_eq!(host.profiles.open, Some(id(EXTRA)));
    assert_eq!(host.profiles.list.len(), 2);
}

#[test]
fn a_library_answer_begun_before_keeps_nothing() {
    let (mut host, stremio) = host(MAIN);
    let view = host.view();
    let Answer::Library(before) = host
        .view()
        .ask(action(r#"{"type":"library"}"#), None)
        .unwrap()
        .answer
    else {
        panic!("not a Library");
    };
    assert_eq!(before.entries.len(), 1);
    host.shared.library().clear();

    host.close().unwrap();
    let answered = view.ask(action(r#"{"type":"library"}"#), None).unwrap();

    assert!(stremio.calls().contains(&"library_meta".to_owned()));
    let Answer::Library(library) = answered.answer else {
        panic!("not a Library");
    };
    assert_eq!(library.entries, Vec::<LibraryEntry>::new());
    let cache: std::sync::MutexGuard<'_, LibraryCache> = host.shared.library();
    assert!(cache.entries().is_empty());
}

#[test]
fn an_addon_fetched_before_is_not_added() {
    let (mut host, _) = host(MAIN);
    let ValidatedAction::AddAddon(url) =
        action(&format!(r#"{{"type":"add_addon","url":"{ADDON}"}}"#))
    else {
        panic!("not an add");
    };
    let fetched = host.plan_add_addon(url).fetch();

    host.close().unwrap();

    assert!(host.finish_add_addon(fetched).is_err());
    assert!(host.state.addons().is_empty());
    assert!(host.store.read_addons().unwrap().is_empty());
}

#[test]
fn what_was_queued_for_reading_is_dropped_and_a_push_owed_stays() {
    let (mut host, _) = host(EXTRA);
    host.shared.background().enqueue_pull(host.account_epoch);
    play(&mut host);
    host.dispatch(
        Action::parse(&format!(
            r#"{{"version":{ACTION_VERSION},"action":{{"type":"stop_playback"}}}}"#
        ))
        .unwrap(),
    )
    .unwrap();

    host.close().unwrap();

    let mut queue = host.shared.background();
    assert!(queue.take().is_empty());
    assert!(!queue.owes_a_pull());
    assert_eq!(queue.push_owners().count(), 1);
}

#[test]
fn closing_forgets_the_library_read_and_the_reads_still_waiting() {
    let (mut host, _) = host(MAIN);
    host.view()
        .ask(action(r#"{"type":"library"}"#), None)
        .unwrap();
    assert!(!host.shared.library().entries().is_empty());
    host.shared.background().enqueue(Job {
        key: crate::TitleKey::Tmdb { id: 1 },
        answered: None,
        work: Work::Discovered {
            id: crate::tmdb::TmdbId(1),
            kind: crate::tmdb::Kind::Movie,
        },
        askers: Vec::new(),
    });

    host.close().unwrap();

    assert!(host.shared.library().entries().is_empty());
    assert!(host.shared.background().take().is_empty());
}

/// The device's half is written from the local place, so what the profile
/// left had chosen must not be written there with it.
#[test]
fn a_device_limit_set_after_closing_carries_nothing_of_the_profile() {
    let (mut host, _) = host(MAIN);
    host.dispatch(
        Action::parse(&format!(
            r#"{{"version":{ACTION_VERSION},"action":{{"type":"set_subtitle_languages","languages":["pt"]}}}}"#
        ))
        .unwrap(),
    )
    .unwrap();

    host.close().unwrap();
    host.dispatch(
        Action::parse(&format!(
            r#"{{"version":{ACTION_VERSION},"action":{{"type":"set_torrent_cache","megabytes":4000}}}}"#
        ))
        .unwrap(),
    )
    .unwrap();

    let local = host.store.read_preferences().unwrap();
    assert!(local.subtitle_languages().is_empty());
}
