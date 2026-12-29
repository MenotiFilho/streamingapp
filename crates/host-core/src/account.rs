//! What Settings shows of the Stremio account (ADR-0059 §4): the answer to the
//! client that asked, and never part of a Snapshot.

use std::fmt;

use serde::Serialize;
use url::Url;

use crate::action::ActionError;
use crate::stremio::{AccountUser, SyncError};

/// The longest name or e-mail passed on to a client, in characters.
const LONGEST_TEXT: usize = 200;
const LONGEST_AVATAR: usize = 2048;

/// The answer to `Action::StremioAccount`.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StremioAccount {
    /// The name of the profile the key is for. Stremio's account has no other.
    pub name: Option<String>,
    /// Only where there is no name.
    pub email: Option<String>,
    /// An `https` address, or none.
    pub avatar: Option<String>,
    pub additional_profile: bool,
}

impl fmt::Debug for StremioAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StremioAccount([REDACTED])")
    }
}

impl StremioAccount {
    pub(crate) fn of(user: AccountUser) -> Self {
        let name = user.profile_name.as_deref().and_then(text);
        let email = match name {
            Some(_) => None,
            None => user.email.as_deref().and_then(text),
        };
        Self {
            name,
            email,
            avatar: user.avatar.as_deref().and_then(avatar),
            additional_profile: user.additional_profile,
        }
    }
}

/// The refusal of a read that failed. Stremio's own words may quote the account,
/// so only the one a client has to tell apart is passed on (ADR-0029 §6).
pub(crate) fn refusal(error: &SyncError) -> ActionError {
    let detail = match error {
        SyncError::Refused { detail } if detail.contains("Session does not exist") => {
            "Session does not exist"
        }
        SyncError::Refused { .. } => "Stremio refused the request",
        SyncError::Unreachable { .. } => "Stremio could not be reached",
        SyncError::Malformed { .. } => "Stremio answered something unreadable",
    };
    ActionError::Sync {
        detail: detail.to_owned(),
    }
}

fn text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.chars().take(LONGEST_TEXT).collect())
}

/// The address comes from outside: `https`, short, or no picture at all.
pub(crate) fn avatar(raw: &str) -> Option<String> {
    let url = (raw.len() <= LONGEST_AVATAR)
        .then(|| Url::parse(raw.trim()).ok())
        .flatten()?;
    (url.scheme() == "https" && url.host_str().is_some()).then(|| url.into())
}
