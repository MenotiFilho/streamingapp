//! Whether a TV app left off screen has been away long enough to ask who is
//! watching again (ADR-0063 §2).

use serde::{Deserialize, Serialize};

/// How long with no client acting closes the profile.
const AWAY_MS: i64 = 30 * 60_000;

/// A moment on the clock that counts since the device started, sleep
/// included, which no network sets. `boot` tells one start from another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moment {
    pub boot: i64,
    pub millis: i64,
}

/// What a [`crate::Clock`] says of that moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinceBoot {
    /// A computer, which asks only at its start.
    Unused,
    /// A TV whose clock could not be read: closed.
    Unread,
    At(Moment),
}

impl SinceBoot {
    pub(crate) fn moment(self) -> Option<Moment> {
        match self {
            Self::At(moment) => Some(moment),
            Self::Unused | Self::Unread => None,
        }
    }
}

/// A moment missing, of another start or behind the one kept is time enough.
pub(crate) fn gone(quiet: Option<Moment>, now: Option<Moment>) -> bool {
    match (quiet, now) {
        (Some(quiet), Some(now)) if quiet.boot == now.boot && now.millis >= quiet.millis => {
            now.millis - quiet.millis >= AWAY_MS
        }
        _ => true,
    }
}
