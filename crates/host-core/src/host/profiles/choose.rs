//! Choosing who is watching (ADR-0063 §2). Stremio is asked with the change
//! lock released, and what it answered is judged again under it.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::super::account::Reach;
use super::super::play::Planned;
use super::{identify, listed, Host, Owned};
use crate::action::ActionError;
use crate::profile::ProfileId;
use crate::response::Response;
use crate::secret::{CredentialKind, Pin, SecretStore};
use crate::stremio::{ListedProfile, ProfileAuthError, ProfileList, StremioApi, SyncError};

#[derive(Default)]
pub(crate) struct Choosing {
    /// The profile chosen last: only its answer is applied.
    wanted: Option<ProfileId>,
    /// Those Stremio is being asked about: never twice at once, so that a press
    /// repeated is not a second PIN try.
    checking: BTreeSet<ProfileId>,
}

/// The account's list to read. No `Debug`: it holds keys.
pub(crate) struct ListJob {
    stremio: Arc<dyn StremioApi>,
    /// Any of the account's keys reads the list; tried in turn. Read from
    /// these with the lock released.
    secrets: Arc<dyn SecretStore>,
    slots: Vec<CredentialKind>,
    sign_ins: u64,
}

pub(crate) struct ListRead {
    sign_ins: u64,
    read: Read,
}

enum Read {
    Listed(ProfileList),
    Offline,
    /// Refused or unreadable: the last list stands.
    Unread,
}

impl ListJob {
    /// Also whether Stremio refused the first key.
    fn ask(&self) -> (Read, bool) {
        let mut first_refused = false;
        let keys = self
            .slots
            .iter()
            .filter_map(|slot| self.secrets.read(*slot).ok().flatten());
        for (index, key) in keys.enumerate() {
            match self.stremio.profiles(&key) {
                Ok(list) => return (Read::Listed(list), first_refused),
                Err(SyncError::Unreachable { .. }) => return (Read::Offline, first_refused),
                Err(error) => {
                    first_refused |= index == 0 && matches!(error, SyncError::Refused { .. });
                }
            }
        }
        (Read::Unread, first_refused)
    }

    pub(crate) fn read(self) -> ListRead {
        ListRead {
            read: self.ask().0,
            sign_ins: self.sign_ins,
        }
    }
}

/// One choice, with everything it takes off the lock. No `Debug`: it holds the
/// PIN and keys.
pub(crate) struct ChooseJob {
    profile: ProfileId,
    main: ProfileId,
    pin: Option<Pin>,
    list: ListJob,
    main_key: Option<String>,
    has_key: bool,
    used_here: bool,
    had_pin: bool,
}

/// How a choice came out. No `Debug`: it holds a key.
pub(crate) struct Choice {
    profile: ProfileId,
    list: ListRead,
    /// The new key, where Stremio was asked to let the profile in.
    entered: Result<Option<String>, ActionError>,
    main_key_dead: bool,
}

impl ChooseJob {
    /// The PIN is spent here: it goes to Stremio once, at most, and is dropped.
    pub(crate) fn resolve(self) -> Choice {
        // The profile's own key is the first asked, where it holds one: one
        // Stremio refuses is as good as none, and is asked for again.
        let (read, own_refused) = self.list.ask();
        let has_key = self.has_key && !own_refused;
        let offline = matches!(read, Read::Offline);
        // An odd list takes no profile away and no PIN off one, but may add one.
        let (has_pin, gone) = match &read {
            Read::Listed(list) => {
                let found = list.profiles.iter().find(|held| held.id == self.profile);
                let asks = found.map(ListedProfile::asks_pin);
                match list.main == self.main && names(list, self.main) {
                    true => (asks.unwrap_or(self.had_pin), found.is_none()),
                    false => (self.had_pin || asks == Some(true), false),
                }
            }
            _ => (self.had_pin, false),
        };
        let mut main_key_dead = false;
        // With no new key to be had, one known to ask no PIN and used here
        // opens on what the device holds; its own key is all it sends.
        let on_the_device = !has_pin && self.used_here;
        let no_new_key = || match on_the_device {
            true => Ok(None),
            false => Err(ActionError::SignInAgainToSwitch),
        };
        let entered = if gone {
            Err(ActionError::UnknownProfile)
        } else if !has_pin && has_key {
            match offline && !self.used_here {
                true => Err(ActionError::ProfileNeedsInternet),
                false => Ok(None),
            }
        } else if has_pin && self.pin.is_none() {
            Err(ActionError::PinNeeded)
        } else if offline {
            Err(ActionError::ProfileNeedsInternet)
        } else if let Some(main_key) = &self.main_key {
            let pin = self.pin.as_ref().filter(|_| has_pin);
            let stremio = &self.list.stremio;
            match stremio.authenticate_profile(main_key, self.profile, pin) {
                // The adapter already refuses a session for anybody else.
                Ok(session) => Ok(Some(session.auth_key)),
                Err(ProfileAuthError::Unreachable) => Err(ActionError::ProfileNeedsInternet),
                // A refusal says nothing of why: main's key is asked about
                // apart, so a dead one is not told as a wrong PIN.
                _ => {
                    main_key_dead =
                        matches!(stremio.profiles(main_key), Err(SyncError::Refused { .. }));
                    match (main_key_dead, pin) {
                        (true, _) => no_new_key(),
                        (false, Some(_)) => Err(ActionError::PinNotAccepted),
                        (false, None) => Err(ActionError::ProfileNotEntered),
                    }
                }
            }
        } else {
            no_new_key()
        };
        Choice {
            profile: self.profile,
            list: ListRead {
                read,
                sign_ins: self.list.sign_ins,
            },
            entered,
            main_key_dead,
        }
    }
}

fn names(list: &ProfileList, profile: ProfileId) -> bool {
    list.profiles.iter().any(|held| held.id == profile)
}

/// What a start and a return owe, with the lock released: whose the key is,
/// where a crash left that unsaid, then the list. Answers whether anything a
/// client sees moved.
pub(crate) fn relist(mut host: impl Reach) -> bool {
    let identified = identify(&mut host, false);
    let listed = host.reach(|host| host.open_list_job()).is_some_and(|job| {
        let read = job.read();
        host.reach(|host| host.take_list(read))
    });
    identified || listed
}

/// Why the account's list could not be read now.
pub(in crate::host) enum Unread {
    Offline,
    /// The signed-in key is refused.
    Refused,
    Changed,
}

/// Read the list as Stremio has it now, with main's key, for what may not go
/// by the last one.
pub(in crate::host) fn fresh_list(host: &mut impl Reach) -> Result<(), Unread> {
    let job = host
        .reach(|host| host.list_job(Some(CredentialKind::StremioAuthKey)))
        .ok_or(Unread::Offline)?;
    let (read, main_refused) = job.ask();
    if main_refused {
        return Err(Unread::Refused);
    }
    if !matches!(read, Read::Listed(_)) {
        return Err(Unread::Offline);
    }
    let sign_ins = job.sign_ins;
    host.reach(|host| {
        if sign_ins != host.sign_ins {
            return Err(Unread::Changed);
        }
        if host.take_list(ListRead { sign_ins, read }) {
            host.owe_snapshot();
        }
        Ok(())
    })
}

impl Host {
    fn open_list_job(&self) -> Option<ListJob> {
        let open = self.profiles.open.map(|open| self.profiles.key_of(open));
        self.list_job(open)
    }

    /// `None` with no list to keep fresh, or no key to read it with.
    fn list_job(&self, first: Option<CredentialKind>) -> Option<ListJob> {
        let signed_in = self.state.protection().stremio_held;
        if !signed_in || !self.profiles.owner_known || self.profiles.list.is_empty() {
            return None;
        }
        // `first`, where it is held; main's and the rest after.
        let slots: Vec<CredentialKind> = first
            .into_iter()
            .chain(
                self.profiles
                    .key_slots()
                    .into_iter()
                    .filter(|slot| Some(*slot) != first),
            )
            .collect();
        Some(ListJob {
            stremio: self.stremio.clone()?,
            secrets: self.secrets.clone(),
            slots,
            sign_ins: self.sign_ins,
        })
    }

    pub(crate) fn take_relist(&mut self) -> bool {
        self.shared.background().take_relist()
    }

    pub(crate) fn plan_profiles_opened(&self) -> Planned {
        // Nobody is pulled for while closed, so this is what asks again.
        if !self.profiles.owner_known {
            self.shared.background().owe_relist();
        }
        match self.open_list_job() {
            Some(job) => Planned::Profiles(Box::new(job)),
            None => Planned::Done(Response::silent()),
        }
    }

    pub(crate) fn finish_profiles_opened(&mut self, read: ListRead) -> Response {
        match self.take_list(read) {
            true => Response::changed(vec![self.snapshot()], None),
            false => Response::silent(),
        }
    }

    /// Keep what a read found, and answer whether anything a client sees moved.
    fn take_list(&mut self, read: ListRead) -> bool {
        let ListRead {
            sign_ins,
            read: Read::Listed(list),
        } = read
        else {
            return false;
        };
        if sign_ins != self.sign_ins {
            return false;
        }
        let before = self.profiles.list.clone();
        let mut read = listed(list.main, &list);
        // Another profile's key cannot see the account's picture: what was
        // known of it stands.
        if list.asked_by_additional_profile() {
            let kept = before.iter().find(|held| held.main);
            for main in read.iter_mut().filter(|one| one.main) {
                main.picture = main
                    .picture
                    .take()
                    .or_else(|| kept.and_then(|held| held.picture.clone()));
            }
        }
        let moved = self.keep_list(Owned {
            main: list.main,
            profile: list.main,
            picture: super::account_picture(&list),
            list: Some(read),
        });
        let changed = moved || before != self.profiles.list;
        if changed {
            self.revision += 1;
        }
        changed
    }

    pub(crate) fn plan_choice(
        &mut self,
        profile: ProfileId,
        pin: Option<Pin>,
    ) -> Result<Planned, ActionError> {
        let signed_in = self.state.protection().stremio_held;
        let had_pin = self
            .profiles
            .list
            .iter()
            .find(|held| held.id == profile)
            .filter(|_| signed_in)
            .map(|held| held.has_pin)
            .ok_or(ActionError::UnknownProfile)?;
        if self.profiles.open == Some(profile) {
            self.choosing.wanted = Some(profile);
            return Ok(Planned::Done(Response::silent()));
        }
        if self.busy() {
            return Err(ActionError::SwitchWhilePlaying);
        }
        self.choosing.wanted = Some(profile);
        if self.choosing.checking.contains(&profile) {
            return Err(ActionError::ProfileCheckRunning);
        }
        // Until Stremio has said whose the key is, no key is anybody's.
        let main = self
            .profiles
            .account
            .as_deref()
            .and_then(ProfileId::parse)
            .filter(|_| self.profiles.owner_known);
        let Some(main) = main else {
            self.shared.background().owe_relist();
            return Err(ActionError::ProfileNeedsInternet);
        };
        let list = self
            .list_job(Some(self.profiles.key_of(profile)))
            .ok_or(ActionError::SyncUnavailable)?;
        let held = |slot| self.secrets.read(slot).ok().flatten();
        let main_key = held(CredentialKind::StremioAuthKey).filter(|_| !self.main_key_dead);
        let has_key = match self.profiles.key_of(profile) {
            CredentialKind::StremioAuthKey => main_key.is_some(),
            own => held(own).is_some(),
        };
        self.choosing.checking.insert(profile);
        Ok(Planned::Choose(Box::new(ChooseJob {
            profile,
            main,
            pin,
            list,
            main_key,
            has_key,
            used_here: self.profiles.used_here.contains(&profile),
            had_pin,
        })))
    }

    /// Apply a choice, if it is still the one wanted and nothing moved the
    /// account or started a Stream meanwhile.
    pub(crate) fn finish_choice(&mut self, choice: Choice) -> Result<Response, ActionError> {
        let Choice {
            profile,
            list,
            entered,
            main_key_dead,
        } = choice;
        self.choosing.checking.remove(&profile);
        if list.sign_ins != self.sign_ins {
            return Ok(Response::silent());
        }
        self.main_key_dead |= main_key_dead;
        let superseded = self.choosing.wanted != Some(profile);
        let changed = self.take_list(list) || main_key_dead;
        let outcome = match superseded {
            true => Ok(Response::silent()),
            false => entered.and_then(|key| self.enter_chosen(profile, key)),
        };
        // An answer without a Snapshot still owes what the read moved.
        if changed && outcome.as_ref().map_or(true, |r| r.snapshots.is_empty()) {
            self.owe_snapshot();
        }
        outcome
    }

    fn enter_chosen(
        &mut self,
        profile: ProfileId,
        key: Option<String>,
    ) -> Result<Response, ActionError> {
        if self.profiles.open != Some(profile) {
            let has_pin = self
                .profiles
                .list
                .iter()
                .find(|held| held.id == profile)
                .map(|held| held.has_pin)
                .ok_or(ActionError::UnknownProfile)?;
            // A list read while this ran may ask a PIN that was not sent.
            if has_pin && key.is_none() {
                return Err(ActionError::PinNeeded);
            }
            if self.busy() {
                return Err(ActionError::SwitchWhilePlaying);
            }
            // Main's calls read the signed-in slot: the key that entering main
            // answered is discarded.
            let slot = self.profiles.key_of(profile);
            if let Some(key) = key.filter(|_| slot != CredentialKind::StremioAuthKey) {
                self.secrets.write(slot, &key).map_err(super::secret)?;
            }
            self.open_in_front(profile)?;
        }
        self.revision += 1;
        Ok(Response::changed(vec![self.snapshot()], None))
    }
}
