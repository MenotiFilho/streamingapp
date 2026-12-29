//! Signing in to Stremio by code (ADR-0059 §1).
//!
//! Both calls to Stremio run with the change lock released: the one that gets a
//! code, and each read of it, which the Host's clock drives. A wait is judged
//! again when its answer comes back, so a key for a wait that has ended is
//! dropped.

use std::sync::Arc;

use super::profiles::{read_owner, Owned};
use super::Host;
use crate::action::ActionError;
use crate::response::{Answer, Response, StremioCode};
use crate::snapshot::Snapshot;
use crate::stremio::{CodeRead, SignInCode, StremioApi, SyncError};

/// How often the Host asks whether the code was approved.
const READ_EVERY_MS: i64 = 3_000;

/// How long it keeps asking. Ours: Stremio gives one answer for "not yet" and
/// "expired".
const WAIT_SECONDS: u64 = 300;

/// The sign-in by code under way.
pub(crate) struct CodeWait {
    code: String,
    deadline: i64,
    next_read: i64,
    reading: bool,
}

/// A start planned under the lock, to be asked of Stremio without it.
pub(crate) struct CodeJob {
    ticket: u64,
    stremio: Arc<dyn StremioApi>,
}

pub(crate) struct CodeCreated {
    ticket: u64,
    code: Result<SignInCode, SyncError>,
}

impl CodeJob {
    pub(crate) fn create(self) -> CodeCreated {
        CodeCreated {
            code: self.stremio.create_code(),
            ticket: self.ticket,
        }
    }
}

/// One read that is due.
pub(crate) struct CodePoll {
    ticket: u64,
    code: String,
    stremio: Arc<dyn StremioApi>,
}

pub(crate) struct CodePolled {
    ticket: u64,
    read: Polled,
}

/// What one read found. No `Debug`: it holds the key.
enum Polled {
    /// Not approved, or Stremio was out of reach: ask again.
    Waiting,
    Approved(String, Box<Owned>),
    /// Approved, and Stremio will not say for whom: nothing is kept.
    Refused,
}

impl CodePoll {
    pub(crate) fn read(self) -> CodePolled {
        let read = match self.stremio.read_code(&self.code) {
            Ok(CodeRead::Approved(key)) => match read_owner(self.stremio.as_ref(), &key) {
                Ok(owned) => Polled::Approved(key, Box::new(owned)),
                Err(SyncError::Unreachable { .. }) => Polled::Waiting,
                Err(_) => Polled::Refused,
            },
            Ok(CodeRead::NotYet) => Polled::Waiting,
            Err(_) => {
                tracing::debug!("the sign-in code could not be read");
                Polled::Waiting
            }
        };
        CodePolled {
            read,
            ticket: self.ticket,
        }
    }
}

impl Host {
    /// Take a start: the wait before it is over from here.
    pub(crate) fn plan_code(&mut self) -> Result<CodeJob, ActionError> {
        let stremio = self.stremio.clone().ok_or(ActionError::SyncUnavailable)?;
        self.end_code_wait();
        // A sign-in or sign-out from here ends it.
        self.code_epoch = self.account_epoch;
        Ok(CodeJob {
            ticket: self.code_ticket,
            stremio,
        })
    }

    /// Begin waiting on the code Stremio issued, and answer it. A start that
    /// something else has overtaken is answered with nothing.
    pub(crate) fn finish_code(&mut self, created: CodeCreated) -> Result<Response, ActionError> {
        if created.ticket != self.code_ticket || self.code_epoch != self.account_epoch {
            return Ok(Response::silent());
        }
        let SignInCode { code, link } = created.code.map_err(|error| ActionError::Sync {
            detail: error.to_string(),
        })?;
        let now = self.clock.now_millis();
        self.code_wait = Some(CodeWait {
            code: code.clone(),
            deadline: now + WAIT_SECONDS as i64 * 1_000,
            next_read: now + READ_EVERY_MS,
            reading: false,
        });
        Ok(Response::answered(Answer::StremioCode(StremioCode {
            code,
            link,
            wait_seconds: WAIT_SECONDS,
        })))
    }

    /// End the wait, and whatever is still being asked for it.
    pub(crate) fn end_code_wait(&mut self) {
        self.code_ticket += 1;
        self.code_wait = None;
    }

    /// The read the clock owes now, if any; one at a time.
    pub(crate) fn due_code_read(&mut self) -> Option<CodePoll> {
        self.drop_ended_code_wait();
        let now = self.clock.now_millis();
        let wait = self.code_wait.as_mut()?;
        if wait.reading || now < wait.next_read {
            return None;
        }
        wait.reading = true;
        Some(CodePoll {
            ticket: self.code_ticket,
            code: wait.code.clone(),
            stremio: self.stremio.clone()?,
        })
    }

    /// Fold one read in: an approval is kept as a password sign-in's key is.
    pub(crate) fn finish_code_read(&mut self, polled: CodePolled) -> Option<Snapshot> {
        self.drop_ended_code_wait();
        if polled.ticket != self.code_ticket {
            return None;
        }
        let wait = self.code_wait.as_mut()?;
        let (key, owned) = match polled.read {
            Polled::Approved(key, owned) => (key, *owned),
            // A network that hiccups does not end the wait.
            Polled::Waiting => {
                wait.reading = false;
                wait.next_read = self.clock.now_millis() + READ_EVERY_MS;
                return None;
            }
            Polled::Refused => {
                self.end_code_wait();
                tracing::warn!("the approved sign-in was not kept: its owner is not known");
                return None;
            }
        };
        self.end_code_wait();
        // Nobody is waiting for an Action here, so a refusal is only logged: the
        // client learns of it as it does of a code nobody approved.
        match self.sign_in(&key, owned) {
            Ok(mut response) => response.snapshots.pop(),
            Err(error) => {
                tracing::warn!(kind = error.kind(), "the approved sign-in was not kept");
                None
            }
        }
    }

    fn drop_ended_code_wait(&mut self) {
        let now = self.clock.now_millis();
        let ended = self
            .code_wait
            .as_ref()
            .is_some_and(|wait| now >= wait.deadline || self.code_epoch != self.account_epoch);
        if ended {
            self.end_code_wait();
        }
    }
}
