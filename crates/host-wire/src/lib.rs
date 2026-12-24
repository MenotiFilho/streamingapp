//! The Host's wire server: the one Action surface, reached from another device.
//!
//! A **remote client** is the Host's window's equal: it reaches the same Action
//! surface through a versioned WebSocket, is judged by a **device token** rather
//! than by being the Host's own process, and is told the same **Snapshots**. What
//! is here is the transport and the pairing that lets a device in; the surface
//! itself — and the codec that spells it — live in [`host_core`], because they
//! are the Host's vocabulary and this crate only moves them over a socket
//! (ADR-0002, ADR-0008).
//!
//! ```
//! use std::net::SocketAddr;
//!
//! use host_core::{Action, DeviceToken, Response, RevisionSink, Snapshot};
//! use host_wire::{Broadcast, Server, Surface};
//!
//! // The app shell's implementation; a test's is the same six methods over a
//! // real `Host`.
//! struct Echo;
//! impl Surface for Echo {
//!     fn dispatch(
//!         &self,
//!         _action: Action,
//!         _revisions: std::sync::Arc<dyn RevisionSink>,
//!     ) -> Result<Response, host_core::ActionError> {
//!         unimplemented!("the shell's implementation drives the Host")
//!     }
//!     fn device(&self, _token: &DeviceToken) -> Option<host_core::DeviceSummary> { None }
//!     fn device_id(&self, _token: &DeviceToken) -> Option<host_core::DeviceId> { None }
//!     fn snapshot(&self) -> Snapshot { unimplemented!("the shell's implementation reads the Host") }
//!     fn connected(&self, _device: &host_core::DeviceId) {}
//!     fn new_pairing_code(&self) {}
//! }
//!
//! let broadcast = Broadcast::new();
//! let server = Server::start(
//!     std::sync::Arc::new(Echo),
//!     broadcast,
//!     "127.0.0.1:0".parse::<SocketAddr>()?,
//! )?;
//! assert_ne!(server.address().port(), 0);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod address;
mod discovery;
mod http;
mod limits;
mod origin;
mod remote;
mod remote_page;
mod server;

pub use address::{choose, lan_addresses, Interface};
pub use discovery::{
    host_name, service, Advertisement, Discovery, DiscoveryError, Mdns, NoDiscovery, SERVICE_TYPE,
};
pub use limits::{CONNECTIONS, CONNECTIONS_PER_ADDRESS};
pub use server::{
    Broadcast, Server, Subscription, Surface, DEFAULT_PORT, QUESTION_QUEUE, QUESTION_WORKERS,
};
