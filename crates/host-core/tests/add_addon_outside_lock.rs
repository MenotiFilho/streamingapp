//! An Addon's manifest is fetched outside the change lock (#582): everybody
//! else is answered meanwhile, and the Addon is added to the list as it stands
//! when the manifest arrives. Every wait is a gate the test opens.

use std::collections::VecDeque;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use host_core::{
    Action, ActionError, AddonProvider, FetchError, Fetcher, FixtureClock, FixturePlayer, Host,
    HostDoor, InMemorySecretStore, InMemoryStore, Response, Snapshot, ACTION_VERSION,
};
use serde_json::{json, Value};

/// A failure guard, not an assertion about speed.
const REACHED: Duration = Duration::from_secs(5);

type Gate = (mpsc::Sender<()>, mpsc::Receiver<()>);

/// Manifests by host name, the next of which can be held.
#[derive(Default)]
struct Web {
    held: Mutex<VecDeque<Gate>>,
}

struct Held {
    entered: mpsc::Receiver<()>,
    release: mpsc::Sender<()>,
}

impl Held {
    fn wait(&self) {
        self.entered
            .recv_timeout(REACHED)
            .expect("the manifest was never asked for");
    }

    fn release(&self) {
        let _ = self.release.send(());
    }
}

impl Web {
    /// Hold the next fetch not already held.
    fn hold(&self) -> Held {
        let (entered, was_entered) = mpsc::channel();
        let (release, released) = mpsc::channel();
        self.held.lock().unwrap().push_back((entered, released));
        Held {
            entered: was_entered,
            release,
        }
    }
}

impl Fetcher for Web {
    fn fetch_with_headers(
        &self,
        url: &str,
        _headers: &[(&str, &str)],
    ) -> Result<String, FetchError> {
        let held = self.held.lock().unwrap().pop_front();
        if let Some((entered, released)) = held {
            let _ = entered.send(());
            // A test that failed dropped its end: the call goes on.
            let _ = released.recv();
        }
        let name = url
            .trim_start_matches("https://")
            .split('.')
            .next()
            .unwrap();
        Ok(format!(
            r#"{{"id":"org.example.{name}","name":"{name}","version":"1.0.0",
                 "resources":["stream"],"types":["movie"],"catalogs":[]}}"#
        ))
    }
}

fn action(body: Value) -> Action {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    Action::parse(&envelope).unwrap_or_else(|error| panic!("{envelope} should parse: {error}"))
}

fn add(name: &str) -> Action {
    action(json!({
        "type": "add_addon",
        "url": format!("https://{name}.example.org/manifest.json"),
    }))
}

fn fixture() -> (Arc<HostDoor>, Arc<Web>) {
    let web = Arc::new(Web::default());
    let host = Host::new(
        Arc::new(InMemoryStore::new()),
        web.clone(),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(AddonProvider::new(web.clone())),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host over in-memory seams starts");
    (Arc::new(HostDoor::new(host)), web)
}

fn start(door: &Arc<HostDoor>, action: Action) -> JoinHandle<Result<Response, ActionError>> {
    let door = door.clone();
    thread::spawn(move || door.dispatch(action))
}

/// What another client is answered while something is out.
fn answered<T: Send + 'static>(
    door: &Arc<HostDoor>,
    ask: impl FnOnce(&HostDoor) -> T + Send + 'static,
) -> T {
    let (answer, got) = mpsc::channel();
    let door = door.clone();
    thread::spawn(move || answer.send(ask(&door)));
    got.recv_timeout(REACHED)
        .expect("nobody else is answered while the manifest is out")
}

fn snapshot(door: &Arc<HostDoor>) -> Snapshot {
    answered(door, |door| door.snapshot())
}

fn change(door: &Arc<HostDoor>, body: Value) {
    let action = action(body);
    answered(door, |door| door.dispatch(action)).expect("the change is taken");
}

fn done(started: JoinHandle<Result<Response, ActionError>>) -> Response {
    started.join().unwrap().expect("the Addon is added")
}

fn listed(snapshot: &Snapshot) -> Vec<(String, bool)> {
    snapshot
        .addons
        .iter()
        .map(|addon| (addon.name.clone(), addon.enabled))
        .collect()
}

fn on(name: &str) -> (String, bool) {
    (name.to_owned(), true)
}

#[test]
fn a_change_and_a_snapshot_do_not_wait_for_a_manifest() {
    let (door, web) = fixture();
    let held = web.hold();
    let adding = start(&door, add("slow"));
    held.wait();

    change(&door, json!({ "type": "set_show_cast", "show": false }));
    assert!(snapshot(&door).addons.is_empty());
    assert!(!adding.is_finished(), "its caller waits for the manifest");

    held.release();
    let response = done(adding);
    assert_eq!(listed(&response.snapshots[0]), [on("slow")]);
}

#[test]
fn two_addons_added_at_once_are_both_kept() {
    let (door, web) = fixture();
    let first = web.hold();
    let one = start(&door, add("one"));
    first.wait();
    let second = web.hold();
    let two = start(&door, add("two"));
    second.wait();

    second.release();
    done(two);
    first.release();
    done(one);

    // In the order the manifests arrived.
    assert_eq!(listed(&snapshot(&door)), [on("two"), on("one")]);
}

#[test]
fn the_same_addon_added_twice_at_once_is_one_where_the_first_left_it() {
    let (door, web) = fixture();
    let first = web.hold();
    let one = start(&door, add("twice"));
    first.wait();
    let second = web.hold();
    let two = start(&door, add("twice"));
    second.wait();

    first.release();
    done(one);
    change(
        &door,
        json!({ "type": "add_addon", "url": "https://after.example.org/manifest.json" }),
    );
    change(
        &door,
        json!({ "type": "set_addon_enabled", "addon": "org.example.twice", "enabled": false }),
    );
    second.release();
    done(two);

    assert_eq!(
        listed(&snapshot(&door)),
        [("twice".to_owned(), false), on("after")]
    );
}

#[test]
fn an_addon_removed_while_it_is_fetched_again_is_added_after_the_removal() {
    let (door, web) = fixture();
    change(
        &door,
        json!({ "type": "add_addon", "url": "https://again.example.org/manifest.json" }),
    );
    change(
        &door,
        json!({ "type": "add_addon", "url": "https://other.example.org/manifest.json" }),
    );
    let held = web.hold();
    let adding = start(&door, add("again"));
    held.wait();

    change(
        &door,
        json!({ "type": "remove_addon", "id": "org.example.again" }),
    );
    held.release();
    done(adding);

    assert_eq!(listed(&snapshot(&door)), [on("other"), on("again")]);
}
