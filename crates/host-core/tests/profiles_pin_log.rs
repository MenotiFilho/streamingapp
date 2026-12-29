//! A PIN is written nowhere (#596). Alone in its binary: `tracing` caches what
//! a callsite is worth across threads, so a neighbour's run without a
//! subscriber can silence the lines this one reads.

use std::sync::{Arc, Mutex};

use host_core::{
    AccountProfile, Action, CredentialKind, FixtureClock, FixtureFetcher, FixturePlayer,
    FixtureProfile, FixtureProvider, FixtureStremio, Host, HostDoor, InMemoryAccountCopies,
    InMemorySecretStore, InMemoryStore, ProfileId, ProfileRecord, SecretStore, Store,
    ACTION_VERSION,
};
use serde_json::{json, Value};

const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const LOCKED: &str = "cccccccccccccccccccccccc";
const MAIN_KEY: &str = "fixture-main-key";
const PIN: &str = "7391";
const WRONG: &str = "8264";

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

fn action(body: Value) -> Action {
    Action::parse(&json!({ "version": ACTION_VERSION, "action": body }).to_string())
        .expect("an Action")
}

fn record() -> ProfileRecord {
    let listed = |raw: &str, has_pin| AccountProfile {
        id: id(raw),
        name: "Invented".to_owned(),
        has_pin,
        can_manage_addons: true,
        main: raw == MAIN,
        picture: None,
    };
    ProfileRecord {
        account: Some(MAIN.to_owned()),
        owner_known: true,
        local_adopted: true,
        list: vec![listed(MAIN, false), listed(LOCKED, true)],
        open: Some(id(MAIN)),
        used_here: [id(MAIN)].into(),
        ..ProfileRecord::default()
    }
}

/// Every line logged, fields and all.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<String>>);

struct Fields<'a>(&'a mut String);

impl tracing::field::Visit for Fields<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push_str(&format!(" {}={value:?}", field.name()));
    }
}

impl tracing::Subscriber for Log {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = self.0.lock().unwrap();
        event.record(&mut Fields(&mut line));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[test]
fn a_pin_is_in_no_log_snapshot_store_secret_or_debug() {
    let log = Log::default();
    let _logging = tracing::subscriber::set_default(log.clone());
    let store = Arc::new(InMemoryStore::new());
    store.write_profiles(&record()).unwrap();
    let secrets = Arc::new(InMemorySecretStore::new());
    secrets
        .write(CredentialKind::StremioAuthKey, MAIN_KEY)
        .unwrap();
    let stremio = FixtureStremio::new()
        .with_account("ada@example.org", "secret", MAIN_KEY)
        .with_profiles(vec![
            FixtureProfile::new(MAIN),
            FixtureProfile::new(LOCKED).pin(PIN),
        ]);
    let host = Host::new(
        store.clone(),
        Arc::new(FixtureFetcher::new()),
        secrets.clone(),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host starts")
    .with_stremio(Arc::new(stremio))
    .with_account_copies(Arc::new(InMemoryAccountCopies::new()));
    let door = HostDoor::new(host);
    let mut said = String::new();

    for pin in [WRONG, PIN] {
        let taken = action(json!({ "type": "choose_profile", "profile": LOCKED, "pin": pin }));
        said.push_str(&format!("{taken:?}"));
        said.push_str(&format!("{:?}", taken.clone().validate()));
        match door.dispatch(taken) {
            Ok(response) => {
                said.push_str(&serde_json::to_string(&response.snapshots).unwrap());
                said.push_str(&format!("{response:?}"));
            }
            Err(error) => said.push_str(&format!("{error:?} {error}")),
        }
    }
    let record = store.read_profiles().unwrap();
    assert_eq!(record.open, Some(id(LOCKED)));
    said.push_str(&serde_json::to_string(&record).unwrap());
    for slot in [
        CredentialKind::StremioAuthKey,
        CredentialKind::ProfileAuthKey(id(LOCKED)),
    ] {
        said.push_str(&secrets.read(slot).unwrap().expect("a key"));
    }
    said.push_str(&log.0.lock().unwrap());

    assert!(log.0.lock().unwrap().contains("choose_profile"));
    for pin in [PIN, WRONG] {
        assert!(!said.contains(pin), "{said}");
    }
}
