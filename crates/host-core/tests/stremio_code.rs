//! Signing in to Stremio by code (#547, ADR-0059 §1 to §3): the Host gets a
//! code, answers the client that asked, and asks for the key on its clock.

use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use host_core::{
    Action, ActionError, CodeRead, CredentialKind, FixtureClock, FixtureFetcher, FixturePlayer,
    FixtureProvider, FixtureStremio, Host, HostDoor, InMemorySecretStore, InMemoryStore,
    LibraryMeta, Response, SecretStore, SignInCode, Snapshot, Store, StremioApi, SyncError,
    ACTION_VERSION,
};
use serde_json::{json, Value};

const KEY: &str = "SECRET-AUTH-KEY";
const SECRET_CODE: &str = "CD01";

struct Fixture {
    door: HostDoor,
    clock: Arc<FixtureClock>,
    account: Arc<FixtureStremio>,
    secrets: Arc<InMemorySecretStore>,
}

fn account() -> FixtureStremio {
    FixtureStremio::new().with_account("me@example.org", "hunter2", KEY)
}

fn fixture(account: FixtureStremio) -> Fixture {
    let clock = Arc::new(FixtureClock::new());
    let account = Arc::new(account);
    let secrets = Arc::new(InMemorySecretStore::new());
    let host = Host::new(
        Arc::new(InMemoryStore::new()) as Arc<dyn Store>,
        Arc::new(FixtureFetcher::new()),
        secrets.clone(),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        clock.clone(),
    )
    .expect("a Host starts")
    .with_stremio(account.clone());
    Fixture {
        door: HostDoor::new(host),
        clock,
        account,
        secrets,
    }
}

impl Fixture {
    fn dispatch(&self, body: Value) -> Result<Response, ActionError> {
        let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
        self.door
            .dispatch(Action::parse(&envelope).expect("an Action"))
    }

    fn start(&self) -> Response {
        self.dispatch(json!({ "type": "start_stremio_code" }))
            .expect("a code is issued")
    }

    fn sign_in(&self) {
        self.dispatch(json!({
            "type": "sign_in_stremio", "email": "me@example.org", "password": "hunter2"
        }))
        .expect("a password sign-in");
    }

    /// Let `millis` pass, tick the Host's clock, and answer what it published.
    fn wait(&self, millis: i64) -> Option<Snapshot> {
        self.clock.tick(millis);
        let at_once = self.door.sample();
        self.door.wait_for_background_plays();
        at_once.or_else(|| self.door.sample())
    }

    /// Ticks three seconds apart, for this long; the last Snapshot published.
    fn run_for(&self, seconds: i64) -> Option<Snapshot> {
        let mut last = None;
        for _ in 0..seconds / 3 {
            last = self.wait(3_000).or(last);
        }
        last
    }

    fn held(&self) -> bool {
        self.door.snapshot().protection.stremio_held
    }

    fn kept(&self) -> Option<String> {
        self.secrets
            .read(CredentialKind::StremioAuthKey)
            .expect("the store answers")
    }
}

#[test]
fn the_code_goes_to_the_client_that_asked_and_publishes_nothing() {
    let f = fixture(account());
    let response = f.start();

    assert!(response.snapshots.is_empty());
    let code = response.stremio_code().expect("a code");
    assert_eq!(code.code, SECRET_CODE);
    assert_eq!(code.link, "https://link.example.org/CD01");
    assert_eq!(code.wait_seconds, 300);
    assert_eq!(
        serde_json::to_value(&response).unwrap()["answer"],
        json!({ "stremio_code": {
            "code": SECRET_CODE,
            "link": "https://link.example.org/CD01",
            "waitSeconds": 300
        }})
    );
}

#[test]
fn it_asks_every_three_seconds_and_keeps_the_key_once_approved() {
    let f = fixture(account().approving_on(2));
    f.start();

    assert_eq!(f.wait(2_999), None);
    assert!(
        f.account.codes_read().is_empty(),
        "not before three seconds"
    );
    f.wait(1);
    assert_eq!(f.account.codes_read(), [SECRET_CODE]);
    f.wait(2_999);
    assert_eq!(f.account.codes_read().len(), 1);

    let published = f.wait(1).expect("approval changes the Snapshot");
    assert!(published.protection.stremio_held);
    assert_eq!(f.kept().as_deref(), Some(KEY));

    f.run_for(60);
    assert_eq!(f.account.codes_read().len(), 2, "approved, it stops asking");
}

#[test]
fn an_approved_code_queues_the_pull_as_a_password_does() {
    let f = fixture(account().approving_on(1));
    f.start();
    f.wait(3_000);

    f.door.sync();
    assert!(f.account.calls().contains(&"library".to_owned()));
}

#[test]
fn never_approved_it_stops_asking_after_five_minutes() {
    let f = fixture(account());
    f.start();
    f.run_for(360);

    assert_eq!(f.account.codes_read().len(), 99, "3 s to 297 s");
    assert!(!f.held());
}

#[test]
fn an_unreachable_service_does_not_end_the_wait() {
    let f = fixture(account().unreachable_for(4).approving_on(5));
    f.start();
    f.run_for(30);

    assert_eq!(f.account.codes_read().len(), 5);
    assert!(f.held());
}

#[test]
fn given_up_it_asks_no_more() {
    let f = fixture(account().approving_on(1));
    f.start();
    let response = f
        .dispatch(json!({ "type": "cancel_stremio_code" }))
        .expect("giving up is never refused");

    assert!(response.snapshots.is_empty());
    assert!(response.answer.is_none());
    f.run_for(30);
    assert!(f.account.codes_read().is_empty());
    assert!(!f.held());
    f.dispatch(json!({ "type": "cancel_stremio_code" }))
        .expect("with nothing running too");
}

#[test]
fn started_again_only_the_newest_code_is_asked_about() {
    let f = fixture(account());
    f.start();
    f.wait(3_000);
    assert_eq!(f.start().stremio_code().unwrap().code, "CD02");
    f.run_for(9);

    assert_eq!(
        f.account.codes_read(),
        [SECRET_CODE, "CD02", "CD02", "CD02"]
    );
}

#[test]
fn a_password_sign_in_ends_the_wait() {
    let f = fixture(account().approving_on(1));
    f.start();
    f.sign_in();
    f.run_for(30);

    assert!(f.account.codes_read().is_empty());
}

#[test]
fn a_refused_password_leaves_the_wait_running() {
    let f = fixture(account().approving_on(1));
    f.start();
    f.dispatch(json!({
        "type": "sign_in_stremio", "email": "me@example.org", "password": "wrong"
    }))
    .expect_err("a wrong password");
    f.wait(3_000);

    assert!(f.held());
}

#[test]
fn signing_out_ends_the_wait_and_calls_no_logout() {
    let f = fixture(account().approving_on(1));
    f.sign_in();
    f.start();
    f.dispatch(json!({ "type": "sign_out_stremio" }))
        .expect("signing out");
    f.run_for(30);

    assert!(f.account.codes_read().is_empty());
    assert!(!f.held());
    assert_eq!(f.kept(), None);
    // The seam has no logout, and nothing but these reached the account: the
    // key may be the approving browser's own session (ADR-0059 §3).
    // `user` and `profiles` are the sign-in asking whose the key is.
    assert_eq!(
        f.account.calls(),
        ["login", "user", "profiles", "create_code"]
    );
}

#[test]
fn a_host_that_is_leaving_asks_no_more() {
    let f = fixture(account().approving_on(1));
    f.start();
    f.door.shutdown();
    f.run_for(30);

    assert!(f.account.codes_read().is_empty());
}

#[test]
fn a_secret_store_that_refuses_the_key_leaves_the_host_signed_out() {
    let f = fixture(account().approving_on(1));
    f.start();
    f.secrets.failing();
    f.run_for(30);

    assert!(!f.held());
    assert_eq!(f.account.codes_read().len(), 1, "the wait is over");
}

#[test]
fn a_host_with_no_stremio_refuses_the_start() {
    let host = Host::new(
        Arc::new(InMemoryStore::new()) as Arc<dyn Store>,
        Arc::new(FixtureFetcher::new()),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host starts");
    let refused = HostDoor::new(host).dispatch(Action::StartStremioCode);

    assert_eq!(refused.unwrap_err(), ActionError::SyncUnavailable);
}

/// A failure guard, not an assertion about speed.
const REACHED: Duration = Duration::from_secs(5);

/// An account whose calls about a code park until the test lets one go.
struct Held {
    inner: FixtureStremio,
    entered: Mutex<mpsc::Sender<()>>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl Held {
    fn park(&self) {
        self.entered.lock().unwrap().send(()).unwrap();
        self.release
            .lock()
            .unwrap()
            .recv_timeout(REACHED)
            .expect("let go");
    }
}

impl StremioApi for Held {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.inner.login(email, password)
    }
    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        self.inner.library(key, ids)
    }
    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.inner.library_meta(key)
    }
    fn put_library(&self, key: &str, items: &[Value]) -> Result<(), SyncError> {
        self.inner.put_library(key, items)
    }
    fn create_code(&self) -> Result<SignInCode, SyncError> {
        self.park();
        self.inner.create_code()
    }
    fn read_code(&self, code: &str) -> Result<CodeRead, SyncError> {
        self.park();
        self.inner.read_code(code)
    }
    fn user(&self, key: &str) -> Result<host_core::AccountUser, SyncError> {
        self.inner.user(key)
    }
    fn addon_collection(&self, key: &str) -> Result<Vec<Value>, SyncError> {
        self.inner.addon_collection(key)
    }
    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.inner.set_addon_collection(key, entries)
    }
}

/// A Host over [`Held`], with what says a call is in and what lets it go.
fn held() -> (Fixture, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (entered, is_in) = mpsc::channel();
    let (let_go, release) = mpsc::channel();
    let clock = Arc::new(FixtureClock::new());
    let secrets = Arc::new(InMemorySecretStore::new());
    let api = Arc::new(Held {
        inner: account().approving_on(1),
        entered: Mutex::new(entered),
        release: Mutex::new(release),
    });
    let host = Host::new(
        Arc::new(InMemoryStore::new()) as Arc<dyn Store>,
        Arc::new(FixtureFetcher::new()),
        secrets.clone(),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        clock.clone(),
    )
    .expect("a Host starts")
    .with_stremio(api);
    let fixture = Fixture {
        door: HostDoor::new(host),
        clock,
        account: Arc::new(account()),
        secrets,
    };
    (fixture, is_in, let_go)
}

#[test]
fn a_key_that_arrives_after_the_wait_ended_is_dropped() {
    for ends_it in ["cancel_stremio_code", "sign_out_stremio"] {
        let (f, is_in, let_go) = held();
        std::thread::scope(|scope| {
            let started = scope.spawn(|| f.start());
            is_in.recv_timeout(REACHED).expect("a code is asked for");
            let_go.send(()).unwrap();
            started.join().unwrap();
        });
        f.clock.tick(3_000);
        f.door.sample();
        is_in.recv_timeout(REACHED).expect("the code is read");

        // Taken while the read is out: no lock is held across it.
        f.dispatch(json!({ "type": ends_it })).expect("it is taken");
        let_go.send(()).unwrap();
        f.door.wait_for_background_plays();

        assert_eq!(f.kept(), None, "{ends_it}");
        assert!(!f.held(), "{ends_it}");
    }
}

#[test]
fn a_start_given_up_while_the_code_was_coming_answers_nothing() {
    let (f, is_in, let_go) = held();
    let response = std::thread::scope(|scope| {
        let started = scope.spawn(|| f.start());
        is_in.recv_timeout(REACHED).expect("a code is asked for");
        f.dispatch(json!({ "type": "cancel_stremio_code" }))
            .expect("it is taken meanwhile");
        let_go.send(()).unwrap();
        started.join().unwrap()
    });

    assert!(response.answer.is_none());
    f.run_for(30);
    assert!(is_in.try_recv().is_err(), "nothing is read");
}

#[test]
fn one_read_is_out_at_a_time() {
    let (f, is_in, let_go) = held();
    std::thread::scope(|scope| {
        let started = scope.spawn(|| f.start());
        is_in.recv_timeout(REACHED).expect("a code is asked for");
        let_go.send(()).unwrap();
        started.join().unwrap();
    });
    for _ in 0..3 {
        f.clock.tick(3_000);
        f.door.sample();
    }
    is_in.recv_timeout(REACHED).expect("the code is read");
    let_go.send(()).unwrap();
    f.door.wait_for_background_plays();

    assert!(is_in.try_recv().is_err());
    assert!(f.held());
}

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
fn neither_the_code_nor_the_key_reaches_a_snapshot_a_log_line_an_error_or_debug() {
    // Global, not scoped: a callsite another test's thread reached first would
    // stay switched off for a scoped one.
    let lines = Lines::default();
    tracing::subscriber::set_global_default(lines.clone()).expect("the only subscriber");
    let secret = |text: &str| text.contains(SECRET_CODE) || text.contains(KEY);

    let f = fixture(account().unreachable_for(1).approving_on(2));
    let response = f.start();
    assert!(!secret(&format!("{response:?}")), "{response:?}");

    let mut published = Vec::new();
    for _ in 0..3 {
        published.extend(f.wait(3_000));
    }
    assert!(f.held());
    published.push(f.door.snapshot());
    for snapshot in &published {
        let json = serde_json::to_string(snapshot).unwrap();
        assert!(!secret(&json), "{json}");
        assert!(!secret(&format!("{snapshot:?}")));
    }

    // The key refused by the secret store is the one path that fails with it in
    // hand.
    let f = fixture(account().approving_on(1));
    f.start();
    f.secrets.failing();
    f.wait(3_000);
    let refused = f
        .dispatch(json!({ "type": "sign_out_stremio" }))
        .expect_err("a failing store");
    assert!(!secret(&format!("{refused:?} {refused}")));

    let lines = lines.0.lock().unwrap();
    assert!(lines.contains("start_stremio_code"), "{lines}");
    assert!(!secret(&lines), "{lines}");
}

#[test]
fn what_holds_the_code_or_the_key_says_nothing_when_debugged() {
    let code = host_core::SignInCode {
        code: SECRET_CODE.to_owned(),
        link: format!("https://link.example.org/{SECRET_CODE}"),
    };
    let approved = host_core::CodeRead::Approved(KEY.to_owned());

    assert!(!format!("{code:?}").contains(SECRET_CODE));
    assert!(!format!("{approved:?}").contains(KEY));
}
