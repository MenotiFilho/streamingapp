//! A TMDB key being saved, driven through the door the app and the wire use: it
//! is checked with TMDB once, outside the change lock, and a key TMDB refuses
//! is not kept. No test reaches the network.

use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use host_core::{
    Action, ActionError, AddonProvider, CredentialKind, FetchError, Fetcher, FixtureClock,
    FixturePlayer, Host, HostDoor, InMemorySecretStore, InMemoryStore, SecretBackend, SecretStore,
    ACTION_VERSION,
};

const TMDB_CONFIGURATION: &str = "https://api.themoviedb.org/3/configuration";
const V3_KEY: &str = "0123456789abcdef0123456789abcdef";
const OTHER_V3_KEY: &str = "fedcba9876543210fedcba9876543210";
const V4_TOKEN: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzY29wZSI6InJlYWQifQ.a-signature";

/// One ask the fetcher took: the URL, and the headers it carried.
type Ask = (String, Vec<(String, String)>);

/// A TMDB that answers every ask the way the test said, and remembers the asks.
struct Tmdb {
    answer: Mutex<Result<String, FetchError>>,
    asked: Mutex<Vec<Ask>>,
    /// Called inside the fetch, where the change lock must not be held.
    during: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl Tmdb {
    fn answering(answer: Result<String, FetchError>) -> Arc<Self> {
        Arc::new(Self {
            answer: Mutex::new(answer),
            asked: Mutex::new(Vec::new()),
            during: Mutex::new(None),
        })
    }

    fn asked(&self) -> Vec<Ask> {
        self.asked.lock().expect("not poisoned").clone()
    }
}

impl Fetcher for Tmdb {
    fn fetch_with_headers(
        &self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<String, FetchError> {
        self.asked.lock().expect("not poisoned").push((
            url.to_owned(),
            headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        ));
        if let Some(during) = self.during.lock().expect("not poisoned").as_ref() {
            during();
        }
        self.answer.lock().expect("not poisoned").clone()
    }
}

fn door(tmdb: &Arc<Tmdb>, secrets: &Arc<InMemorySecretStore>) -> Arc<HostDoor> {
    let fetcher: Arc<dyn Fetcher> = tmdb.clone();
    let provider = Arc::new(AddonProvider::new(fetcher.clone()));
    let host = Host::new(
        Arc::new(InMemoryStore::new()),
        fetcher,
        secrets.clone(),
        provider,
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host over in-memory seams starts");
    Arc::new(HostDoor::new(host))
}

fn secrets() -> Arc<InMemorySecretStore> {
    Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring))
}

fn set_key(key: &str) -> Action {
    let envelope = format!(
        r#"{{"version":{ACTION_VERSION},"action":{{"type":"set_tmdb_key","key":"{key}"}}}}"#
    );
    Action::parse(&envelope).expect("a set_tmdb_key action parses")
}

fn held(secrets: &InMemorySecretStore) -> Option<String> {
    secrets
        .read(CredentialKind::TmdbKey)
        .expect("the store reads")
}

#[test]
fn a_key_tmdb_accepts_is_kept_and_the_snapshot_says_so() {
    let tmdb = Tmdb::answering(Ok("{}".to_owned()));
    let secrets = secrets();
    let door = door(&tmdb, &secrets);

    let response = door.dispatch(set_key(V3_KEY)).expect("an accepted key");

    assert_eq!(held(&secrets).as_deref(), Some(V3_KEY));
    assert!(response
        .snapshots
        .last()
        .is_some_and(|snapshot| snapshot.protection.tmdb_held));
    assert_eq!(
        tmdb.asked(),
        vec![(format!("{TMDB_CONFIGURATION}?api_key={V3_KEY}"), Vec::new())],
        "TMDB is asked once, with a v3 key where it reads one"
    );
}

#[test]
fn a_v4_token_is_checked_in_the_header_and_never_in_the_url() {
    let tmdb = Tmdb::answering(Ok("{}".to_owned()));
    let secrets = secrets();
    let door = door(&tmdb, &secrets);

    door.dispatch(set_key(V4_TOKEN)).expect("an accepted token");

    assert_eq!(
        tmdb.asked(),
        vec![(
            TMDB_CONFIGURATION.to_owned(),
            vec![("Authorization".to_owned(), format!("Bearer {V4_TOKEN}"))]
        )]
    );
}

#[test]
fn a_key_tmdb_refuses_is_not_kept_and_the_key_held_before_stays() {
    let tmdb = Tmdb::answering(Err(FetchError::Status { status: 401 }));
    let secrets = secrets();
    secrets
        .write(CredentialKind::TmdbKey, V3_KEY)
        .expect("a key held before");
    let door = door(&tmdb, &secrets);
    let revision = door.snapshot().revision;

    let refused = door
        .dispatch(set_key(OTHER_V3_KEY))
        .expect_err("a 401 refuses the save");

    assert!(matches!(refused, ActionError::TmdbKeyRefused));
    assert_eq!(held(&secrets).as_deref(), Some(V3_KEY));
    let snapshot = door.snapshot();
    assert!(snapshot.protection.tmdb_held);
    assert_eq!(snapshot.revision, revision, "nothing moved");
    assert!(
        !refused.to_string().contains(OTHER_V3_KEY),
        "the refusal never echoes the key"
    );
}

#[test]
fn a_key_is_kept_when_tmdb_cannot_say() {
    for answer in [
        Err(FetchError::Unreachable {
            detail: "timed out".to_owned(),
        }),
        Err(FetchError::Status { status: 500 }),
        Err(FetchError::Status { status: 503 }),
        Err(FetchError::Status { status: 429 }),
    ] {
        let tmdb = Tmdb::answering(answer.clone());
        let secrets = secrets();
        let door = door(&tmdb, &secrets);

        door.dispatch(set_key(V3_KEY))
            .unwrap_or_else(|error| panic!("{answer:?} keeps the key, got {error}"));

        assert_eq!(held(&secrets).as_deref(), Some(V3_KEY), "{answer:?}");
    }
}

#[test]
fn a_key_is_checked_without_the_change_lock() {
    let tmdb = Tmdb::answering(Ok("{}".to_owned()));
    let secrets = secrets();
    let door = door(&tmdb, &secrets);

    // From inside the fetch, another client asks for the Snapshot, which waits
    // for the change lock, and the fetch waits for its answer. If the save held
    // the lock the answer could not come until the fetch ended, and the wait
    // here would run out.
    let (told, heard) = mpsc::channel();
    let beside = Arc::new(OnceLock::new());
    let _ = beside.set(door.clone());
    *tmdb.during.lock().expect("not poisoned") = Some(Box::new(move || {
        let door = beside.get().expect("set").clone();
        let (asked, answered) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = asked.send(door.snapshot().revision);
        });
        let _ = told.send(answered.recv_timeout(Duration::from_secs(2)).is_ok());
    }));

    door.dispatch(set_key(V3_KEY)).expect("an accepted key");

    assert_eq!(
        heard.recv_timeout(Duration::from_secs(5)),
        Ok(true),
        "a Snapshot is answered while TMDB is being asked"
    );
}

#[test]
fn a_key_shaped_unlike_any_credential_never_reaches_tmdb() {
    let tmdb = Tmdb::answering(Ok("{}".to_owned()));
    let secrets = secrets();
    let door = door(&tmdb, &secrets);

    let refused = door.dispatch(set_key("has a space"));

    assert!(matches!(refused, Err(ActionError::InvalidTmdbKey(_))));
    assert!(tmdb.asked().is_empty());
}

#[test]
fn nothing_asks_tmdb_when_the_host_starts() {
    let tmdb = Tmdb::answering(Err(FetchError::Status { status: 401 }));
    let secrets = secrets();
    secrets
        .write(CredentialKind::TmdbKey, V3_KEY)
        .expect("a key held before");

    let door = door(&tmdb, &secrets);

    assert!(door.snapshot().protection.tmdb_held, "a key held is kept");
    assert!(tmdb.asked().is_empty(), "start-up asks TMDB nothing");
}
