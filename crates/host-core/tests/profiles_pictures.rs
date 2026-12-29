//! Each profile's picture reaches the clients as an address (ADR-0063 §2).

use std::sync::Arc;

use host_core::{
    Action, CredentialKind, FixtureClock, FixtureFetcher, FixturePlayer, FixtureProfile,
    FixtureProvider, FixtureStremio, Host, InMemorySecretStore, InMemoryStore, ProfileId,
    ProfileRecord, SecretStore, Store, ACTION_VERSION,
};
use serde_json::{json, Value};

const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const EXTRA: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const MAIN_KEY: &str = "fixture-main-key";
const OWN: &str = "https://pictures.example.org/account.png";
const SECOND: &str = "https://pictures.example.org/two.png";

fn world(main: FixtureProfile, account: Option<&str>) -> (Host, Arc<InMemoryStore>) {
    let store = Arc::new(InMemoryStore::new());
    // As a build before pictures wrote it.
    let record: ProfileRecord = serde_json::from_value(json!({
        "account": MAIN, "owner_known": true, "local_adopted": true, "open": MAIN,
        "list": [
            { "id": MAIN, "name": "Ada", "has_pin": false, "can_manage_addons": true, "main": true },
            { "id": EXTRA, "name": "Grace", "has_pin": false, "can_manage_addons": true, "main": false },
        ],
    }))
    .expect("an older record opens");
    store.write_profiles(&record).unwrap();
    let secrets = Arc::new(InMemorySecretStore::new());
    secrets
        .write(CredentialKind::StremioAuthKey, MAIN_KEY)
        .unwrap();
    let stremio = FixtureStremio::new()
        .with_account("ada@example.org", "secret", MAIN_KEY)
        .with_profiles(vec![main, FixtureProfile::new(EXTRA).pictured(SECOND)]);
    stremio.as_user(MAIN);
    stremio.describing_user(None, account, None, false);
    let host = Host::new(
        store.clone(),
        Arc::new(FixtureFetcher::new()),
        secrets,
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host starts")
    .with_stremio(Arc::new(stremio));
    (host, store)
}

fn take(host: &mut Host, body: Value) {
    let action = Action::parse(&json!({ "version": ACTION_VERSION, "action": body }).to_string());
    host.dispatch(action.expect("an Action")).expect("taken");
}

fn pictures(host: &Host) -> Vec<Option<String>> {
    let profiles = host.snapshot().profiles;
    profiles.into_iter().map(|one| one.picture).collect()
}

fn said(one: &str) -> Option<String> {
    Some(one.to_owned())
}

#[test]
fn a_list_stored_without_pictures_gets_them_at_the_next_read() {
    let (mut host, store) = world(FixtureProfile::new(MAIN).pictured(OWN), None);
    assert_eq!(pictures(&host), [None, None]);

    take(&mut host, json!({ "type": "profiles_opened" }));

    assert_eq!(pictures(&host), [said(OWN), said(SECOND)]);
    let kept = store.read_profiles().unwrap();
    assert_eq!(kept.list[1].picture, said(SECOND));
}

#[test]
fn a_main_profile_with_none_shows_the_accounts_only_where_it_is_https() {
    for (address, shown) in [
        (OWN, said(OWN)),
        ("http://pictures.example.org/account.png", None),
    ] {
        let (mut host, _) = world(FixtureProfile::new(MAIN), Some(address));

        take(&mut host, json!({ "type": "profiles_opened" }));

        assert_eq!(pictures(&host)[0], shown, "{address}");
    }
}

#[test]
fn a_read_by_another_profiles_key_keeps_mains_picture() {
    let (mut host, _) = world(FixtureProfile::new(MAIN), Some(OWN));
    take(&mut host, json!({ "type": "profiles_opened" }));
    take(
        &mut host,
        json!({ "type": "choose_profile", "profile": EXTRA }),
    );

    take(&mut host, json!({ "type": "profiles_opened" }));

    assert_eq!(host.snapshot().open_profile, ProfileId::parse(EXTRA));
    assert_eq!(pictures(&host)[0], said(OWN));
}

#[test]
fn a_main_profile_the_list_does_not_name_shows_the_accounts() {
    let store = Arc::new(InMemoryStore::new());
    store
        .write_profiles(&ProfileRecord {
            account: Some(MAIN.to_owned()),
            ..ProfileRecord::default()
        })
        .unwrap();
    let secrets = Arc::new(InMemorySecretStore::new());
    let stremio = FixtureStremio::new()
        .with_account("ada@example.org", "secret", MAIN_KEY)
        .with_profiles(vec![FixtureProfile::new(EXTRA)]);
    stremio.as_user(MAIN);
    stremio.describing_user(None, Some(OWN), None, false);
    let mut host = Host::new(
        store,
        Arc::new(FixtureFetcher::new()),
        secrets,
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host starts")
    .with_stremio(Arc::new(stremio));

    take(
        &mut host,
        json!({ "type": "sign_in_stremio", "email": "ada@example.org", "password": "secret" }),
    );

    assert_eq!(pictures(&host)[0], said(OWN));
}
