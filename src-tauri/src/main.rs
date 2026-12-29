//! The app shell: platform directories, logging, the window, single instance
//! behaviour, the IPC commands, and the Player — and no rules.
//!
//! Nothing here decides anything: it resolves the platform directories, starts
//! the logs, hands the Tauri IPC bridge to the Action surface, and gives the
//! Host a Player. Every mutation goes through `ipc::dispatch`, and state comes
//! back as Snapshots (ADR-0002). The Host's assembly, its clock and the wire are
//! `host-shell`'s, which every shell over the Host shares (ADR-0058 §2).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data_file;
mod firewall;
#[cfg(target_os = "linux")]
mod gamepad;
mod ipc;
mod paths;
mod player;

use std::sync::{Arc, Mutex};

use host_shell::{HostHandle, Parts};
use tauri::Manager;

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
                if let Some(host) = window.try_state::<HostHandle>() {
                    host.came_back();
                }
            }
        })
        // The system's file dialog, for the Data file. Only Rust opens it: the
        // window has no permission of the plugin's.
        .plugin(tauri_plugin_dialog::init())
        .manage(data_file::Chosen::default())
        .manage(<data_file::Exporting>::default())
        .invoke_handler(tauri::generate_handler![
            ipc::dispatch,
            ipc::snapshot,
            data_file::begin_export,
            data_file::check_export_pin,
            data_file::forget_export,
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

            // Credentials live where the OS keeps them — or, where there is
            // no keyring to ask, in the owner-only file this makes. Which of
            // the two is the one the interface shows; the Host only ever says
            // what the store reports.
            let secrets = host_secret::open(&data_dir)?;
            tracing::info!(
                backend = secrets.backend().as_str(),
                "credentials are held through the secret store",
            );

            // The one Player: mpv, in this process, with the picture put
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

            let torrent_engine = std::env::current_exe().ok().and_then(|executable| {
                host_torrent::launch::locate(&executable, cfg!(debug_assertions))
            });

            let parts = Parts {
                local_data_dir: paths::local_data_dir(&handle)?,
                data_dir,
                // Tauri's version and not the crate's: a release sets only this one.
                version: app.package_info().version.to_string(),
                // The machine's own name on Windows, and none elsewhere. There
                // the machine's `.local` name is already answered for by the
                // system (Avahi, Bonjour), with every address the machine has, a
                // container bridge's among them, and that is not one to send a
                // phone to.
                device_name: std::env::var("COMPUTERNAME").ok(),
                secrets: secrets.into(),
                player,
                previewer,
                torrent_engine,
                // A computer keeps every default and every bound.
                limits: None,
                modes: Vec::new(),
                clock: std::sync::Arc::new(host_core::SystemClock),
            };
            let host = HostHandle::open(parts, ipc::Desktop::new(handle.clone()))?;

            #[cfg(target_os = "linux")]
            gamepad::watch(gamepads);

            app.manage(host.clone());
            // Held, not read: the guard inside keeps the log writer alive for as
            // long as the Host runs.
            app.manage(Mutex::new(logs));

            // A machine that cannot bind still browses — the window says so and
            // manual `host:port` is the fallback.
            match host.serve() {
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

            host.run();

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the Host cannot start")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // What the Host did, not what it hoped: `account` is false with
                // no Stremio account signed in, or when the pushes owed to it
                // did not finish in the bounded wait (#455).
                let account = app.state::<HostHandle>().shutdown();
                tracing::info!(account, "the Host is exiting; the last position is saved");
            }
        });
}
