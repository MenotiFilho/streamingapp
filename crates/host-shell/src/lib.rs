//! What every shell over the Host needs, and no UI toolkit (ADR-0058 §2): the
//! Host's assembly, the one way a Snapshot is published, the sampling clock, the
//! background queue, account sync and the wire's start-up.
//!
//! A shell gives what differs between shells — [`Parts`] and [`Shell`] — and
//! keeps its window, its IPC and its Player. Nothing here decides anything a
//! client sees: the rules are `host-core`'s.

mod account_copy;
mod private_file;
mod wire;

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use host_addon::{HttpFetcher, HttpStremio};
use host_core::{
    Action, ActionError, AddonProvider, DataFileError, DeviceId, DeviceLimits, DeviceSummary,
    DeviceToken, ExportReport, ExportSession, Exported, Host, HostDoor, Imported, Mode, Pin,
    Player, Previewer, ProfileId, Response, RevisionSink, SecretStore, Serving, Snapshot,
    StoreError, TorrentEngine,
};
use host_sqlite::SqliteStore;
use host_wire::{Broadcast, Server};

pub use private_file::write_private;

/// The Host's database, inside the data directory.
const DATABASE_FILE: &str = "host.sqlite3";

/// The ports the wire server has answered on, inside the data directory.
const PORT_FILE: &str = "remote-ports";

/// How often the Host is asked what its Player is doing.
///
/// A quarter of a second is finer than a person reads a position and far coarser
/// than a frame: what moves between two ticks is what a Snapshot is for, and the
/// picture itself never travels through this.
const SAMPLE: Duration = Duration::from_millis(250);

/// How often the background queue is looked at: a stale Title's refresh, and
/// the read-aheads later tickets add. A refresh is not something a person
/// waits for, so a beat this coarse is enough, and an idle queue costs one
/// lock and nothing else (ADR-0038 §3).
const BACKGROUND: Duration = Duration::from_millis(500);

/// The values that differ between shells.
pub struct Parts {
    /// Where everything the Host owns is kept. It exists.
    pub data_dir: PathBuf,
    /// Where what only this machine needs is kept. It exists.
    pub local_data_dir: PathBuf,
    /// The version the Host says it is.
    pub version: String,
    /// What this device is called on the network, where it has a name.
    pub device_name: Option<String>,
    pub secrets: Arc<dyn SecretStore>,
    pub player: Arc<dyn Player>,
    pub previewer: Arc<dyn Previewer>,
    /// The Torrent engine's program, where the shell found one.
    pub torrent_engine: Option<PathBuf>,
    /// What this device can take, on one too small for a computer's defaults
    /// (ADR-0058 §3).
    pub limits: Option<DeviceLimits>,
    /// The modes the app has (ADR-0056 §2); none on a computer.
    pub modes: Vec<Mode>,
    /// The machine's clock, which says whether it is a TV (ADR-0063 §2).
    pub clock: Arc<dyn host_core::Clock>,
}

/// What the shell does that no value says.
pub trait Shell: Send + Sync + 'static {
    /// Take a Snapshot to the shell's own interface.
    fn show(&self, snapshot: &Snapshot);

    /// What to type to let another device in, where this machine has a firewall
    /// the owner must open.
    fn firewall_command(&self, _ips: &[Ipv4Addr], _port: u16) -> Option<String> {
        None
    }
}

/// The Host, as a shell holds it.
///
/// A wrapper and nothing else: the lock policy is [`HostDoor`]'s in `host-core`,
/// where the question/change split is decided (ADR-0022). This holds the door,
/// forwards the calls, and owns no mutex of its own. Clones are the same Host.
#[derive(Clone)]
pub struct HostHandle(Arc<Held>);

struct Held {
    door: HostDoor,
    broadcast: Broadcast,
    shell: Box<dyn Shell>,
    data_dir: PathBuf,
    device_name: Option<String>,
}

impl HostHandle {
    /// Open the store and assemble the Host. Nothing runs yet: [`Self::serve`]
    /// and [`Self::run`] start what does.
    pub fn open(parts: Parts, shell: impl Shell) -> Result<Self, StoreError> {
        let database = parts.data_dir.join(DATABASE_FILE);
        let store = SqliteStore::open(&database)?;
        tracing::info!(
            schema_version = store.schema_version()?,
            database = %database.display(),
            "the store is ready",
        );

        // The one Provider this Host is built with: the Stremio addon
        // protocol, over the one Fetcher. Which Addons it asks, and which
        // of them answers for an id, is the Host's decision above it.
        let fetcher: Arc<dyn host_core::Fetcher> = Arc::new(HttpFetcher::new());

        // And the Torrent engine, the bundled Go program the Host starts on
        // the first torrent played (ADR-0042). What a Host killed mid-torrent
        // left on disk is removed first, whether or not a torrent is ever
        // played this run: nothing a torrent holds outlives its Stream.
        let torrent_engine = torrent_engine(&parts.local_data_dir, parts.torrent_engine);

        let stremio = Arc::new(HttpStremio::new());
        let host = Host::new(
            Arc::new(store),
            fetcher.clone(),
            parts.secrets,
            Arc::new(AddonProvider::new(fetcher)),
            parts.player,
            parts.clock,
        )?
        .with_previewer(parts.previewer)
        .with_torrent_engine(torrent_engine)
        .with_stremio(stremio)
        .with_account_copies(Arc::new(account_copy::DirectoryCopies(
            parts.data_dir.clone(),
        )))
        .with_version(parts.version);
        let host = match parts.limits {
            Some(limits) => host.with_device_limits(limits),
            None => host,
        };
        let host = host.with_modes(parts.modes);

        Ok(Self(Arc::new(Held {
            door: HostDoor::new(host),
            broadcast: Broadcast::new(),
            shell: Box::new(shell),
            data_dir: parts.data_dir,
            device_name: parts.device_name,
        })))
    }

    /// Where remote clients reach the Host (#31): the wire server over the one
    /// Action surface, the Snapshots it pushes, and the mDNS announcement that
    /// saves typing an address. A machine that cannot announce itself still
    /// serves. Dropping the [`Server`] stops answering.
    pub fn serve(&self) -> Result<Server, std::io::Error> {
        wire::start(self, &self.0.data_dir.join(PORT_FILE))
    }

    /// Start the Host's own work: account sync, the sampling clock and the
    /// background queue. `host-core` holds no threads and no timers, so these
    /// are the shell's (ADR-0013).
    pub fn run(&self) {
        // On open, remote progress newer than the local record is merged in
        // (#30). The same thread then runs the pushes and pulls that
        // changes queue, so a slow or unreachable Stremio blocks neither
        // the window nor any other client (#455).
        let host = self.clone();
        std::thread::spawn(move || {
            let publish = |snapshot: Option<Snapshot>| {
                if let Some(snapshot) = snapshot {
                    tracing::info!(revision = snapshot.revision, "account sync moved the state");
                    host.publish(&[snapshot]);
                }
            };
            publish(host.0.door.pull_remote());
            loop {
                std::thread::sleep(BACKGROUND);
                loop {
                    let synced = host.0.door.sync();
                    publish(synced.snapshot);
                    if synced.ran == 0 {
                        break;
                    }
                }
            }
        });

        // The Host's clock. Nothing else calls `sample`: playback moves on
        // its own, and this is what turns that into Snapshots every client
        // is sent (ADR-0002's one door, read rather than written).
        let host = self.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(SAMPLE);
            if let Some(snapshot) = host.0.door.sample() {
                tracing::debug!(revision = snapshot.revision, "playback moved on");
                host.publish(&[snapshot]);
            }
        });

        // The Host's background queue. A stale Title answers its cached
        // copy at once and is refreshed here, outside the change lock; a
        // refresh that changed the Title reaches the client that asked
        // (ADR-0038 §2). A read-ahead that changed Continue watching
        // publishes the Snapshot that moves the card on (#277).
        // `host-core` holds no threads, so the shell drains it, the way it
        // samples the Player.
        let host = self.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(BACKGROUND);
            loop {
                let drained = host.0.door.drain();
                if let Some(snapshot) = drained.snapshot {
                    tracing::debug!(
                        revision = snapshot.revision,
                        "a background read moved Continue watching"
                    );
                    host.publish(&[snapshot]);
                }
                if drained.ran == 0 {
                    break;
                }
                tracing::debug!(jobs = drained.ran, "the background queue ran");
            }
        });
    }

    /// Send Snapshots to the shell's interface and to every paired remote
    /// connection.
    ///
    /// One place, so that the clock, an Action taken by the window and an Action
    /// taken by a remote client publish the same way and a client cannot tell
    /// which of them moved the state.
    pub fn publish(&self, snapshots: &[Snapshot]) {
        for snapshot in snapshots {
            tracing::info!(revision = snapshot.revision, "publishing a Snapshot");
            self.0.shell.show(snapshot);
            self.0.broadcast.publish(snapshot);
        }
    }

    /// Write the Data file (ADR-0055).
    pub fn export_data(
        &self,
        session: Option<&ExportSession>,
    ) -> Result<(Exported, ExportReport), DataFileError> {
        self.0.door.export_data(session)
    }

    /// Begin an export with the sign-in: the PINs to ask.
    pub fn begin_export(&self) -> Result<ExportSession, DataFileError> {
        self.0.door.begin_export()
    }

    /// Ask Stremio about one PIN.
    pub fn check_export_pin(
        &self,
        session: &mut ExportSession,
        profile: ProfileId,
        pin: Pin,
    ) -> Result<(), DataFileError> {
        self.0.door.check_export_pin(session, profile, pin)
    }

    /// Take a Data file, answering the Snapshot every client is owed.
    pub fn import_data(
        &self,
        file: &[u8],
        keep_previous: impl FnOnce(&Exported) -> std::io::Result<()>,
    ) -> Result<Imported, DataFileError> {
        self.0.door.import_data(file, keep_previous)
    }

    /// Take an Action, saying where a revised Answer goes when the Action was a
    /// stale Title's open (ADR-0038 §2).
    pub fn dispatch_asking(
        &self,
        action: Action,
        revisions: Option<Arc<dyn RevisionSink>>,
    ) -> Result<Response, ActionError> {
        self.0.door.dispatch_asking(action, revisions)
    }

    /// The TV app's screen is gone.
    pub fn left_screen(&self) {
        self.0.door.left_screen();
    }

    /// The TV app's screen is back: whether whose data is in front changed
    /// while it was gone.
    pub fn return_to_screen(&self) -> bool {
        self.0.door.return_to_screen()
    }

    /// [`HostHandle::dispatch_asking`] for a paired client.
    pub(crate) fn dispatch_remote(
        &self,
        action: Action,
        revisions: Option<Arc<dyn RevisionSink>>,
    ) -> Result<Response, ActionError> {
        self.0.door.dispatch_remote(action, revisions)
    }

    /// The window is in front again (#554).
    pub fn came_back(&self) {
        self.0.door.came_back();
    }

    /// The Host is going away: write down where the Stream got to, and tell the
    /// account where one is signed in (#30), waiting a bounded time. Answers
    /// whether an account was told.
    pub fn shutdown(&self) -> bool {
        self.0.door.shutdown()
    }

    /// The state as it stands — what a client that has just loaded is owed.
    pub fn snapshot(&self) -> Snapshot {
        self.0.door.snapshot()
    }

    fn set_serving(&self, serving: Serving) {
        self.0.door.set_serving(serving);
    }

    fn connected(&self, device: &DeviceId) -> Option<Snapshot> {
        self.0.door.connected(device)
    }

    fn new_pairing_code(&self) -> Option<Snapshot> {
        self.0.door.new_pairing_code()
    }

    fn device(&self, token: &DeviceToken) -> Option<DeviceSummary> {
        self.0.door.device(token)
    }

    fn device_id(&self, token: &DeviceToken) -> Option<DeviceId> {
        self.0.door.device_id(token)
    }

    fn broadcast(&self) -> Broadcast {
        self.0.broadcast.clone()
    }

    fn shell(&self) -> &dyn Shell {
        self.0.shell.as_ref()
    }

    fn device_name(&self) -> Option<&str> {
        self.0.device_name.as_deref()
    }
}

/// The Host's Torrent engine: the real one when the shell found its program, and
/// one that refuses every torrent with a sentence when it did not, so a missing
/// file is a Stream that fails and never a Host that does not start.
///
/// The torrents directory is wiped first, before anything can hold it.
fn torrent_engine(local_data_dir: &Path, binary: Option<PathBuf>) -> Arc<dyn TorrentEngine> {
    let torrents = host_torrent::launch::torrents_dir(local_data_dir);
    if let Err(error) = host_torrent::launch::wipe(&torrents) {
        tracing::warn!(%error, torrents = %torrents.display(), "leftover torrents could not be removed");
    }

    match binary {
        Some(binary) => {
            tracing::info!(engine = %binary.display(), torrents = %torrents.display(), "the Torrent engine is available");
            Arc::new(host_torrent::ProcessTorrentEngine::new(
                host_torrent::Launch::new(binary, torrents),
            ))
        }
        None => {
            tracing::warn!(
                file = host_torrent::launch::ENGINE_FILE,
                "the Torrent engine is not beside the Host: torrents will not play"
            );
            Arc::new(host_core::NoTorrentEngine)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use host_core::{FixturePlayer, InMemorySecretStore, NoPreviewer};
    use host_wire::Surface;

    use super::*;

    /// A shell that keeps what it was shown.
    #[derive(Clone, Default)]
    struct Seen(Arc<Mutex<Vec<u64>>>);

    impl Shell for Seen {
        fn show(&self, snapshot: &Snapshot) {
            self.0.lock().unwrap().push(snapshot.revision);
        }
    }

    fn open(directory: &Path, shell: Seen) -> HostHandle {
        open_with(directory, shell, None)
    }

    fn open_with(directory: &Path, shell: Seen, limits: Option<DeviceLimits>) -> HostHandle {
        let parts = Parts {
            data_dir: directory.to_owned(),
            local_data_dir: directory.to_owned(),
            version: "0.0.0".to_owned(),
            device_name: None,
            secrets: Arc::new(InMemorySecretStore::default()),
            player: Arc::new(FixturePlayer::new()),
            previewer: Arc::new(NoPreviewer),
            torrent_engine: None,
            limits,
            modes: Vec::new(),
            clock: Arc::new(host_core::SystemClock),
        };
        HostHandle::open(parts, shell).unwrap()
    }

    #[test]
    fn opening_makes_the_store_in_the_data_directory_and_wipes_leftover_torrents() {
        let directory = tempfile::tempdir().unwrap();
        let torrents = host_torrent::launch::torrents_dir(directory.path());
        std::fs::create_dir_all(torrents.join("left")).unwrap();

        open(directory.path(), Seen::default());

        assert!(directory.path().join(DATABASE_FILE).is_file());
        assert!(!torrents.exists());
    }

    #[test]
    fn a_small_devices_limits_reach_the_host_and_a_computer_has_none() {
        let small = DeviceLimits::for_memory(1_000_000_000);
        let directory = tempfile::tempdir().unwrap();
        let computer = tempfile::tempdir().unwrap();

        let limited = open_with(directory.path(), Seen::default(), Some(small));

        assert_eq!(limited.snapshot().preferences.ceilings, Some(small));
        let free = open(computer.path(), Seen::default());
        assert_eq!(free.snapshot().preferences.ceilings, None);
    }

    #[test]
    fn a_remote_clients_change_reaches_the_shells_own_interface() {
        let directory = tempfile::tempdir().unwrap();
        let seen = Seen::default();
        let surface = wire::WireSurface(open(directory.path(), seen.clone()));

        surface.new_pairing_code();

        let revision = surface.0.snapshot().revision;
        assert_eq!(*seen.0.lock().unwrap(), [revision]);
    }
}
