//! The picture inside the Host's window, on Wayland (ADR-0046).
//!
//! Wayland has no `wid`: a program cannot hand its window to another, so mpv
//! always opens one of its own. What it does allow is for one connection to
//! stack its own surfaces, and that is what this crate arranges. GTK and mpv
//! both connect to a proxy inside the Host, which speaks to the compositor over
//! *one* connection, and mpv's window becomes a layer of the Host's, below the
//! interface — the shape Windows has with a child window.
//!
//! mpv still owns its swapchain and presents it itself (ADR-0003): frames and
//! colour metadata go through here as the messages they are and are never drawn,
//! copied or read, which is what keeps HDR passthrough.
//!
//! - [`arranging`] decides what to ask of the compositor and when. Pure.
//! - [`choosing`] decides whether this session can have this at all. Pure.
//! - `proxy` is the plumbing: sockets, a thread, and Wayland objects.
#![cfg(target_os = "linux")]

pub mod arranging;
pub mod choosing;
mod proxy;
mod sockets;

pub use arranging::Rect;
pub use proxy::{start, EmbedError, Embedding};
