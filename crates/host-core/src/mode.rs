//! The mode of a TV's Host (ADR-0056 §2): Full mode or Receiver mode.
//!
//! The shell says which modes it has, so that a choice that does nothing is
//! never offered. A computer's shell has none.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Full,
    Receiver,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Receiver => "receiver",
        }
    }
}

/// A mode this Host does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{detail}")]
pub struct InvalidMode {
    pub detail: String,
}

impl std::str::FromStr for Mode {
    type Err = InvalidMode;

    fn from_str(word: &str) -> Result<Self, InvalidMode> {
        [Self::Full, Self::Receiver]
            .into_iter()
            .find(|mode| mode.as_str() == word)
            .ok_or_else(|| InvalidMode {
                detail: format!("{word:?} is not a mode"),
            })
    }
}

/// The modes this Host has, and the one it is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModeSnapshot {
    pub offered: Vec<Mode>,
    /// `None` until somebody chooses among two.
    pub chosen: Option<Mode>,
}

impl ModeSnapshot {
    /// Nothing on a Host with no modes. A single mode is the mode; a held one
    /// the shell no longer offers is not.
    pub(crate) fn of(offered: &[Mode], held: Option<Mode>) -> Option<Self> {
        let chosen = match offered {
            [] => return None,
            [only] => Some(*only),
            _ => held.filter(|mode| offered.contains(mode)),
        };
        Some(Self {
            offered: offered.to_vec(),
            chosen,
        })
    }

    /// Refuse a mode the shell did not offer.
    pub(crate) fn check(offered: &[Mode], mode: Mode) -> Result<(), InvalidMode> {
        if offered.contains(&mode) {
            return Ok(());
        }
        Err(InvalidMode {
            detail: if offered.is_empty() {
                "this Host has no modes".to_owned()
            } else {
                "this device does not offer that mode".to_owned()
            },
        })
    }
}
