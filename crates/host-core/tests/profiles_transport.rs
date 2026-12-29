//! The keys and the calls Account profiles need (#592), over the Stremio fake.

use host_core::{
    CredentialKind, FixtureProfile, FixtureStremio, InMemorySecretStore, Pin, ProfileAuthError,
    ProfileId, SecretStore, StremioApi, SyncError,
};
use serde_json::json;

const MAIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
const LOCKED: &str = "bbbbbbbbbbbbbbbbbbbbbbbb";
const OPEN: &str = "cccccccccccccccccccccccc";
const PIN: &str = "7391";
const KEY: &str = "fixture-main-key";

fn id(raw: &str) -> ProfileId {
    ProfileId::parse(raw).expect("a profile id")
}

fn account() -> FixtureStremio {
    FixtureStremio::new()
        .with_account("ada@example.org", "secret", KEY)
        .with_profiles(vec![
            FixtureProfile::new(MAIN).named("Ada"),
            FixtureProfile::new(LOCKED).named("Bea").pin(PIN),
            FixtureProfile::new(OPEN).named("Cid").read_only(),
        ])
}

fn enter(fake: &FixtureStremio, profile: &str, pin: Option<&str>) -> String {
    fake.authenticate_profile(KEY, id(profile), pin.map(Pin::new).as_ref())
        .expect("let in")
        .auth_key
}

fn item(name: &str) -> serde_json::Value {
    json!({"_id": name, "_mtime": "2026-01-01T00:00:00.000Z"})
}

#[test]
fn a_profiles_key_is_kept_beside_the_main_one_and_goes_alone() {
    let store = InMemorySecretStore::new();
    let main = CredentialKind::StremioAuthKey;
    let locked = CredentialKind::ProfileAuthKey(id(LOCKED));
    let open = CredentialKind::ProfileAuthKey(id(OPEN));
    for (kind, value) in [(main, "one"), (locked, "two"), (open, "three")] {
        store.write(kind, value).expect("kept");
    }

    store.remove(locked).expect("removed");

    assert_eq!(store.read(main), Ok(Some("one".to_owned())));
    assert_eq!(store.read(locked), Ok(None));
    assert_eq!(store.read(open), Ok(Some("three".to_owned())));
}

#[test]
fn the_ids_keys_are_filed_under() {
    // An install already holds its key under this one.
    assert_eq!(CredentialKind::StremioAuthKey.id(), "stremio-auth-key");
    assert_eq!(CredentialKind::TmdbKey.id(), "tmdb-key");
    assert_eq!(
        CredentialKind::ProfileAuthKey(id(LOCKED)).id(),
        format!("stremio-profile-key-{LOCKED}")
    );
}

#[test]
fn the_list_says_who_is_main_and_whose_key_asked() {
    let fake = account();

    let list = fake.profiles(KEY).expect("a list");
    assert_eq!((list.main, list.key_of), (id(MAIN), id(MAIN)));
    assert!(!list.asked_by_additional_profile());
    let asks: Vec<bool> = list.profiles.iter().map(|p| p.asks_pin()).collect();
    assert_eq!(asks, [false, true, false]);
    assert_eq!(list.profiles[2].can_manage_addons, Some(false));

    let extra = enter(&fake, OPEN, None);
    let list = fake.profiles(&extra).expect("a list");
    assert_eq!((list.main, list.key_of), (id(MAIN), id(OPEN)));
    assert!(list.asked_by_additional_profile());
}

#[test]
fn a_profile_that_does_not_say_whether_it_has_a_pin_asks_for_one() {
    let fake = FixtureStremio::new()
        .with_account("ada@example.org", "secret", KEY)
        .with_profiles(vec![FixtureProfile::unsaid(MAIN)]);

    let profile = fake.profiles(KEY).expect("a list").profiles.remove(0);

    assert_eq!(profile.has_pin, None);
    assert!(profile.asks_pin());
}

#[test]
fn a_profile_is_entered_with_its_pin_and_each_time_gets_a_new_key() {
    let fake = account();

    let first = fake
        .authenticate_profile(KEY, id(LOCKED), Some(&Pin::new(PIN)))
        .expect("let in");
    let second = enter(&fake, LOCKED, Some(PIN));

    assert_eq!(first.user.id, LOCKED);
    assert!(first.user.additional_profile);
    assert_ne!(first.auth_key, second);
    assert!(
        fake.user(&first.auth_key).is_ok(),
        "the old key still works"
    );
    for pin in [None, Some(Pin::new("0000"))] {
        assert_eq!(
            fake.authenticate_profile(KEY, id(LOCKED), pin.as_ref()),
            Err(ProfileAuthError::Refused)
        );
    }
}

#[test]
fn a_profile_that_may_not_manage_addons_says_so() {
    let fake = account();

    let session = fake
        .authenticate_profile(KEY, id(OPEN), None)
        .expect("let in");

    assert!(!session.user.can_manage_addons);
    assert!(fake.user(KEY).expect("main").can_manage_addons);
}

#[test]
fn each_profile_has_its_own_library_and_addons() {
    let fake = account().holding(vec![item("tt1")]);
    fake.holding_for(id(OPEN), vec![item("tt2")])
        .holding_addons_for(id(OPEN), vec![json!({"n": 2})]);
    let extra = enter(&fake, OPEN, None);

    assert_eq!(fake.library(KEY, None), Ok(vec![item("tt1")]));
    assert_eq!(fake.library(&extra, None), Ok(vec![item("tt2")]));
    assert_eq!(fake.addon_collection(KEY), Ok(vec![]));
    assert_eq!(fake.addon_collection(&extra), Ok(vec![json!({"n": 2})]));

    fake.put_library(&extra, &[item("tt3")]).expect("written");
    fake.set_addon_collection(&extra, &[]).expect("written");

    assert_eq!(fake.stored(), vec![item("tt1")]);
    assert_eq!(fake.stored_of(id(OPEN)), vec![item("tt2"), item("tt3")]);
    assert!(fake.stored_addons_of(id(OPEN)).is_empty());
}

#[test]
fn an_extras_key_cannot_enter_any_profile() {
    let fake = account();
    let extra = enter(&fake, OPEN, None);

    for profile in [MAIN, OPEN] {
        assert_eq!(
            fake.authenticate_profile(&extra, id(profile), None),
            Err(ProfileAuthError::Refused)
        );
    }
}

#[test]
fn a_dead_main_key_is_refused_while_a_profiles_key_still_works() {
    let fake = account();
    let extra = enter(&fake, OPEN, None);

    fake.killing_main_key();

    assert!(matches!(fake.profiles(KEY), Err(SyncError::Refused { .. })));
    assert_eq!(
        fake.authenticate_profile(KEY, id(OPEN), None),
        Err(ProfileAuthError::Refused)
    );
    assert!(fake.library(&extra, None).is_ok());

    fake.revoking_keys_of(id(OPEN));
    assert!(matches!(
        fake.library(&extra, None),
        Err(SyncError::Refused { .. })
    ));
}

#[test]
fn offline_is_unreachable_and_not_a_refusal() {
    let fake = account();

    fake.offline(true);
    assert!(matches!(
        fake.profiles(KEY),
        Err(SyncError::Unreachable { .. })
    ));
    assert_eq!(
        fake.authenticate_profile(KEY, id(OPEN), None),
        Err(ProfileAuthError::Unreachable)
    );
    assert!(matches!(
        fake.library(KEY, None),
        Err(SyncError::Unreachable { .. })
    ));
    assert!(matches!(
        fake.login("ada@example.org", "secret"),
        Err(SyncError::Unreachable { .. })
    ));

    fake.offline(false);
    assert!(fake.profiles(KEY).is_ok());
}

#[test]
fn the_list_can_change_between_two_reads() {
    let fake = account();
    assert_eq!(fake.profiles(KEY).expect("a list").profiles.len(), 3);

    fake.set_profiles(vec![
        FixtureProfile::new(MAIN),
        FixtureProfile::new(OPEN).pin(PIN),
    ]);

    let list = fake.profiles(KEY).expect("a list");
    assert_eq!(list.profiles.len(), 2);
    assert!(list.profiles[1].asks_pin());
    assert_eq!(
        fake.authenticate_profile(KEY, id(LOCKED), Some(&Pin::new(PIN))),
        Err(ProfileAuthError::Refused)
    );
}

#[test]
fn no_pin_key_or_name_shows_in_debug_or_errors() {
    let fake = account();
    let session = fake
        .authenticate_profile(KEY, id(LOCKED), Some(&Pin::new(PIN)))
        .expect("let in");
    let store = InMemorySecretStore::new();
    let kind = CredentialKind::ProfileAuthKey(id(LOCKED));
    store.failing();
    let unkept = store.write(kind, &session.auth_key).expect_err("failing");

    let said = format!(
        "{:?} {session:?} {fake:?} {:?} {unkept:?} {unkept} {kind:?} {:?} {}",
        Pin::new(PIN),
        fake.profiles(KEY),
        ProfileAuthError::Refused,
        ProfileAuthError::Refused,
    );

    for secret in [PIN, KEY, session.auth_key.as_str(), "Bea", "secret\""] {
        assert!(!said.contains(secret), "{secret} in {said}");
    }
}

/// A Stremio that implements nothing about profiles, as the existing fakes do.
struct Plain;

impl StremioApi for Plain {
    fn login(&self, _: &str, _: &str) -> Result<String, SyncError> {
        unimplemented!()
    }
    fn library(&self, _: &str, _: Option<&[String]>) -> Result<Vec<serde_json::Value>, SyncError> {
        unimplemented!()
    }
    fn library_meta(&self, _: &str) -> Result<Vec<host_core::LibraryMeta>, SyncError> {
        unimplemented!()
    }
    fn put_library(&self, _: &str, _: &[serde_json::Value]) -> Result<(), SyncError> {
        unimplemented!()
    }
    fn create_code(&self) -> Result<host_core::SignInCode, SyncError> {
        unimplemented!()
    }
    fn read_code(&self, _: &str) -> Result<host_core::CodeRead, SyncError> {
        unimplemented!()
    }
    fn user(&self, _: &str) -> Result<host_core::AccountUser, SyncError> {
        unimplemented!()
    }
    fn addon_collection(&self, _: &str) -> Result<Vec<serde_json::Value>, SyncError> {
        unimplemented!()
    }
    fn set_addon_collection(&self, _: &str, _: &[serde_json::Value]) -> Result<(), SyncError> {
        unimplemented!()
    }
}

#[test]
fn a_stremio_that_knows_no_profiles_refuses_them() {
    assert!(matches!(
        Plain.profiles(KEY),
        Err(SyncError::Refused { .. })
    ));
    assert_eq!(
        Plain.authenticate_profile(KEY, id(MAIN), None),
        Err(ProfileAuthError::Refused)
    );
}
