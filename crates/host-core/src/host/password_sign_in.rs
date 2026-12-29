//! Signing in to Stremio by password, with the change lock released while
//! Stremio is asked (ADR-0022). A key is dropped only if a sign-in asked for
//! later has succeeded, or the account changed for another reason.

use std::sync::Arc;

use super::profiles::{read_owner, Owned};
use super::Host;
use crate::action::ActionError;
use crate::response::Response;
use crate::secret::StremioLogin;
use crate::stremio::{StremioApi, SyncError};

/// A sign-in planned under the lock. No `Debug`: it holds the password.
pub(crate) struct PasswordJob {
    ticket: u64,
    sign_ins: u64,
    code_ticket: u64,
    stremio: Arc<dyn StremioApi>,
    login: StremioLogin,
}

/// What Stremio answered. No `Debug`: it holds the key.
pub(crate) struct PasswordAnswered {
    ticket: u64,
    sign_ins: u64,
    code_ticket: u64,
    signed_in: Result<(String, Owned), SyncError>,
}

impl PasswordJob {
    /// The password is spent here: it goes to Stremio and is dropped.
    pub(crate) fn login(self) -> PasswordAnswered {
        let signed_in = self
            .stremio
            .login(&self.login.email, self.login.password.expose())
            .and_then(|key| {
                let owned = read_owner(self.stremio.as_ref(), &key)?;
                Ok((key, owned))
            });
        PasswordAnswered {
            signed_in,
            ticket: self.ticket,
            sign_ins: self.sign_ins,
            code_ticket: self.code_ticket,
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
            sign_ins: self.sign_ins,
            code_ticket: self.code_ticket,
            stremio,
            login,
        })
    }

    /// Keep the key, or say why not. A refusal is told as it came.
    pub(crate) fn finish_password_sign_in(
        &mut self,
        answered: PasswordAnswered,
    ) -> Result<Response, ActionError> {
        let (key, owned) = answered.signed_in.map_err(|error| ActionError::Sync {
            detail: error.to_string(),
        })?;
        let epoch = self.account_epoch;
        // Nothing moved the account since it was asked for, or only a sign-in
        // by password asked for before it.
        // A switch of profile moves no sign-in, and drops none.
        let stands = answered.sign_ins == self.sign_ins
            || self
                .password_kept
                .is_some_and(|(ticket, after)| after == self.sign_ins && ticket < answered.ticket);
        if !stands {
            // No error is read as signed in, so a Host left signed out says so.
            return if self.state.protection().stremio_held {
                Ok(Response::silent())
            } else {
                Err(ActionError::Sync {
                    detail: "The account was signed out while this sign-in was under way"
                        .to_owned(),
                })
            };
        }
        // A code asked for after this password is the later sign-in: its wait
        // goes on under the account this one makes.
        let code_started_since =
            self.code_ticket != answered.code_ticket && self.code_epoch == epoch;
        let response = self.sign_in(&key, owned)?;
        self.password_kept = Some((answered.ticket, self.sign_ins));
        if code_started_since {
            self.code_epoch = self.account_epoch;
        }
        Ok(response)
    }
}
