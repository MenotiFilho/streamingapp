//! The app shell: platform directories, logging, the store, the window, single
//! instance behaviour, the IPC commands, and the Player — and no rules.
//!
//! Nothing here decides anything: it resolves the platform directories, starts
//! the logs and the store, hands the Tauri IPC bridge to the Action surface, and
//! gives the Host a Player. Every mutation goes through `ipc::dispatch`, and
//! state comes back as Snapshots (ADR-0002).
//!
//! The one thing the shell does on its own is look at that Player and publish
//! where playback has got to: `host-core` holds no threads and no timers, so
//! the clock that turns "the picture moved on" into a Snapshot is the shell's
//! (ADR-0013).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account_copy;
mod data_file;
mod firewall;
#[cfg(target_os = "linux")]
mod gamepad;
mod ipc;
mod paths;
mod player;
mod wire;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use host_addon::{HttpFetcher, HttpStremio};
use host_core::{AddonProvider, Host};
use host_sqlite::SqliteStore;
use tauri::Manager;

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

/// The Host's Torrent engine: the real one when its binary is beside the Host's
/// executable, and one that refuses every torrent with a sentence when it is not,
/// so a missing file is a Stream that fails and never a Host that does not start.
///
/// The torrents directory is wiped first, before anything can hold it.
fn torrent_engine(local_data_dir: &Path) -> Arc<dyn host_core::TorrentEngine> {
    let torrents = host_torrent::launch::torrents_dir(local_data_dir);
    if let Err(error) = host_torrent::launch::wipe(&torrents) {
        tracing::warn!(%error, torrents = %torrents.display(), "leftover torrents could not be removed");
    }

    let binary = std::env::current_exe()
        .ok()
        .and_then(|executable| host_torrent::launch::locate(&executable, cfg!(debug_assertions)));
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

fn main() {
    let prepared = player::prepare();
    // Before the webview, which is when libmanette may first read its mappings.
    #[cfg(target_os = "linux")]
    let gamepads = gamepad::prepare();

    tauri::Builder::default()
        // First, so that a second launch is turned away before it touches the
        // database: two Hosts over one store must never happen.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            tracing::info!(?argv, cwd, "the Host is already running; focusing it");
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        // Back to the front, shown again included: what the account holds may
        // have moved. How often that is worth asking is the Host's (#554).
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(true) = event {
                if let Some(host) = window.try_state::<ipc::HostHandle>() {
                    host.came_back();
                }
            }
        })
        // The system's file dialog, for the Data file. Only Rust opens it: the
        // window has no permission of the plugin's.
        .plugin(tauri_plugin_dialog::init())
        .manage(data_file::Chosen::default())
        .invoke_handler(tauri::generate_handler![
            ipc::dispatch,
            ipc::snapshot,
            data_file::export_data,
            data_file::choose_data_file,
            data_file::import_data,
            data_file::forget_data_file,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let data_dir = paths::data_dir(&handle)?;
            let config_dir = paths::config_dir(&handle)?;
            let logs = host_logging::init(&data_dir)?;
            tracing::info!(
                version = env!("CARGO_PKG_VERSION"),
                data_dir = %data_dir.display(),
                config_dir = %config_dir.display(),
                log_file = %logs.path().display(),
                "the Host is starting",
            );

            let database = data_dir.join(paths::DATABASE_FILE);
            let store = SqliteStore::open(&database)?;
            tracing::info!(
                schema_version = store.schema_version()?,
                database = %database.display(),
                "the store is ready",
            );

            // Credentials live where the OS keeps them — or, where there is
            // no keyring to ask, in the owner-only file this makes. Which of
            // the two is the one the interface shows; the Host only ever says
            // what the store reports.
            let secrets = host_secret::open(&data_dir)?;
            tracing::info!(
                backend = secrets.backend().as_str(),
                "credentials are held through the secret store",
            );

            // The one Provider this Host is built with: the Stremio addon
            // protocol, over the one Fetcher. Which Addons it asks, and which
            // of them answers for an id, is the Host's decision above it.
            let fetcher: Arc<dyn host_core::Fetcher> = Arc::new(HttpFetcher::new());

            // And the one Player: mpv, in this process, with the picture put
            // where this platform can put it. A machine whose mpv will not start
            // still browses — the window says why nothing can play.
            let player: Arc<dyn host_core::Player> = match app
                .get_webview_window("main")
                .map(|window| player::start(&window, &prepared))
            {
                Some(Ok(player)) => player,
                Some(Err(error)) => {
                    tracing::error!(%error, "the Host has no Player: nothing will play");
                    Arc::new(player::NoPlayer::new(error.to_string()))
                }
                None => {
                    tracing::error!("the Host has no window: nothing will play");
                    Arc::new(player::NoPlayer::new("there is no window to play in"))
                }
            };
            tracing::info!(picture = ?player.picture(), "the Player is ready");

            // And the second, silent Player: a still of a moment the owner
            // points at, from a libmpv of its own that draws nowhere and plays
            // to nobody (ADR-0028). It answers nothing at all when its own mpv
            // will not start, so it is started whether or not the first one did
            // — a preview is decoration and a Host without one still plays.
            let previewer: Arc<dyn host_core::Previewer> =
                Arc::new(host_mpv::MpvPreviewer::start());

            // And the Torrent engine, the bundled Go program the Host starts on
            // the first torrent played (ADR-0042). What a Host killed mid-torrent
            // left on disk is removed first, whether or not a torrent is ever
            // played this run: nothing a torrent holds outlives its Stream.
            let torrent_engine = torrent_engine(&paths::local_data_dir(&handle)?);

            let stremio = Arc::new(HttpStremio::new());
            let host = Host::new(
                Arc::new(store),
                fetcher.clone(),
                secrets.into(),
                Arc::new(AddonProvider::new(fetcher)),
                player,
                Arc::new(host_core::SystemClock),
            )?
            .with_previewer(previewer)
            .with_torrent_engine(torrent_engine)
            .with_stremio(stremio)
            .with_account_copies(Arc::new(account_copy::DirectoryCopies(data_dir.clone())))
            // Tauri's version and not the crate's: a release sets only this one.
            .with_version(app.package_info().version.to_string());

            #[cfg(target_os = "linux")]
            gamepad::watch(gamepads);

            app.manage(ipc::HostHandle::new(host));
            // Held, not read: the guard inside keeps the log writer alive for as
            // long as the Host runs.
            app.manage(Mutex::new(logs));

            // Where remote clients reach the Host (#31): the wire server over the
            // one Action surface, the Snapshots it pushes, and the mDNS
            // announcement that saves typing an address. A machine that cannot
            // bind, or cannot announce itself, still browses — the window says so
            // and manual `host:port` is the fallback.
            let broadcast = host_wire::Broadcast::new();
            app.manage(broadcast.clone());
            let port_file = data_dir.join(paths::PORT_FILE);
            match wire::start(&handle, broadcast, &port_file) {
                // Held for as long as the Host runs: dropping it stops answering.
                Ok(server) => {
                    app.manage(server);
                }
                Err(error) => {
                    tracing::error!(
                        %error,
                        "the wire server could not start: no remote clients",
                    );
                }
            }

            // On open, remote progress newer than the local record is merged in
            // (#30). The same thread then runs the pushes and pulls that
            // changes queue, so a slow or unreachable Stremio blocks neither
            // the window nor any other client (#455).
            let sync_handle = handle.clone();
            std::thread::spawn(move || {
                let publish = |snapshot: Option<host_core::Snapshot>| {
                    if let Some(snapshot) = snapshot {
                        tracing::info!(
                            revision = snapshot.revision,
                            "account sync moved the state"
                        );
                        ipc::publish(&sync_handle, &[snapshot]);
                    }
                };
                publish(sync_handle.state::<ipc::HostHandle>().pull_remote());
                loop {
                    std::thread::sleep(BACKGROUND);
                    loop {
                        let synced = sync_handle.state::<ipc::HostHandle>().sync();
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
            let clock = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(SAMPLE);
                let sampled = clock.state::<ipc::HostHandle>().sample();
                if let Some(snapshot) = sampled {
                    tracing::debug!(revision = snapshot.revision, "playback moved on");
                    ipc::publish(&clock, &[snapshot]);
                }
            });

            // The Host's background queue. A stale Title answers its cached
            // copy at once and is refreshed here, outside the change lock; a
            // refresh that changed the Title reaches the client that asked
            // (ADR-0038 §2). A read-ahead that changed Continue watching
            // publishes the Snapshot that moves the card on (#277).
            // `host-core` holds no threads, so the shell drains it, the way it
            // samples the Player.
            let background = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(BACKGROUND);
                loop {
                    let drained = background.state::<ipc::HostHandle>().drain();
                    if let Some(snapshot) = drained.snapshot {
                        tracing::debug!(
                            revision = snapshot.revision,
                            "a background read moved Continue watching"
                        );
                        ipc::publish(&background, &[snapshot]);
                    }
                    if drained.ran == 0 {
                        break;
                    }
                    tracing::debug!(jobs = drained.ran, "the background queue ran");
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the Host cannot start")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // What the Host did, not what it hoped: `account` is false with
                // no Stremio account signed in, or when the pushes owed to it
                // did not finish in the bounded wait (#455).
                let account = app.state::<ipc::HostHandle>().shutdown();
                tracing::info!(account, "the Host is exiting; the last position is saved");
            }
        });
}
