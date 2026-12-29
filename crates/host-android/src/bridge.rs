//! The Host as the app holds it: everything the JNI module translates into.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use host_core::{
    Action, ActionError, Answer, Clock, Moment, NoPreviewer, RevisionSink, SecretStore, SinceBoot,
    Snapshot, StoreError, SystemClock,
};
use host_logging::Logs;
use host_shell::{HostHandle, Parts, Shell};
use host_wire::Server;
use serde_json::json;

use crate::command::Command;
use crate::config::Config;
use crate::player::{Commands, Media3};

/// What the Host calls on the Java side, from any of its threads. Each returns
/// at once.
pub trait Callbacks: Send + Sync + 'static {
    /// One command for the Player, or why it could not be delivered.
    fn command(&self, json: &str) -> Result<(), String>;
    /// A Snapshot was published; `snapshot` answers it when something shows it.
    fn published(&self, revision: u64);
    /// A revised Answer to an earlier question of this client's.
    fn revised(&self, answer: &str);
    /// Milliseconds since the device started, sleep included.
    fn since_boot(&self) -> Option<i64>;
}

/// Android's clock: the wall's, and the one that counts since the device
/// started, by which a TV left is judged (ADR-0063 §2).
struct AndroidClock {
    app: Arc<dyn Callbacks>,
    boot: i64,
}

impl Clock for AndroidClock {
    fn now_millis(&self) -> i64 {
        SystemClock.now_millis()
    }

    fn since_boot(&self) -> SinceBoot {
        match self.app.since_boot() {
            Some(millis) => SinceBoot::At(Moment {
                boot: self.boot,
                millis,
            }),
            None => SinceBoot::Unread,
        }
    }
}

impl Commands for Arc<dyn Callbacks> {
    fn send(&self, command: &Command) -> Result<(), String> {
        self.command(&command.to_json())
    }
}

/// What this shell does with a Snapshot and a revised Answer.
struct App(Arc<dyn Callbacks>);

impl Shell for App {
    /// The revision alone: the Snapshot is written out when it is asked for.
    fn show(&self, snapshot: &Snapshot) {
        self.0.published(snapshot.revision);
    }
}

impl RevisionSink for App {
    fn revise(&self, answer: Answer) {
        match serde_json::to_string(&answer) {
            Ok(answer) => self.0.revised(&answer),
            Err(error) => tracing::warn!(%error, "a revised Answer could not be written"),
        }
    }
}

/// The Host, once it is up.
struct Up {
    host: HostHandle,
    player: Arc<Media3<Arc<dyn Callbacks>>>,
    revisions: Arc<App>,
    /// Held for as long as the Host runs: dropping it stops answering.
    _server: Option<Server>,
}

/// One Host, brought up once for the life of the process.
pub struct Bridge {
    /// Held while the Host is coming up, so that two starts make one. The logs
    /// are kept here: they are installed once, even when the rest has failed
    /// and is tried again.
    starting: Mutex<Option<Logs>>,
    /// Read without waiting: a report must never wait for a start or the Host.
    up: OnceLock<Up>,
}

impl Bridge {
    pub const fn new() -> Self {
        Self {
            starting: Mutex::new(None),
            up: OnceLock::new(),
        }
    }

    /// Bring the Host up, or say in words why it is not. A call once it is up
    /// does nothing.
    pub fn start(&self, config: &str, callbacks: Arc<dyn Callbacks>) -> Result<(), String> {
        let mut logs = self.starting.lock().unwrap_or_else(PoisonError::into_inner);
        if self.up.get().is_some() {
            return Ok(());
        }
        let config = Config::parse(config)?;
        for directory in [&config.data_dir, &config.local_data_dir] {
            std::fs::create_dir_all(directory)
                .map_err(|error| format!("the app's directory could not be made: {error}"))?;
        }
        if logs.is_none() {
            *logs = Some(host_logging::init(&config.data_dir).map_err(|error| error.to_string())?);
        }
        tracing::info!(
            version = config.version,
            data_dir = %config.data_dir.display(),
            "the Host is starting",
        );

        let up = bring_up(config, callbacks).inspect_err(|error| {
            tracing::error!(%error, "the Host could not start");
        })?;
        // Nobody else sets it: the lock above is held.
        let _ = self.up.set(up);
        Ok(())
    }

    /// One Action envelope in; the `Response` as JSON out, or
    /// `{"error": <ActionError>}`.
    pub fn dispatch(&self, envelope: &str) -> String {
        match self.take(envelope) {
            Ok(response) => response,
            Err(error) => refusal(&error),
        }
    }

    fn take(&self, envelope: &str) -> Result<String, ActionError> {
        // Parsed first, so that what is not an Action is refused in the same
        // words as on the wire.
        let action = Action::parse(envelope)?;
        let up = self.up.get().ok_or_else(|| ActionError::Playback {
            detail: "the Host is not up".to_owned(),
        })?;
        let response = up
            .host
            .dispatch_asking(action, Some(up.revisions.clone()))?;
        up.host.publish(&response.snapshots);
        serde_json::to_string(&response).map_err(|error| ActionError::Playback {
            detail: format!("the answer could not be written: {error}"),
        })
    }

    /// The Snapshot as JSON, or nothing before the Host is up.
    pub fn snapshot(&self) -> String {
        self.up
            .get()
            .and_then(|up| serde_json::to_string(&up.host.snapshot()).ok())
            .unwrap_or_default()
    }

    /// What Media3 is doing. It never waits for the Host's lock.
    pub fn report(&self, observation: &str) {
        if let Some(up) = self.up.get() {
            up.player.report(observation);
        }
    }

    /// The app is in front again: judged before anything is drawn. Answers
    /// whether whose data is in front changed while it was away.
    pub fn came_back(&self) -> bool {
        let Some(up) = self.up.get() else {
            return false;
        };
        let changed = up.host.return_to_screen();
        up.host.came_back();
        changed
    }

    /// The app's screen is gone.
    pub fn left(&self) {
        if let Some(up) = self.up.get() {
            up.host.left_screen();
        }
    }

    /// The app is going away: the position is written down.
    pub fn shutdown(&self) {
        if let Some(up) = self.up.get() {
            let account = up.host.shutdown();
            tracing::info!(account, "the Host is exiting; the last position is saved");
        }
    }
}

impl Default for Bridge {
    fn default() -> Self {
        Self::new()
    }
}

/// Assemble the Host over `host-shell` and start its work and the wire.
fn bring_up(config: Config, callbacks: Arc<dyn Callbacks>) -> Result<Up, String> {
    // On Android this is the owner-only file, in the directory the app gives.
    let secrets: Arc<dyn SecretStore> = host_secret::open(&config.data_dir)
        .map_err(|error| error.to_string())?
        .into();
    let player = Arc::new(Media3::new(callbacks.clone()));
    let parts = Parts {
        data_dir: config.data_dir,
        local_data_dir: config.local_data_dir,
        version: config.version,
        device_name: config.device_name,
        secrets,
        player: player.clone(),
        // A second decoder is more than a stick has.
        previewer: Arc::new(NoPreviewer),
        torrent_engine: config.torrent_engine,
        limits: Some(config.limits),
        modes: config.modes,
        clock: Arc::new(AndroidClock {
            app: callbacks.clone(),
            // Uncounted, no restart is taken for the same start.
            boot: config
                .boot_count
                .unwrap_or_else(|| SystemClock.now_millis()),
        }),
    };
    let host = HostHandle::open(parts, App(callbacks.clone()))
        .map_err(|error: StoreError| error.to_string())?;

    // A device that cannot bind still browses.
    let server = host
        .serve()
        .inspect_err(|error| {
            tracing::error!(%error, "the wire server could not start: no remote clients");
        })
        .ok();
    host.run();

    Ok(Up {
        host,
        player,
        revisions: Arc::new(App(callbacks)),
        _server: server,
    })
}

/// A refused Action, as the app reads it.
pub fn refusal(error: &ActionError) -> String {
    json!({ "error": error }).to_string()
}

/// Run an entry point, answering `fallback` where it panicked: nothing unwinds
/// into Java. What the panic said is not logged, for it may hold an address.
pub fn guarded<T>(fallback: impl FnOnce() -> T, run: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| {
        tracing::error!("an entry point of the Host panicked");
        fallback()
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use host_core::{AccountProfile, ActionError, ProfileId, ProfileRecord, Store};
    use host_sqlite::SqliteStore;
    use serde_json::{json, Value};

    use super::*;

    /// The Java side, remembering what it was called with.
    #[derive(Default)]
    struct App {
        commands: Mutex<Vec<Value>>,
        published: Mutex<Vec<u64>>,
        since_boot: Mutex<Option<i64>>,
    }

    impl Callbacks for App {
        fn command(&self, json: &str) -> Result<(), String> {
            self.commands
                .lock()
                .unwrap()
                .push(serde_json::from_str(json).unwrap());
            Ok(())
        }

        fn published(&self, revision: u64) {
            self.published.lock().unwrap().push(revision);
        }

        fn revised(&self, _answer: &str) {}

        fn since_boot(&self) -> Option<i64> {
            *self.since_boot.lock().unwrap()
        }
    }

    fn a_tv_left(data_dir: &std::path::Path, millis: i64) {
        let profile = |id: char, main| AccountProfile {
            id: ProfileId::parse(&id.to_string().repeat(24)).unwrap(),
            name: String::new(),
            has_pin: false,
            can_manage_addons: true,
            main,
            picture: None,
        };
        let record = ProfileRecord {
            account: Some("a".repeat(24)),
            owner_known: true,
            local_adopted: true,
            list: vec![profile('a', true), profile('b', false)],
            open: Some(profile('b', false).id),
            left_at: Some(Moment { boot: 1, millis }),
            ..ProfileRecord::default()
        };
        std::fs::create_dir_all(data_dir).unwrap();
        SqliteStore::open(data_dir.join("host.sqlite3"))
            .unwrap()
            .write_profiles(&record)
            .unwrap();
    }

    fn config(directory: &std::path::Path) -> String {
        json!({
            "dataDir": directory.join("data"),
            "localDataDir": directory.join("local"),
            "version": "0.0.0",
            "deviceName": null,
            "memoryBytes": 1_000_000_000u64,
            "bootCount": 1,
        })
        .to_string()
    }

    fn answer(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    /// The words the wire gives for an envelope it cannot read.
    fn wires(envelope: &str) -> Value {
        json!({ "error": host_core::Action::parse(envelope).unwrap_err() })
    }

    #[test]
    fn before_the_host_is_up_nothing_happens_and_it_says_so() {
        let bridge = Bridge::new();

        assert_eq!(bridge.snapshot(), "");
        bridge.report(r#"{"open":1,"state":"playing"}"#);
        assert!(!bridge.came_back());
        bridge.left();
        bridge.shutdown();

        assert_eq!(answer(&bridge.dispatch("nonsense")), wires("nonsense"));
        let down = ActionError::Playback {
            detail: "the Host is not up".to_owned(),
        };
        assert_eq!(
            answer(&bridge.dispatch(r#"{"version":2,"action":{"type":"library"}}"#)),
            json!({ "error": down })
        );
    }

    #[test]
    fn a_start_that_fails_says_why_in_words() {
        let bridge = Bridge::new();

        let why = bridge.start("{}", Arc::new(App::default())).unwrap_err();

        assert!(why.contains("configuration"), "{why}");
        assert_eq!(bridge.snapshot(), "");
    }

    /// The one test that starts a Host: logging is installed once a process.
    #[test]
    fn the_host_comes_up_once_takes_actions_and_tells_the_app() {
        let directory = tempfile::tempdir().unwrap();
        let app = Arc::new(App::default());
        // A TV with two profiles, one of them open and left this moment.
        *app.since_boot.lock().unwrap() = Some(100_000);
        a_tv_left(&directory.path().join("data"), 100_000);
        let second = Arc::new(App::default());
        let bridge = Bridge::new();

        bridge
            .start(&config(directory.path()), app.clone())
            .unwrap();
        bridge
            .start(&config(directory.path()), second.clone())
            .unwrap();

        assert!(directory.path().join("data/host.log").is_file());
        assert!(directory.path().join("data/secrets.json").is_file());
        assert_eq!(
            answer(&bridge.snapshot())["preferences"]["streamBuffer"]["megabytes"],
            64
        );

        for envelope in ["nonsense", r#"{"version":9}"#, r#"{"version":2}"#] {
            assert_eq!(answer(&bridge.dispatch(envelope)), wires(envelope));
        }

        app.commands.lock().unwrap().clear();
        let response = answer(&bridge.dispatch(
            r#"{"version":2,"action":{"type":"set_stream_buffer","seconds":60,"megabytes":64}}"#,
        ));
        assert_eq!(response.get("error"), None, "{response}");
        assert_eq!(
            *app.commands.lock().unwrap(),
            [json!({"do": "stream_buffer", "seconds": 60, "megabytes": 64})]
        );
        let revision = answer(&bridge.snapshot())["revision"].as_u64().unwrap();
        assert!(app.published.lock().unwrap().contains(&revision));
        assert!(second.commands.lock().unwrap().is_empty());

        let after = |minutes: i64| {
            *app.since_boot.lock().unwrap().as_mut().unwrap() += minutes * 60_000;
        };
        let open = || answer(&bridge.snapshot())["openProfile"].clone();
        assert!(!bridge.came_back());
        for (minutes, changed) in [(29, false), (30, true)] {
            assert_ne!(open(), Value::Null);
            bridge.left();
            after(minutes);
            assert_eq!(bridge.came_back(), changed, "{minutes} minutes");
        }
        assert_eq!(open(), Value::Null);

        bridge.shutdown();
    }

    #[test]
    fn androids_clock_counts_since_the_start_it_is_told_and_says_when_it_cannot_read() {
        let app = Arc::new(App::default());
        let clock = AndroidClock {
            app: app.clone(),
            boot: 4,
        };

        assert_eq!(clock.since_boot(), SinceBoot::Unread);
        *app.since_boot.lock().unwrap() = Some(1_500);

        assert_eq!(
            clock.since_boot(),
            SinceBoot::At(Moment {
                boot: 4,
                millis: 1_500
            })
        );
    }

    #[test]
    fn a_panic_is_answered_and_goes_no_further() {
        let answered = guarded(|| "fell back", || panic!("boom"));

        assert_eq!(answered, "fell back");
        assert_eq!(guarded(|| "fell back", || "ran"), "ran");
    }
}
