//! The mode of a TV's Host (ADR-0056 §2): the shell says which modes it has,
//! the choice is a preference of the Host's, and a computer has none.

use std::sync::Arc;

use host_core::{
    Action, ActionError, AddonProvider, FixtureClock, FixtureFetcher, FixturePlayer, Host,
    InMemorySecretStore, InMemoryStore, Mode, ModeSnapshot, Preferences, SecretBackend, Store,
    ACTION_VERSION,
};

const BOTH: [Mode; 2] = [Mode::Full, Mode::Receiver];

fn host_over(store: Arc<InMemoryStore>, offered: &[Mode]) -> Host {
    let fetcher = Arc::new(FixtureFetcher::new());
    Host::new(
        store as Arc<dyn Store>,
        fetcher.clone(),
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::File)),
        Arc::new(AddonProvider::new(fetcher)),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host over a store starts")
    .with_modes(offered.to_vec())
}

fn host(offered: &[Mode]) -> (Host, Arc<InMemoryStore>) {
    let store = Arc::new(InMemoryStore::new());
    (host_over(store.clone(), offered), store)
}

fn choose(host: &mut Host, mode: &str) -> Result<(), ActionError> {
    let envelope =
        format!(r#"{{"version":{ACTION_VERSION},"action":{{"type":"set_mode","mode":"{mode}"}}}}"#);
    host.dispatch(Action::parse(&envelope)?).map(drop)
}

fn published(offered: &[Mode], chosen: Option<Mode>) -> Option<ModeSnapshot> {
    Some(ModeSnapshot {
        offered: offered.to_vec(),
        chosen,
    })
}

#[test]
fn a_computer_has_no_mode_and_refuses_one() {
    let (mut computer, store) = host(&[]);

    assert_eq!(computer.snapshot().mode, None);
    let refused = choose(&mut computer, "receiver").expect_err("no modes here");
    assert_eq!(refused.kind(), "invalid_mode");
    assert_eq!(store.persisted().mode(), None);
}

#[test]
fn with_one_mode_offered_it_is_the_mode_without_being_stored() {
    let (tv, store) = host(&[Mode::Receiver]);

    assert_eq!(
        tv.snapshot().mode,
        published(&[Mode::Receiver], Some(Mode::Receiver))
    );
    // Nobody chose: a build that offers two still asks.
    assert_eq!(store.persisted().mode(), None);
}

#[test]
fn with_two_offered_none_is_chosen_until_an_action_does_and_it_is_kept() {
    let (mut tv, store) = host(&BOTH);
    assert_eq!(tv.snapshot().mode, published(&BOTH, None));

    choose(&mut tv, "full").expect("an offered mode");

    assert_eq!(tv.snapshot().mode, published(&BOTH, Some(Mode::Full)));
    assert_eq!(store.persisted().mode(), Some(Mode::Full));
    let restarted = host_over(store, &BOTH);
    assert_eq!(
        restarted.snapshot().mode,
        published(&BOTH, Some(Mode::Full))
    );
}

#[test]
fn a_mode_the_shell_did_not_offer_is_refused_and_changes_nothing() {
    let (mut tv, store) = host(&[Mode::Receiver]);

    let refused = choose(&mut tv, "full").expect_err("not offered");

    assert_eq!(refused.kind(), "invalid_mode");
    assert_eq!(store.persisted().mode(), None);
    assert_eq!(
        choose(&mut tv, "cinema").expect_err("no such mode").kind(),
        "malformed"
    );
}

#[test]
fn a_stored_mode_this_build_does_not_offer_is_not_published() {
    let mut preferences = Preferences::new();
    preferences.set_mode(Some(Mode::Full));
    let store = Arc::new(InMemoryStore::holding(preferences));

    let tv = host_over(store, &[Mode::Receiver]);

    assert_eq!(
        tv.snapshot().mode,
        published(&[Mode::Receiver], Some(Mode::Receiver))
    );
}

#[test]
fn a_data_file_carries_no_mode_and_an_import_keeps_the_devices() {
    let (computer, _) = host(&[]);
    let file = computer.export_data(None).expect("a Data file").0;
    assert!(!String::from_utf8_lossy(file.as_bytes()).contains("\"mode\""));
    let (mut tv, _) = host(&BOTH);
    choose(&mut tv, "receiver").unwrap();

    let after = tv
        .import_data(file.as_bytes(), |_| Ok(()))
        .expect("the file is taken")
        .snapshot;

    assert_eq!(after.mode, published(&BOTH, Some(Mode::Receiver)));
}
