//! What Settings shows of the Stremio account (#555, ADR-0059 §4): a question
//! answers it, and nothing else carries it.

use std::sync::{Arc, Mutex};

use host_core::{
    Action, ActionError, Answer, FixtureClock, FixtureFetcher, FixturePlayer, FixtureProvider,
    FixtureStremio, Host, HostDoor, InMemorySecretStore, InMemoryStore, Response, Store,
    StremioAccount, StremioApi, ACTION_VERSION,
};
use serde_json::{json, Value};

const KEY: &str = "SECRET-AUTH-KEY";
const EMAIL: &str = "marker-mail@example.org";
const NAME: &str = "Marker Person";
const AVATAR: &str = "https://images.example.org/marker-avatar.png";

fn account() -> FixtureStremio {
    FixtureStremio::new().with_account(EMAIL, "hunter2", KEY)
}

fn host(account: Arc<FixtureStremio>) -> HostDoor {
    HostDoor::new(
        Host::new(
            Arc::new(InMemoryStore::new()) as Arc<dyn Store>,
            Arc::new(FixtureFetcher::new()),
            Arc::new(InMemorySecretStore::new()),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixtureClock::new().at(1_700_000_000_000)),
        )
        .expect("a Host starts")
        .with_stremio(account),
    )
}

fn dispatch(door: &HostDoor, body: Value) -> Result<Response, ActionError> {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    door.dispatch(Action::parse(&envelope).expect("an Action"))
}

fn sign_in(door: &HostDoor) {
    dispatch(
        door,
        json!({ "type": "sign_in_stremio", "email": EMAIL, "password": "hunter2" }),
    )
    .expect("signing in");
}

fn ask(door: &HostDoor) -> Result<Response, ActionError> {
    dispatch(door, json!({ "type": "stremio_account" }))
}

fn read(door: &HostDoor) -> StremioAccount {
    match ask(door).expect("the question").answer {
        Some(Answer::StremioAccount(account)) => account,
        other => panic!("expected the account, got {other:?}"),
    }
}

fn described(account: &FixtureStremio) {
    account.describing_user(Some(EMAIL), Some(AVATAR), Some(NAME), false);
}

#[test]
fn a_named_account_is_answered_without_its_email() {
    let account = Arc::new(account());
    described(&account);
    let door = host(account);
    sign_in(&door);

    let answer = read(&door);
    assert_eq!(answer.name.as_deref(), Some(NAME));
    assert_eq!(answer.email, None);
    assert_eq!(answer.avatar.as_deref(), Some(AVATAR));
    assert!(!answer.additional_profile);
}

#[test]
fn an_account_with_no_name_is_answered_with_its_email() {
    let account = Arc::new(account());
    account.describing_user(Some(EMAIL), None, Some("   "), true);
    let door = host(account);
    sign_in(&door);

    let answer = read(&door);
    assert_eq!(answer.name, None);
    assert_eq!(answer.email.as_deref(), Some(EMAIL));
    assert_eq!(answer.avatar, None);
    assert!(answer.additional_profile);
}

#[test]
fn only_a_short_https_address_is_an_avatar() {
    let long = format!("https://images.example.org/{}", "a".repeat(3_000));
    for refused in [
        "http://images.example.org/a.png",
        "data:image/png;base64,AAAA",
        "javascript:alert(1)",
        "//images.example.org/a.png",
        "https:// ",
        "not an address",
        long.as_str(),
    ] {
        let account = Arc::new(account());
        account.describing_user(Some(EMAIL), Some(refused), Some(NAME), false);
        let door = host(account);
        sign_in(&door);
        assert_eq!(read(&door).avatar, None, "{refused}");
    }
}

#[test]
fn a_very_long_name_is_cut() {
    let account = Arc::new(account());
    account.describing_user(Some(EMAIL), None, Some(&"é".repeat(5_000)), false);
    let door = host(account);
    sign_in(&door);

    assert_eq!(read(&door).name.unwrap().chars().count(), 200);
}

#[test]
fn signed_out_it_is_refused_like_the_library() {
    let account = Arc::new(account());
    let door = host(account.clone());

    assert_eq!(ask(&door), Err(ActionError::SyncUnavailable));
    assert!(account.calls().is_empty(), "{:?}", account.calls());
}

#[test]
fn an_expired_session_is_named_and_another_failure_says_no_more() {
    let account = Arc::new(account());
    let door = host(account.clone());
    sign_in(&door);
    account.expiring_session();

    let ActionError::Sync { detail } = ask(&door).expect_err("expired") else {
        panic!("a sync refusal");
    };
    assert!(detail.contains("Session does not exist"), "{detail}");

    let account = Arc::new(self::account());
    let door = host(account.clone());
    sign_in(&door);
    account.failing_library();

    let ActionError::Sync { detail } = ask(&door).expect_err("unreachable") else {
        panic!("a sync refusal");
    };
    assert!(!detail.contains("Session does not exist"), "{detail}");
}

#[test]
fn it_is_a_question() {
    assert!(Action::StremioAccount.is_question());
}

#[test]
fn signing_in_or_out_moves_the_account_revision_and_nothing_else_does() {
    let door = host(Arc::new(account()));
    let first = door.snapshot().account_revision;
    sign_in(&door);
    let signed_in = door.snapshot().account_revision;
    assert_ne!(signed_in, first);

    read(&door);
    dispatch(&door, json!({ "type": "set_show_cast", "show": false })).expect("a change");
    assert_eq!(door.snapshot().account_revision, signed_in);

    sign_in(&door);
    let again = door.snapshot().account_revision;
    assert_ne!(again, signed_in);

    dispatch(&door, json!({ "type": "sign_out_stremio" })).expect("signing out");
    assert_ne!(door.snapshot().account_revision, again);
}

/// Every line logged, whole.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<String>>);

struct Fields<'a>(&'a mut String);

impl tracing::field::Visit for Fields<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write;
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
}

impl tracing::Subscriber for Lines {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        event.record(&mut Fields(&mut self.0.lock().unwrap()));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[test]
fn neither_the_email_nor_the_name_reaches_a_snapshot_a_log_line_an_error_or_debug() {
    // Global, not scoped: a callsite another test's thread reached first would
    // stay switched off for a scoped one.
    let lines = Lines::default();
    tracing::subscriber::set_global_default(lines.clone()).expect("the only subscriber");
    let markers = [EMAIL, NAME, AVATAR];
    let carries = |text: &str| markers.iter().any(|marker| text.contains(marker));

    let account = Arc::new(account());
    described(&account);
    let door = host(account.clone());
    sign_in(&door);

    let response = ask(&door).expect("the question");
    assert!(!carries(&format!("{response:?}")), "{response:?}");
    account.describing_user(Some(EMAIL), Some(AVATAR), None, false);
    let response = ask(&door).expect("the question");
    assert!(!carries(&format!("{response:?}")), "{response:?}");
    assert!(!carries(&format!(
        "{:?}",
        StremioApi::user(account.as_ref(), KEY)
    )));

    let snapshot = door.snapshot();
    assert!(!carries(&serde_json::to_string(&snapshot).unwrap()));
    assert!(!carries(&format!("{snapshot:?}")));

    // A refusal that quotes what it was about stays out of the error.
    account.refusing_user(&format!("no such user {EMAIL} {NAME}"));
    let refused = ask(&door).expect_err("refused");
    assert!(!carries(&format!("{refused:?} {refused}")), "{refused:?}");

    let lines = lines.0.lock().unwrap();
    assert!(lines.contains("stremio_account"), "{lines}");
    assert!(!carries(&lines), "{lines}");
}
