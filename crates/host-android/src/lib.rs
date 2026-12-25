//! The Host inside the Android app (ADR-0057 §1, ADR-0058 §1): Actions in,
//! Responses and Snapshots out, as JSON, and Media3 on the Java side as the
//! Player.
//!
//! A shell over `host-shell` like the desktop's. Everything here but `java` is
//! plain Rust that the building machine compiles and tests; `java` translates
//! JNI into [`Bridge`] and holds the crate's only `unsafe`.

pub mod bridge;
pub mod command;
pub mod config;
#[cfg(target_os = "android")]
mod java;
pub mod player;
pub mod report;

pub use bridge::{Bridge, Callbacks};
