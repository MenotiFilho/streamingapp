//! Signing in by password asks Stremio outside the change lock (#582):
//! everybody else is answered meanwhile, and a key that comes back after the
//! account moved on is dropped. Every wait is a gate the test opens.

use std::collections::VecDeque;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use host_core::{
    Action, ActionError, CodeRead, CredentialKind, FixtureClock, FixtureFetcher, FixturePlayer,
    FixtureProvider, FixtureStremio, Host, HostDoor, InMemorySecretStore, InMemoryStore,
    LibraryMeta, Response, SecretStore, SignInCode, StremioApi, SyncError, ACTION_VERSION,
};
use serde_json::{json, Value};

/// A failure guard, not an assertion about speed.
const REACHED: Duration = Duration::from_secs(5);

type Gate = (mpsc::Sender<()>, mpsc::Receiver<()>);

/// An account that takes any e-mail with the password `hunter2`, the next
/// sign-in of which can be held. The key is the e-mail's.
struct Account {
    rest: FixtureStremio,
    held: Mutex<VecDeque<Gate>>,
    held_code: Mutex<VecDeque<Gate>>,
}

struct Held {
    entered: mpsc::Receiver<()>,
    release: mpsc::Sender<()>,
}

impl Held {
    fn wait(&self) {
        self.entered
            .recv_timeout(REACHED)
            .expect("Stremio was never asked");
    }

    fn release(&self) {
        let _ = self.release.send(());
    }
}

fn gate(held: &Mutex<VecDeque<Gate>>) -> Held {
    let (entered, was_entered) = mpsc::channel();
    let (release, released) = mpsc::channel();
    held.lock().unwrap().push_back((entered, released));
    Held {
        entered: was_entered,
        release,
    }
}

fn park(held: &Mutex<VecDeque<Gate>>) {
    let held = held.lock().unwrap().pop_front();
    if let Some((entered, released)) = held {
        let _ = entered.send(());
        // A test that failed dropped its end: the call goes on.
        let _ = released.recv();
    }
}

impl Account {
    /// Hold the next sign-in not already held.
    fn hold(&self) -> Held {
        gate(&self.held)
    }

    /// Hold the next request for a code.
    fn hold_code(&self) -> Held {
        gate(&self.held_code)
    }
}

impl StremioApi for Account {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        park(&self.held);
        if password == "hunter2" {
            Ok(format!("KEY-{email}"))
        } else {
            Err(SyncError::Refused {
                detail: "Wrong passphrase".to_owned(),
            })
        }
    }
    fn library(&self, key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        self.rest.library(key, ids)
    }
    fn library_meta(&self, key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.rest.library_meta(key)
    }
    fn put_library(&self, key: &str, items: &[Value]) -> Result<(), SyncError> {
        self.rest.put_library(key, items)
    }
    fn create_code(&self) -> Result<SignInCode, SyncError> {
        park(&self.held_code);
        self.rest.create_code()
    }
    fn read_code(&self, code: &str) -> Result<CodeRead, SyncError> {
        self.rest.read_code(code)
    }
    // Every e-mail is one person here: only the keys differ.
    fn user(&self, _: &str) -> Result<host_core::AccountUser, SyncError> {
        Ok(host_core::AccountUser {
            id: "user-1".to_owned(),
            can_manage_addons: true,
            email: None,
            avatar: None,
            profile_name: None,
            additional_profile: false,
            main_id: None,
        })
    }
    fn addon_collection(&self, key: &str) -> Result<Vec<Value>, SyncError> {
        self.rest.addon_collection(key)
    }
    fn set_addon_collection(&self, key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.rest.set_addon_collection(key, entries)
    }
}

struct Fixture {
    door: Arc<HostDoor>,
    account: Arc<Account>,
    clock: Arc<FixtureClock>,
    secrets: Arc<InMemorySecretStore>,
}

fn fixture() -> Fixture {
    let account = Arc::new(Account {
        rest: FixtureStremio::new()
            .with_account("code@example.org", "unused", "KEY-code")
            .approving_on(1),
        held: Mutex::default(),
        held_code: Mutex::default(),
    });
    let secrets = Arc::new(InMemorySecretStore::new());
    let clock = Arc::new(FixtureClock::new());
    let host = Host::new(
        Arc::new(InMemoryStore::new()),
        Arc::new(FixtureFetcher::new()),
        secrets.clone(),
        Arc::new(FixtureProvider::new()),
        Arc::new(FixturePlayer::new()),
        clock.clone(),
    )
    .expect("a Host over in-memory seams starts")
    .with_stremio(account.clone());
    Fixture {
        door: Arc::new(HostDoor::new(host)),
        account,
        clock,
        secrets,
    }
}

fn action(body: Value) -> Action {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    Action::parse(&envelope).expect("an Action")
}

fn sign_in(email: &str, password: &str) -> Action {
    action(json!({ "type": "sign_in_stremio", "email": email, "password": password }))
}

impl Fixture {
    fn start(&self, action: Action) -> JoinHandle<Result<Response, ActionError>> {
        let door = self.door.clone();
        thread::spawn(move || door.dispatch(action))
    }

    /// A sign-in that Stremio has been asked for and not answered.
    fn signing_in(&self, email: &str) -> (Held, JoinHandle<Result<Response, ActionError>>) {
        let held = self.account.hold();
        let started = self.start(sign_in(email, "hunter2"));
        held.wait();
        (held, started)
    }

    /// What another client is answered while something is out.
    fn answered<T: Send + 'static>(&self, ask: impl FnOnce(&HostDoor) -> T + Send + 'static) -> T {
        let (answer, got) = mpsc::channel();
        let door = self.door.clone();
        thread::spawn(move || answer.send(ask(&door)));
        got.recv_timeout(REACHED)
            .expect("nobody else is answered while Stremio is out")
    }

    fn change(&self, action: Action) {
        self.answered(move |door| door.dispatch(action))
            .expect("the change is taken");
    }

    fn held(&self) -> bool {
        self.answered(|door| door.snapshot().protection.stremio_held)
    }

    fn kept(&self) -> Option<String> {
        self.secrets
            .read(CredentialKind::StremioAuthKey)
            .expect("the store answers")
    }
}

fn done(started: JoinHandle<Result<Response, ActionError>>) -> Response {
    started.join().unwrap().expect("the sign-in is taken")
}

#[test]
fn a_change_and_a_snapshot_do_not_wait_for_stremio() {
    let f = fixture();
    let (held, signing) = f.signing_in("me@example.org");

    f.change(action(json!({ "type": "set_show_cast", "show": false })));
    assert!(!f.held());
    assert!(!signing.is_finished(), "its caller waits for Stremio");

    held.release();
    let response = done(signing);
    assert!(response.snapshots[0].protection.stremio_held);
    assert_eq!(f.kept().as_deref(), Some("KEY-me@example.org"));
}

const SIGNED_OUT: &str = "The account was signed out while this sign-in was under way";

fn not_kept(started: JoinHandle<Result<Response, ActionError>>) {
    let refusal = started
        .join()
        .unwrap()
        .expect_err("it left nobody signed in");
    assert_eq!(refusal.kind(), "sync");
    assert_eq!(refusal.to_string(), SIGNED_OUT);
}

#[test]
fn a_sign_in_that_ends_after_a_sign_out_is_refused() {
    let f = fixture();
    let (held, signing) = f.signing_in("me@example.org");

    f.change(action(json!({ "type": "sign_out_stremio" })));
    held.release();

    not_kept(signing);
    assert_eq!(f.kept(), None);
    assert!(!f.held());
}

#[test]
fn a_newer_sign_in_that_was_signed_out_of_does_not_bring_the_older_back() {
    let f = fixture();
    let (held, signing) = f.signing_in("old@example.org");

    f.change(sign_in("new@example.org", "hunter2"));
    f.change(action(json!({ "type": "sign_out_stremio" })));
    held.release();

    not_kept(signing);
    assert_eq!(f.kept(), None);
}

#[test]
fn of_two_right_passwords_the_one_asked_for_last_is_kept() {
    for older_answers_first in [true, false] {
        let f = fixture();
        let (old, older) = f.signing_in("old@example.org");
        let (new, newer) = f.signing_in("new@example.org");

        if older_answers_first {
            old.release();
            done(older);
            assert_eq!(f.kept().as_deref(), Some("KEY-old@example.org"));
            new.release();
            done(newer);
        } else {
            new.release();
            done(newer);
            old.release();
            done(older);
        }

        assert_eq!(f.kept().as_deref(), Some("KEY-new@example.org"));
    }
}

#[test]
fn a_newer_wrong_password_drops_nothing() {
    for older_answers_first in [true, false] {
        let f = fixture();
        let (old, older) = f.signing_in("old@example.org");
        let new = f.account.hold();
        let newer = f.start(sign_in("new@example.org", "nope"));
        new.wait();

        if older_answers_first {
            old.release();
            done(older);
            new.release();
            newer.join().unwrap().expect_err("refused");
        } else {
            new.release();
            newer.join().unwrap().expect_err("refused");
            old.release();
            done(older);
        }

        assert_eq!(f.kept().as_deref(), Some("KEY-old@example.org"));
        assert!(f.held());
    }
}

#[test]
fn a_code_started_after_a_password_still_wins_over_it() {
    for password_answers_before_the_code_comes in [false, true] {
        let f = fixture();
        let (password, signing) = f.signing_in("me@example.org");
        let code = f.account.hold_code();
        let starting = f.start(action(json!({ "type": "start_stremio_code" })));
        code.wait();

        if password_answers_before_the_code_comes {
            password.release();
            done(signing);
            code.release();
            assert!(done(starting).answer.is_some());
        } else {
            code.release();
            assert!(done(starting).answer.is_some());
            password.release();
            done(signing);
        }
        f.clock.tick(3_000);
        f.door.sample();
        f.door.wait_for_background_plays();

        assert_eq!(f.kept().as_deref(), Some("KEY-code"));
    }
}

#[test]
fn a_sign_in_that_ends_after_an_approved_code_is_dropped() {
    let f = fixture();
    let (held, signing) = f.signing_in("me@example.org");

    f.change(action(json!({ "type": "start_stremio_code" })));
    f.clock.tick(3_000);
    f.door.sample();
    f.door.wait_for_background_plays();
    held.release();
    done(signing);

    assert_eq!(f.kept().as_deref(), Some("KEY-code"));
}

#[test]
fn a_sign_in_that_ends_after_an_import_brought_an_account_is_dropped() {
    let other = fixture();
    other.change(sign_in("imported@example.org", "hunter2"));
    // As an older version wrote it: unnamed, with the key.
    let (file, _) = other.door.export_data(None).expect("a Data file");
    let mut file: serde_json::Value = serde_json::from_slice(file.as_bytes()).unwrap();
    file["format"] = serde_json::json!(1);
    file["credentials"] = serde_json::json!({ "stremioAuthKey": "KEY-imported@example.org" });
    let bytes = serde_json::to_vec(&file).unwrap();
    let f = fixture();
    let (held, signing) = f.signing_in("me@example.org");

    f.answered(move |door| door.import_data(&bytes, |_| Ok(())))
        .expect("it is imported");
    held.release();
    done(signing);

    assert_eq!(f.kept().as_deref(), Some("KEY-imported@example.org"));
}

#[test]
fn a_wrong_password_is_still_refused_in_stremios_words() {
    let f = fixture();
    let held = f.account.hold();
    let signing = f.start(sign_in("me@example.org", "nope"));
    held.wait();

    f.change(action(json!({ "type": "sign_out_stremio" })));
    held.release();

    let refusal = signing.join().unwrap().expect_err("refused");
    assert_eq!(refusal.kind(), "sync");
    assert_eq!(
        refusal.to_string(),
        "Stremio refused the request: Wrong passphrase"
    );
}
