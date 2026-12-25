//! The window's bridge to the one Action surface.
//!
//! This module is a translator and nothing else. It parses the envelope the
//! window sent, hands the Action to the Host, and publishes the Snapshots that
//! came back. It decides nothing, so the window has no capability a remote
//! client could not have (ADR-0002). The wire's bridge is `host-shell`'s, and
//! publishing is one place for both.

use std::net::Ipv4Addr;
use std::sync::Arc;

use host_core::{Action, ActionError, Answer, Response, RevisionSink, Snapshot};
use host_shell::{HostHandle, Shell};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::firewall;

/// The event the Host publishes Snapshots on. A client listens, and never polls
/// for state it changed itself.
pub const SNAPSHOT_EVENT: &str = "host://snapshot";

/// The event the Host delivers a revised Answer on: a stale Title's background
/// refresh landed and differs (ADR-0038 §2). It goes to the window that asked,
/// and is not a Snapshot: the window swaps it in only while that Title is open.
pub const REVISION_EVENT: &str = "host://revision";

/// What the desktop does that `host-shell` cannot: tell the window, and read
/// the machine's firewall.
pub struct Desktop {
    app: AppHandle,
}

impl Desktop {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl Shell for Desktop {
    fn show(&self, snapshot: &Snapshot) {
        if let Err(error) = self.app.emit(SNAPSHOT_EVENT, snapshot) {
            // The window that asked may be closing, or reloading. There is nobody
            // left to tell, and nothing the Host should undo over it.
            tracing::warn!(%error, "no window took the Snapshot");
        }
    }

    fn firewall_command(&self, ips: &[Ipv4Addr], port: u16) -> Option<String> {
        firewall::command(ips, port)
    }
}

/// The state as it stands — what a window that has just loaded is owed.
#[tauri::command]
pub fn snapshot(host: tauri::State<'_, HostHandle>) -> Snapshot {
    host.snapshot()
}

/// Take an Action, publish what changed, and answer the caller.
///
/// The envelope arrives as raw JSON and is parsed by the Host's own surface, so a
/// malformed one comes back in the Host's vocabulary (`malformed`,
/// `unsupported_version`, …) rather than as an IPC deserialization error.
///
/// This one runs off the main thread: taking an Action can mean fetching an
/// Addon's manifest or a page of one of its catalogs, and the window must not
/// freeze on someone else's server. The Host is reached through the `AppHandle`
/// rather than a borrowed `State`, because a command defined this way may not
/// hold a borrow across the thread it runs on.
///
/// The Snapshots go to every window; the answer is returned to the one that
/// asked, because browsing is a client's own business (ADR-0005).
#[tauri::command(async)]
pub fn dispatch(app: AppHandle, envelope: Value) -> Result<Response, ActionError> {
    let action: Action = Action::parse_value(&envelope)?;
    let host = app.state::<HostHandle>();
    let revisions: Arc<dyn RevisionSink> = Arc::new(WindowRevisions { app: app.clone() });
    let response = host.dispatch_asking(action, Some(revisions))?;

    host.publish(&response.snapshots);

    Ok(response)
}

/// The window's way to be told a revised Answer after its Reply.
///
/// The Host's own window is one client, so "the client that asked" is always
/// this window. A revision is an Answer and not a Snapshot (ADR-0038 §2,
/// ADR-0005): it rides its own event, and the window ignores it unless that
/// Title is still open.
struct WindowRevisions {
    app: AppHandle,
}

impl RevisionSink for WindowRevisions {
    fn revise(&self, answer: Answer) {
        if let Err(error) = self.app.emit(REVISION_EVENT, answer) {
            // The window that asked may be closing or reloading. There is nobody
            // left to tell, and nothing the Host should undo over it.
            tracing::debug!(%error, "no window took the revised Answer");
        }
    }
}
