//! Signing in to Stremio by password, with the change lock released while
//! Stremio is asked (ADR-0022). As a sign-in by code (ADR-0059), a key is kept
//! only if the account and the newest request are the ones it was asked under.

use std::sync::Arc;

use super::Host;
use crate::action::ActionError;
use crate::response::Response;
use crate::secret::StremioLogin;
use crate::stremio::{StremioApi, SyncError};

/// A sign-in planned under the lock. No `Debug`: it holds the password.
pub(crate) struct PasswordJob {
    ticket: u64,
    account_epoch: u64,
    stremio: Arc<dyn StremioApi>,
    login: StremioLogin,
}

/// What Stremio answered. No `Debug`: it holds the key.
pub(crate) struct PasswordAnswered {
    ticket: u64,
    account_epoch: u64,
    key: Result<String, SyncError>,
}

impl PasswordJob {
    /// The password is spent here: it goes to Stremio and is dropped.
    pub(crate) fn login(self) -> PasswordAnswered {
        PasswordAnswered {
            key: self
                .stremio
                .login(&self.login.email, self.login.password.expose()),
            ticket: self.ticket,
            account_epoch: self.account_epoch,
        }
    }
}

impl Host {
    pub(crate) fn plan_password_sign_in(
        &mut self,
        login: StremioLogin,
    ) -> Result<PasswordJob, ActionError> {
        let stremio = self.stremio.clone().ok_or(ActionError::SyncUnavailable)?;
        self.sign_in_ticket += 1;
        Ok(PasswordJob {
            ticket: self.sign_in_ticket,
            account_epoch: self.account_epoch,
            stremio,
            login,
        })
    }

    /// Keep the key. A refusal is told as it came; a key that something else
    /// has overtaken is answered with nothing.
    pub(crate) fn finish_password_sign_in(
        &mut self,
        answered: PasswordAnswered,
    ) -> Result<Response, ActionError> {
        let key = answered.key.map_err(|error| ActionError::Sync {
            detail: error.to_string(),
        })?;
        if answered.ticket != self.sign_in_ticket || answered.account_epoch != self.account_epoch {
            return Ok(Response::silent());
        }
        let change = self.keep_stremio_key(&key)?;
        self.commit(change, None)
    }
}
