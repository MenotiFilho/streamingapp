//! What a list read again does to the profile in use, and what was asked under
//! it (#595). Reading it again is the next ticket's, so it is handed in here.

use crate::action::ActionError;
use crate::addon::{Addon, Manifest, ManifestUrl};
use crate::background::{FixtureRevisions, RevisionSink};
use crate::catalog::{CacheHints, MetaPreview};
use crate::meta::TitleKey;
use crate::request::TitleRef;
use std::sync::Arc;

use super::*;
use crate::action::{Action, ACTION_VERSION};
use crate::background::{Job, Work};
use crate::host::play::Planned;
use crate::library::LibraryCache;
use crate::playback::Telling;
use crate::response::Answer;
use crate::{
    FixtureClock, FixtureFetcher, FixturePlayer, FixtureProvider, FixtureStremio,
    InMemorySecretStore, InMemoryStore, SecretStore,
};

const MAIN: &str = "aaaa";
const EXTRA: &str = "bbbb";
const THIRD: &str = "cccc";
const ADDON: &str = "https://added.example.org/manifest.json";

const MANIFEST: &str = r#"{"id":"org.example.added","name":"Added","version":"1.0.0",
    "resources":["meta","stream"],"types":["movie"],"catalogs":[]}"#;

fn added() -> Addon {
    Addon::new(
        ManifestUrl::parse(ADDON).unwrap(),
        Manifest::parse(MANIFEST).unwrap(),
    )
}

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
        picture: None,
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
    let (host, stremio, _) = host_playing(open);
    (host, stremio)
}

fn host_playing(open: &str) -> (Host, Arc<FixtureStremio>, Arc<FixturePlayer>) {
    let store = InMemoryStore::new();
    let secrets = InMemorySecretStore::new();
    secrets
        .write(CredentialKind::StremioAuthKey, "fixture-main-key")
        .unwrap();
    secrets
        .write(
            CredentialKind::ProfileAuthKey(id(EXTRA)),
            "fixture-extra-key",
        )
        .unwrap();
    let account =
        FixtureStremio::new().with_account("ada@example.org", "secret", "fixture-main-key");
    let stremio = Arc::new(account.holding(vec![serde_json::json!({
        "_id": "tt9000001", "name": "Theirs", "type": "movie", "removed": false,
        "temp": false, "_mtime": "2020-01-01T00:00:00.000Z",
        "state": {"timeOffset": 0, "duration": 0}
    })]));
    let player = Arc::new(FixturePlayer::new());
    let mut host = Host::new(
        Arc::new(store),
        Arc::new(FixtureFetcher::new().serving(ADDON, MANIFEST).serving(
            "https://added.example.org/meta/movie/tt9000001.json",
            r#"{"meta":{"id":"tt9000001","type":"movie","name":"Theirs"}}"#,
        )),
        Arc::new(secrets),
        Arc::new(FixtureProvider::new().offering("org.example.added", Vec::new())),
        player.clone(),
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
    (host, stremio, player)
}

fn read_again(host: &mut Host, list: &[&str]) -> bool {
    host.keep_list(Owned {
        main: id(MAIN),
        profile: id(MAIN),
        list: Some(list.iter().map(|raw| profile(raw)).collect()),
        picture: None,
    })
}

fn playing() -> &'static str {
    r#"{"type":"play_stream",
            "video":{"type":"movie","id":"tt9000009"},"addon":"org.example.added",
            "title":{"addon":null,"id":"tt9000009","type":"movie","name":"A Film","poster":null},
            "stream":{"name":null,"description":null,"filename":null,"bingeGroup":null,
            "playback":{"kind":"direct","url":"https://stream.example.org/x.mkv"}}}"#
}

fn play(host: &mut Host) {
    host.dispatch(
        Action::parse(&format!(
            r#"{{"version":{ACTION_VERSION},"action":{}}}"#,
            playing()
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
    let answered = view.ask(action(r#"{"type":"library"}"#), None);

    assert!(stremio.calls().contains(&"library_meta".to_owned()));
    assert_eq!(answered.unwrap_err(), ActionError::ProfileChanged);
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
    let fetched = host.plan_add_addon(url).expect("planned").fetch();

    host.close().unwrap();

    assert!(host.finish_add_addon(fetched).is_err());
    assert!(host.state.addons().is_empty());
    assert!(host.store.read_addons().unwrap().is_empty());
}

#[test]
fn an_addon_is_not_added_where_the_right_went_as_it_was_fetched() {
    let (mut host, _) = host(EXTRA);
    let ValidatedAction::AddAddon(url) =
        action(&format!(r#"{{"type":"add_addon","url":"{ADDON}"}}"#))
    else {
        panic!("not an add");
    };
    let fetched = host.plan_add_addon(url).expect("planned").fetch();

    for profile in &mut host.profiles.list {
        profile.can_manage_addons = profile.main;
    }

    assert_eq!(
        host.finish_add_addon(fetched).unwrap_err(),
        ActionError::AddonsNotAllowed
    );
    assert!(host.state.addons().is_empty());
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

fn act(host: &mut Host, body: &str) {
    host.dispatch(
        Action::parse(&format!(
            r#"{{"version":{ACTION_VERSION},"action":{body}}}"#
        ))
        .unwrap(),
    )
    .unwrap();
}

#[test]
fn a_read_that_names_nobody_or_not_main_changes_nothing() {
    for read in [&[][..], &[EXTRA][..]] {
        let (mut host, _) = host(EXTRA);

        assert!(!read_again(&mut host, read));

        let held: Vec<_> = host.profiles.list.iter().map(|held| held.id).collect();
        assert_eq!(held, [MAIN, EXTRA, THIRD].map(id));
        assert_eq!(host.profiles.open, Some(id(EXTRA)));
    }
}

#[test]
fn a_sign_in_by_code_asked_for_is_still_waited_for_after_closing() {
    let (mut host, _) = host(EXTRA);
    act(&mut host, r#"{"type":"start_stremio_code"}"#);

    assert!(read_again(&mut host, &[MAIN, THIRD]));
    host.sample();

    assert!(host.code_wait.is_some());
    assert_eq!(host.code_epoch, host.account_epoch);
}

#[test]
fn what_the_profile_left_synced_is_not_the_next_ones_to_show() {
    let (mut host, _) = host(EXTRA);
    act(
        &mut host,
        &format!(r#"{{"type":"set_addon_sync","enabled":true,"profile":"{EXTRA}"}}"#),
    );
    host.sync();
    let before = host.snapshot().addon_sync;
    assert!(before.failure.is_some() || before.last_synced.is_some() || before.choice_owed);

    assert!(read_again(&mut host, &[MAIN]));

    let after = host.snapshot().addon_sync;
    assert_eq!(after.failure, None);
    assert_eq!(after.last_synced, None);
    assert!(!after.choice_owed);
}

#[test]
fn closing_takes_the_profiles_languages_out_of_the_player() {
    let (mut host, _, player) = host_playing(EXTRA);
    act(
        &mut host,
        r#"{"type":"set_subtitle_languages","languages":["pt"]}"#,
    );
    player.forget();

    host.close().unwrap();

    let told = player.tellings();
    assert!(
        told.iter().any(|telling| matches!(
            telling,
            Telling::SubtitleLanguages(languages) if languages.is_empty()
        )),
        "{told:?}"
    );
}

#[test]
fn closed_the_host_holds_no_addon_and_no_watch_progress_and_all_are_anothers() {
    let (mut host, _) = host(EXTRA);
    act(
        &mut host,
        &format!(r#"{{"type":"add_addon","url":"{ADDON}"}}"#),
    );
    play(&mut host);
    act(&mut host, r#"{"type":"stop_playback"}"#);

    host.close().unwrap();

    assert!(host.state.addons().is_empty());
    assert!(host.state.watch().is_empty());
    assert!(host
        .others_watch
        .iter()
        .any(|one| one.video.id == "tt9000009"));
}

#[test]
fn started_closed_the_local_places_watch_progress_is_anothers_too() {
    let (mut seeded, _) = host(EXTRA);
    play(&mut seeded);
    act(&mut seeded, r#"{"type":"stop_playback"}"#);
    let entry = seeded.state.watch()[0].clone();
    let store = InMemoryStore::new();
    store.write_watch_progress(&entry).unwrap();
    store
        .write_profiles(&ProfileRecord {
            account: Some(MAIN.to_owned()),
            owner_known: true,
            list: [MAIN, EXTRA].map(profile).into(),
            open: Some(id(MAIN)),
            ..ProfileRecord::default()
        })
        .unwrap();

    let closed = Host::new(
        Arc::new(store),
        Arc::new(FixtureFetcher::new()),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .unwrap();

    assert_eq!(closed.others_watch.len(), 1);
}

#[test]
fn closing_forgets_the_pages_the_addons_answered() {
    let (mut host, _) = host(MAIN);
    let page = "https://added.example.org/catalog/movie/top.json";
    let card: MetaPreview = serde_json::from_value(serde_json::json!({
        "id": "tt9000001", "type": "movie", "name": "Theirs",
        "poster": null, "posterShape": null, "background": null, "genres": [],
    }))
    .unwrap();
    host.shared
        .catalog()
        .keep(page, 1, vec![card], CacheHints::default());
    let found = |host: &Host| host.shared.catalog().find_preview("movie", "tt9000001");
    assert!(found(&host).is_some());

    host.close().unwrap();

    assert!(found(&host).is_none());
}

#[test]
fn streams_found_after_closing_are_told_to_nobody() {
    let (mut host, _) = host(MAIN);
    let view = host.view_holding(vec![added()], host.profiles.open);
    let told = Arc::new(FixtureRevisions::new());
    host.close().unwrap();

    let asked = action(r#"{"type":"find_streams","video":{"type":"movie","id":"tt9000001"}}"#);
    let sink: Arc<dyn RevisionSink> = told.clone();
    assert!(view.ask(asked, Some(&sink)).is_err());

    assert!(told.revised().is_empty());
}

#[test]
fn a_title_read_again_after_closing_revises_nobody() {
    for closes in [false, true] {
        let (mut host, _) = host(MAIN);
        let view = host.view_holding(vec![added()], host.profiles.open);
        let told = Arc::new(FixtureRevisions::new());
        let asked = TitleRef {
            r#type: "movie".to_owned(),
            id: "tt9000001".to_owned(),
        };
        let job = Job {
            key: TitleKey::Addon {
                addon: added().id().clone(),
                id: asked.id.clone(),
            },
            answered: None,
            work: Work::Addon {
                addon: added().id().clone(),
                asked,
            },
            askers: vec![told.clone()],
        };
        if closes {
            host.close().unwrap();
        }

        view.drain(vec![job]);

        assert_eq!(told.revised().is_empty(), closes);
    }
}

#[test]
fn what_a_tick_found_after_the_half_hour_is_not_played() {
    let (mut host, _, player) = host_playing(MAIN);
    let clock = Arc::new(FixtureClock::new().on_tv());
    host.clock = clock.clone();
    let Planned::Resolve(job) = host.plan(action(playing())).unwrap() else {
        panic!("a play is resolved");
    };
    host.left_screen();
    clock.tick(30 * 60_000);

    let told = host.finish_on_the_clock(job.resolve());

    assert!(told.is_none());
    assert_eq!(host.profiles.open, None);
    assert!(player.opened().is_empty());
}
