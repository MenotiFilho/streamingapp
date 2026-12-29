//! A write belongs to the profile it was asked under, whoever is in use when
//! it runs (#593). Changing who is in use is #596's; here it is done by hand.

use std::sync::Arc;

use serde_json::{json, Value};

use super::library_write::{self, Wish};
use super::{addon_sync, Host};
use crate::action::Action;
use crate::pairing::PairingCode;
use crate::profile::{ProfileId, ProfileRecord};
use crate::progress::{TitleCard, TitleStub, WatchProgress};
use crate::request::VideoRef;
use crate::secret::{CredentialKind, InMemorySecretStore, SecretStore};
use crate::state::State;
use crate::store::{InMemoryStore, Store};
use crate::stremio::{FixtureProfile, FixtureStremio, StremioApi};
use crate::sync::RemoteItem;
use crate::{FixtureClock, FixtureFetcher, FixturePlayer, FixtureProvider, ACTION_VERSION};

const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const EXTRA: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const MAIN_KEY: &str = "fixture-main-key";
const FILM: &str = "tt0000009";

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

struct Fixture {
    host: Host,
    store: Arc<InMemoryStore>,
    stremio: Arc<FixtureStremio>,
    secrets: Arc<InMemorySecretStore>,
    extra_key: String,
    seen: usize,
}

/// A Host with the extra profile in use and a film watched in it.
fn fixture() -> Fixture {
    let stremio = Arc::new(
        FixtureStremio::new()
            .with_account("ada@example.org", "secret", MAIN_KEY)
            .with_profiles(vec![FixtureProfile::new(MAIN), FixtureProfile::new(EXTRA)]),
    );
    let secrets = Arc::new(InMemorySecretStore::new());
    let extra_key = stremio
        .authenticate_profile(MAIN_KEY, id(EXTRA), None)
        .expect("entering the extra profile")
        .auth_key;
    secrets
        .write(CredentialKind::StremioAuthKey, MAIN_KEY)
        .unwrap();
    secrets
        .write(CredentialKind::ProfileAuthKey(id(EXTRA)), &extra_key)
        .unwrap();
    let store = Arc::new(InMemoryStore::new());
    store
        .write_profiles(&ProfileRecord {
            account: Some(MAIN.to_owned()),
            open: Some(id(EXTRA)),
            ..ProfileRecord::default()
        })
        .unwrap();
    store
        .for_profile(&id(EXTRA))
        .write_watch_progress(&watched(600.0, 1_000))
        .unwrap();
    let seen = stremio.keys_seen().len();
    let host = Host::new(
        store.clone(),
        Arc::new(FixtureFetcher::new()),
        secrets.clone(),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new().at(2_000)),
    )
    .expect("a Host starts")
    .with_stremio(stremio.clone());
    Fixture {
        host,
        store,
        stremio,
        secrets,
        extra_key,
        seen,
    }
}

fn watched(position: f64, at: i64) -> WatchProgress {
    let stub = TitleStub::parse(&TitleCard {
        addon: None,
        id: FILM.to_owned(),
        r#type: "movie".to_owned(),
        name: "A Film".to_owned(),
        poster: None,
        background: None,
        logo: None,
    })
    .unwrap();
    let video = VideoRef::parse("movie", FILM).unwrap();
    let mut entry = WatchProgress::starting(video, stub, Some(position), at);
    entry.duration = Some(3600.0);
    entry
}

impl Fixture {
    /// Put another profile in use, as a switch will.
    fn use_profile(&mut self, profile: ProfileId) {
        let host = &mut self.host;
        let store = host.store.for_profile(&profile);
        host.state = State::holding(
            store.read_preferences().unwrap(),
            store.read_addons().unwrap(),
            host.state.protection(),
            store.read_watch_progress().unwrap(),
            Vec::new(),
            PairingCode::generate(),
        );
        host.store = store;
        host.profiles.open = Some(profile);
    }

    fn sent(&self) -> Vec<String> {
        self.stremio.keys_seen().split_off(self.seen)
    }

    fn pushed_by_the_extra(&self) {
        let theirs = self.stremio.stored_of(id(EXTRA));
        assert!(theirs.iter().any(|item| item["_id"] == FILM));
        assert!(self.stremio.stored().is_empty(), "main's Library moved");
        assert!(self.sent().iter().all(|key| *key == self.extra_key));
    }

    fn sign_out(&mut self) {
        let action = json!({ "version": ACTION_VERSION,
                             "action": { "type": "sign_out_stremio" } });
        self.host
            .dispatch(Action::parse(&action.to_string()).unwrap())
            .expect("signing out");
    }
}

fn account_item(offset_ms: i64) -> Value {
    json!({"_id": FILM, "name": "A Film", "type": "movie", "removed": false, "temp": false,
           "_mtime": "2020-01-01T00:00:00.000Z",
           "state": {"video_id": FILM, "timeOffset": offset_ms, "duration": 3_600_000,
                     "timesWatched": 1, "flaggedWatched": 1}})
}

#[test]
fn a_queued_push_uses_its_profiles_key_and_rows_whoever_is_in_use() {
    let mut f = fixture();
    f.stremio.holding_for(id(EXTRA), vec![account_item(60_000)]);
    f.host.queue_push("movie", FILM);
    f.use_profile(id(MAIN));

    assert!(f.host.sync().is_none(), "nothing a client sees moved");

    f.pushed_by_the_extra();
    let theirs = f.store.for_profile(&id(EXTRA)).read_watch_progress();
    assert!(theirs.unwrap()[0].watched, "the account's mark came in");
    assert!(f.host.state.watch().is_empty());
    let mains = f.store.for_profile(&id(MAIN)).read_watch_progress();
    assert!(mains.unwrap().is_empty());
}

#[test]
fn leaving_sends_another_profiles_push_when_the_one_in_use_has_no_key() {
    let mut f = fixture();
    f.host.queue_push("movie", FILM);
    f.use_profile(id(MAIN));
    f.secrets.remove(CredentialKind::StremioAuthKey).unwrap();

    assert!(f.host.shutdown());

    f.pushed_by_the_extra();
}

#[test]
fn a_change_of_the_signed_in_key_keeps_a_push_that_has_its_own() {
    let mut f = fixture();
    f.host.queue_push("movie", FILM);
    f.use_profile(id(MAIN));

    f.sign_out();
    f.host.sync();

    f.pushed_by_the_extra();
}

#[test]
fn a_change_of_the_signed_in_key_drops_the_push_that_used_it() {
    let mut f = fixture();
    f.use_profile(id(MAIN));
    f.store
        .for_profile(&id(MAIN))
        .write_watch_progress(&watched(600.0, 1_000))
        .unwrap();
    f.use_profile(id(MAIN));
    f.host.queue_push("movie", FILM);

    f.sign_out();
    f.secrets
        .write(CredentialKind::StremioAuthKey, MAIN_KEY)
        .unwrap();
    f.host.sync();

    assert_eq!(f.sent(), Vec::<String>::new());
}

#[test]
fn a_push_queued_for_another_account_is_not_sent() {
    let mut f = fixture();
    f.host.queue_push("movie", FILM);
    f.host.profiles.account = Some("cccccccccccccccccccccccc".to_owned());

    f.host.sync();

    assert_eq!(f.sent(), Vec::<String>::new());
}

#[test]
fn a_save_under_way_is_made_for_the_profile_that_asked() {
    let mut f = fixture();
    let job = f
        .host
        .plan_library(Wish::Save(watched(0.0, 0).title))
        .unwrap_or_else(|_| panic!("planned"));
    f.use_profile(id(MAIN));
    f.host.account_epoch += 1;

    library_write::run(&mut f.host, job).expect("made");

    f.pushed_by_the_extra();
    let theirs = f.stremio.stored_of(id(EXTRA));
    assert_eq!(theirs[0]["state"]["timeOffset"], 600_000);
}

#[test]
fn a_pull_for_a_profile_no_longer_in_use_merges_nothing() {
    let mut f = fixture();
    let epoch = f.host.account_epoch;
    let start = f.host.begin_sync(epoch).expect("begun");
    f.use_profile(id(MAIN));
    let parsed = [RemoteItem::parse(account_item(60_000)).unwrap()];

    let moved = f
        .host
        .commit_pull(epoch, &start, &[], &parsed, &Default::default());

    assert!(!moved);
    assert!(f.host.state.watch().is_empty());
}

#[test]
fn an_addon_sync_for_a_profile_no_longer_in_use_is_dropped() {
    let mut f = fixture();
    let mut preferences = f.store.for_profile(&id(EXTRA)).read_preferences().unwrap();
    preferences.set_addon_sync(true);
    f.store
        .for_profile(&id(EXTRA))
        .write_preferences(&preferences)
        .unwrap();
    f.store
        .for_profile(&id(MAIN))
        .write_preferences(&preferences)
        .unwrap();
    f.use_profile(id(EXTRA));
    f.host.queue_addon_sync();
    let job = f.host.take_addon_sync().expect("a job");
    f.use_profile(id(MAIN));

    assert!(!addon_sync::run(&mut f.host, job));

    assert!(!f.stremio.calls().contains(&"addon_collection".to_owned()));
}
