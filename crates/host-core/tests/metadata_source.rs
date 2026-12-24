//! The Metadata source preference (ADR-0054), driven the way a client drives
//! it: an Action in, published Snapshots out. Nothing here reaches the network.

use std::sync::Arc;

use host_core::{
    Action, ActionError, AddonProvider, FixtureClock, FixtureFetcher, FixturePlayer, Host,
    InMemorySecretStore, InMemoryStore, SecretBackend, Snapshot, ACTION_VERSION,
};

const SOURCE_URL: &str = "https://source.example/manifest.json";
const SOURCE: &str = "org.example.source";
const OTHER_URL: &str = "https://other.example/manifest.json";
const OTHER: &str = "org.example.other";

fn manifest(id: &str, prefix: &str) -> String {
    format!(
        r#"{{"id":"{id}","name":"Example","version":"1.0.0","resources":["meta"],
            "types":["movie","series"],"idPrefixes":["{prefix}"],"catalogs":[]}}"#
    )
}

fn host_over(store: Arc<InMemoryStore>, source_prefix: &str) -> Host {
    let fetcher = Arc::new(
        FixtureFetcher::new()
            .serving(SOURCE_URL, manifest(SOURCE, source_prefix))
            .serving(OTHER_URL, manifest(OTHER, "tt")),
    );
    let provider = Arc::new(AddonProvider::new(fetcher.clone()));
    Host::new(
        store,
        fetcher,
        Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
        provider,
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host over a store starts")
}

fn send(host: &mut Host, body: &str) -> Result<Vec<Snapshot>, ActionError> {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    let action = Action::parse(&envelope).expect("the Action parses");
    host.dispatch(action).map(|response| response.snapshots)
}

fn added(host: &mut Host, url: &str) {
    send(host, &format!(r#"{{"type":"add_addon","url":"{url}"}}"#)).expect("the Addon is added");
}

fn choose(host: &mut Host, id: &str) -> Result<Vec<Snapshot>, ActionError> {
    send(
        host,
        &format!(r#"{{"type":"set_metadata_source","addon":"{id}"}}"#),
    )
}

fn set_enabled(host: &mut Host, id: &str, enabled: bool) {
    send(
        host,
        &format!(r#"{{"type":"set_addon_enabled","addon":"{id}","enabled":{enabled}}}"#),
    )
    .expect("the Addon is switched");
}

/// What a Snapshot says: the chosen Addon, the one in effect, and the choices.
fn said(snapshot: &Snapshot) -> (Option<&str>, Option<&str>, Vec<&str>) {
    let source = &snapshot.metadata_source;
    (
        source.chosen.as_ref().map(|id| id.as_str()),
        source.in_effect.as_ref().map(|id| id.as_str()),
        source.choices.iter().map(|id| id.as_str()).collect(),
    )
}

/// A Host with one Addon that can be the source and one that cannot.
fn host() -> (Host, Arc<InMemoryStore>) {
    let store = Arc::new(InMemoryStore::new());
    let mut host = host_over(store.clone(), "tmdb:");
    added(&mut host, SOURCE_URL);
    added(&mut host, OTHER_URL);
    (host, store)
}

#[test]
fn tmdb_is_the_source_until_an_eligible_addon_is_chosen() {
    let (mut host, _) = host();
    assert_eq!(said(&host.snapshot()), (None, None, vec![SOURCE]));

    let published = choose(&mut host, SOURCE).expect("an eligible Addon is accepted");

    assert_eq!(published.len(), 1);
    assert_eq!(
        said(&published[0]),
        (Some(SOURCE), Some(SOURCE), vec![SOURCE])
    );
}

#[test]
fn an_unknown_or_ineligible_addon_is_refused() {
    let (mut host, store) = host();

    assert!(matches!(
        choose(&mut host, "org.example.absent"),
        Err(ActionError::UnknownAddon { .. })
    ));
    assert!(matches!(
        choose(&mut host, OTHER),
        Err(ActionError::NotAMetadataSource { ref id }) if id == OTHER
    ));
    assert_eq!(said(&host.snapshot()), (None, None, vec![SOURCE]));
    assert!(store.persisted().metadata_source().is_none());
}

#[test]
fn choosing_null_goes_back_to_tmdb() {
    let (mut host, store) = host();
    choose(&mut host, SOURCE).expect("chosen");

    let published = send(&mut host, r#"{"type":"set_metadata_source","addon":null}"#)
        .expect("TMDB can always be chosen");

    assert_eq!(said(&published[0]), (None, None, vec![SOURCE]));
    assert!(store.persisted().metadata_source().is_none());
}

#[test]
fn the_choice_is_kept_across_a_restart() {
    let (mut host, store) = host();
    choose(&mut host, SOURCE).expect("chosen");

    let restarted = host_over(store, "tmdb:");

    assert_eq!(
        said(&restarted.snapshot()),
        (Some(SOURCE), Some(SOURCE), vec![SOURCE])
    );
}

#[test]
fn a_disabled_source_is_not_in_effect_until_it_is_enabled_again() {
    let (mut host, _) = host();
    choose(&mut host, SOURCE).expect("chosen");

    set_enabled(&mut host, SOURCE, false);
    assert_eq!(said(&host.snapshot()), (Some(SOURCE), None, vec![SOURCE]));

    set_enabled(&mut host, SOURCE, true);
    assert_eq!(
        said(&host.snapshot()),
        (Some(SOURCE), Some(SOURCE), vec![SOURCE])
    );
}

#[test]
fn a_removed_source_keeps_the_choice_until_it_is_back() {
    let (mut host, store) = host();
    choose(&mut host, SOURCE).expect("chosen");

    send(
        &mut host,
        &format!(r#"{{"type":"remove_addon","id":"{SOURCE}"}}"#),
    )
    .expect("removed");
    assert_eq!(said(&host.snapshot()), (Some(SOURCE), None, vec![]));
    assert!(store.persisted().metadata_source().is_some());

    added(&mut host, SOURCE_URL);
    assert_eq!(
        said(&host.snapshot()),
        (Some(SOURCE), Some(SOURCE), vec![SOURCE])
    );
}

#[test]
fn a_source_reconfigured_so_it_no_longer_qualifies_is_not_in_effect() {
    let (mut host, store) = host();
    choose(&mut host, SOURCE).expect("chosen");

    // The same Addon, fetched again, now answering only `tt` ids.
    let mut reconfigured = host_over(store, "tt");
    added(&mut reconfigured, SOURCE_URL);

    assert_eq!(said(&reconfigured.snapshot()), (Some(SOURCE), None, vec![]));
}
