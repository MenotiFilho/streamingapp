//! Writing a Data file, and the copy kept before an import (ADR-0063 §5).
//!
//! With the sign-in, each PIN profile's PIN is sent to Stremio and forgotten;
//! only which profiles answered is kept, for the one export that asked.

use std::collections::BTreeSet;

use serde::Serialize;

use super::store_error;
use crate::host::account::Reach;
use crate::host::profiles::{fresh_list, identify, Unread};
use crate::host::Host;
use crate::owner_data::{write, Content, DataFile, DataFileError, Exported, Holding};
use crate::profile::{AccountProfile, ProfileId};
use crate::secret::{CredentialKind, Pin};
use crate::store::ProfileData;
use crate::stremio::{ProfileAuthError, SyncError};

/// A PIN an export has to be given, or leave that profile out.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct PinQuestion {
    pub id: ProfileId,
    /// Empty for an unnamed main.
    pub name: String,
    pub main: bool,
}

/// What a written Data file does not hold, for the owner to be told.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    /// The names of the account's profiles left out, an unnamed main's empty.
    pub left_out: Vec<String>,
    /// The sign-in was asked for and is not in it.
    pub sign_in_left_out: bool,
    /// Profiles with data here that the account does not list.
    pub elsewhere: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Nobody is signed in: there is no sign-in to add.
    Device,
    /// Only an extra profile's key is held: no PIN can be checked.
    Extra,
    Account,
    /// Main's key, and no list ever read that names anybody else.
    Alone,
}

/// One export with the sign-in asked for, from its questions to its file. It
/// holds no PIN and no key.
pub struct ExportSession {
    kind: Kind,
    sign_ins: u64,
    account: Option<String>,
    questions: Vec<PinQuestion>,
    /// The profiles whose PIN Stremio accepted.
    passed: BTreeSet<ProfileId>,
}

impl ExportSession {
    pub fn questions(&self) -> &[PinQuestion] {
        &self.questions
    }
}

impl std::fmt::Debug for ExportSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ExportSession({} questions)", self.questions.len())
    }
}

/// Begin an export with the sign-in: learn whose the key is and what the
/// account lists now, and answer which PINs to ask.
pub(crate) fn begin_export(mut host: impl Reach) -> Result<ExportSession, DataFileError> {
    host.reach(|host| host.export_open())?;
    if identify(&mut host, true) {
        host.reach(|host| host.owe_snapshot());
    }
    let known = match host.reach(|host| host.unasked_export()) {
        Ok(Some(session)) => return Ok(session),
        Ok(None) => true,
        Err(DataFileError::NeedsInternet) => false,
        Err(error) => return Err(error),
    };
    let list = host.reach(|host| host.profiles.list.clone());
    match list.as_slice() {
        // Nobody's PIN to ask, so Stremio is not needed.
        [only] if known && !only.has_pin => {
            return host.reach(|host| {
                host.export_open()?;
                Ok(host.session(Kind::Account))
            })
        }
        [] => return unlisted_export(&mut host),
        // Nobody knows whose the key is.
        _ if !known => return Err(why_not(&mut host, DataFileError::NeedsInternet)),
        _ => {}
    }
    fresh_list(&mut host).map_err(|unread| match unread {
        Unread::Offline => DataFileError::NeedsInternet,
        Unread::Refused => DataFileError::SignInAgain,
        Unread::Changed => DataFileError::AccountChanged,
    })?;
    host.reach(|host| {
        host.export_open()?;
        let held = host.store.read_profile_ids().map_err(store_error)?;
        let mut session = host.session(Kind::Account);
        session.questions = host
            .profiles
            .list
            .iter()
            // Main's also guards the sign-in; another never used here has
            // nothing to give.
            .filter(|one| one.has_pin && (one.main || host.holds(&held, one.id)))
            .map(|profile| PinQuestion {
                id: profile.id,
                name: profile.name.clone(),
                main: profile.main,
            })
            .collect();
        session.questions.sort_by_key(|question| !question.main);
        Ok(session)
    })
}

/// The list was never read, and Stremio just now did not give it. One owner
/// with nothing here of another profile exports as if there were none.
fn unlisted_export(host: &mut impl Reach) -> Result<ExportSession, DataFileError> {
    let (alone, key) = host.reach(|host| {
        let key = host.held_key(CredentialKind::StremioAuthKey)?;
        Ok::<_, DataFileError>((!host.signs_of_others()?, key.is_some()))
    })?;
    if !(alone && key) {
        return Err(why_not(host, DataFileError::ListUnread));
    }
    match why_not(host, DataFileError::ListUnread) {
        DataFileError::SignInAgain => Err(DataFileError::SignInAgain),
        _ => host.reach(|host| {
            host.export_open()?;
            Ok(host.session(Kind::Alone))
        }),
    }
}

/// Why the account could not be asked: a key Stremio refuses is said to be so,
/// not taken for a network that is down. `answering` where Stremio takes it.
fn why_not(host: &mut impl Reach, answering: DataFileError) -> DataFileError {
    let job = host.reach(|host| {
        let key = host.secrets.read(CredentialKind::StremioAuthKey);
        host.stremio.clone().zip(key.ok().flatten())
    });
    match job.map(|(stremio, key)| stremio.user(&key)) {
        Some(Ok(_)) => answering,
        Some(Err(SyncError::Refused { .. })) => DataFileError::SignInAgain,
        _ => DataFileError::NeedsInternet,
    }
}

/// Ask Stremio about one PIN, once. The key it answers with is dropped.
pub(crate) fn check_export_pin(
    mut host: impl Reach,
    session: &mut ExportSession,
    profile: ProfileId,
    pin: Pin,
) -> Result<(), DataFileError> {
    let asked = host.reach(|host| {
        host.current(session)?;
        if session.passed.contains(&profile) {
            return Ok(None);
        }
        if !session.questions.iter().any(|asked| asked.id == profile) {
            return Err(DataFileError::AccountChanged);
        }
        let key = host
            .secrets
            .read(CredentialKind::StremioAuthKey)
            .ok()
            .flatten()
            .ok_or(DataFileError::SignInAgain)?;
        let stremio = host.stremio.clone().ok_or(DataFileError::NeedsInternet)?;
        Ok(Some((stremio, key)))
    })?;
    // Accepted already: it is not sent again.
    let Some((stremio, main_key)) = asked else {
        return Ok(());
    };
    let answer = stremio.authenticate_profile(&main_key, profile, Some(&pin));
    drop(pin);
    let checked = match answer {
        Ok(_) => Ok(()),
        Err(ProfileAuthError::Unreachable) => Err(DataFileError::NeedsInternet),
        // A refusal says nothing of why: main's key is asked about apart, so a
        // dead one is not told as a wrong PIN.
        Err(ProfileAuthError::Refused) => match stremio.profiles(&main_key) {
            Err(SyncError::Refused { .. }) => Err(DataFileError::SignInAgain),
            _ => Err(DataFileError::PinNotAccepted),
        },
    };
    host.reach(|host| host.current(session))?;
    checked?;
    session.passed.insert(profile);
    Ok(())
}

impl Host {
    fn export_open(&self) -> Result<(), DataFileError> {
        match self.closed() {
            true => Err(DataFileError::NoProfileOpen),
            false => Ok(()),
        }
    }

    fn session(&self, kind: Kind) -> ExportSession {
        ExportSession {
            kind,
            sign_ins: self.sign_ins,
            account: self.profiles.account.clone(),
            questions: Vec::new(),
            passed: BTreeSet::new(),
        }
    }

    fn current(&self, session: &ExportSession) -> Result<(), DataFileError> {
        self.export_open()?;
        match session.sign_ins == self.sign_ins && session.account == self.profiles.account {
            true => Ok(()),
            false => Err(DataFileError::AccountChanged),
        }
    }

    /// The session of an export that has nothing to ask, if this is one.
    fn unasked_export(&self) -> Result<Option<ExportSession>, DataFileError> {
        self.export_open()?;
        if !self.state.protection().stremio_held {
            return Ok(Some(self.session(Kind::Device)));
        }
        if !self.profiles.owner_known {
            return Err(DataFileError::NeedsInternet);
        }
        match self.secrets.read(CredentialKind::StremioAuthKey) {
            Ok(Some(_)) => Ok(None),
            Ok(None) => Ok(Some(self.session(Kind::Extra))),
            Err(_) => Err(super::secret_error(CredentialKind::StremioAuthKey)),
        }
    }

    /// Whether a profile has data here, or has been opened.
    fn holds(&self, held: &[ProfileId], profile: ProfileId) -> bool {
        held.contains(&profile) || self.profiles.used_here.contains(&profile)
    }

    /// Whether anything here speaks of a profile besides the account's main.
    fn signs_of_others(&self) -> Result<bool, DataFileError> {
        let record = &self.profiles;
        let other =
            |id: &ProfileId| !id.is_unowned() && record.account.as_deref() != Some(id.as_str());
        let held = self.store.read_profile_ids().map_err(store_error)?;
        Ok(record.joining
            || record.importing.is_some()
            || held
                .iter()
                .chain(&record.used_here)
                .chain(&record.imported)
                .chain(&record.open)
                .any(other))
    }

    fn held_key(&self, kind: CredentialKind) -> Result<Option<String>, DataFileError> {
        self.secrets
            .read(kind)
            .map_err(|_| super::secret_error(kind))
    }

    /// The Data file of what the Host holds. With no session it holds the
    /// profile in use and no key.
    pub fn export_data(
        &self,
        session: Option<&ExportSession>,
    ) -> Result<(Exported, ExportReport), DataFileError> {
        self.export_open()?;
        let mut report = ExportReport::default();
        let mut credentials = Vec::new();
        // `None` where the file is to name nobody.
        let mut named: Option<Vec<ProfileData>> = None;
        // Signed out, or with the sign-in not asked for, only the one in use
        // goes.
        if session.is_none_or(|session| matches!(session.kind, Kind::Device)) {
            // The others that hold something here are named too.
            let open = self.data_profile();
            let held = self.store.read_profile_ids().map_err(store_error)?;
            report.left_out = self.names_of(|profile| {
                profile.id != open
                    && (held.contains(&profile.id) || self.profiles.used_here.contains(&profile.id))
            });
        }
        if let Some(session) = session {
            self.current(session)?;
            if let Some(key) = self.held_key(CredentialKind::TmdbKey)? {
                credentials.push((CredentialKind::TmdbKey, key));
            }
            match session.kind {
                // There is none to give.
                Kind::Device => report.sign_in_left_out = true,
                Kind::Extra => {
                    let open = self.data_profile();
                    let slot = self.profiles.key_of(open);
                    // A file cannot say whose an extra's key is with no list
                    // that names it, and would be refused.
                    let account = self.profiles.account.as_deref();
                    let list = &self.profiles.list;
                    let sayable = list.iter().any(|one| one.id == open && !one.main)
                        && list
                            .iter()
                            .any(|one| one.main && Some(one.id.as_str()) == account);
                    let key = match slot {
                        CredentialKind::ProfileAuthKey(_) if sayable => self.held_key(slot)?,
                        _ => None,
                    };
                    report.sign_in_left_out = key.is_none();
                    credentials.extend(key.map(|key| (slot, key)));
                    named = Some(vec![self.data_of(open)?]);
                    report.left_out = self.names_of(|profile| profile.id != open);
                }
                Kind::Alone => {
                    // A list read since may ask a PIN.
                    if !self.profiles.list.is_empty() {
                        return Err(DataFileError::AccountChanged);
                    }
                    let key = self.held_key(CredentialKind::StremioAuthKey)?;
                    report.sign_in_left_out = key.is_none();
                    credentials.extend(key.map(|key| (CredentialKind::StremioAuthKey, key)));
                }
                Kind::Account => {
                    // By the list as it is now: a PIN added since the question
                    // was not given.
                    let out = |profile: &AccountProfile| {
                        profile.has_pin && !session.passed.contains(&profile.id)
                    };
                    let held = self.store.read_profile_ids().map_err(store_error)?;
                    let mut profiles = Vec::new();
                    for profile in self.profiles.list.iter().filter(|one| !out(one)) {
                        // One never used here holds nothing to replace another
                        // Host's with.
                        if self.holds(&held, profile.id) {
                            profiles.push(self.data_of(profile.id)?);
                        }
                    }
                    named = Some(profiles);
                    report.left_out = self.names_of(|one| out(one) && self.holds(&held, one.id));
                    report.elsewhere = held
                        .iter()
                        .filter(|id| !id.is_unowned())
                        .filter(|id| self.profiles.list.iter().all(|one| one.id != **id))
                        .count();
                    let main = self.profiles.list.iter().find(|profile| profile.main);
                    match main.is_some_and(out) {
                        true => report.sign_in_left_out = true,
                        false => {
                            let key = self.held_key(CredentialKind::StremioAuthKey)?;
                            report.sign_in_left_out = key.is_none();
                            credentials
                                .extend(key.map(|key| (CredentialKind::StremioAuthKey, key)));
                        }
                    }
                }
            }
        }

        let exported = self.written(named.as_deref(), &credentials, false)?;
        let (addons, videos): (usize, usize) = match &named {
            Some(all) => (
                all.iter().map(|one| one.addons.len()).sum(),
                all.iter().map(|one| one.watch.len()).sum(),
            ),
            None => (self.state.addons().len(), self.state.watch().len()),
        };
        tracing::info!(
            addons,
            videos,
            profiles = named.as_ref().map_or(1, Vec::len),
            left_out = report.left_out.len(),
            credentials = credentials.len(),
            "a Data file was written"
        );
        Ok((exported, report))
    }

    fn names_of(&self, which: impl Fn(&AccountProfile) -> bool) -> Vec<String> {
        self.profiles
            .list
            .iter()
            .filter(|profile| which(profile))
            .map(|profile| profile.name.clone())
            .collect()
    }

    /// Write what the file holds: the profiles given, or the one in use.
    fn written(
        &self,
        named: Option<&[ProfileData]>,
        credentials: &[(CredentialKind, String)],
        copy: bool,
    ) -> Result<Exported, DataFileError> {
        let links = self.shared.title_links();
        let account = self.profiles.account.as_deref();
        // A list that names no main of this account would be refused.
        let mains = self.profiles.list.iter().filter(|one| one.main);
        let listed = match mains.map(|one| Some(one.id.as_str())).eq([account]) {
            true => self.profiles.list.as_slice(),
            false => &[],
        };
        let content = match named {
            Some(profiles) => Content::Named {
                account,
                listed,
                profiles,
            },
            None => Content::Open {
                addons: self.state.addons(),
                watch: self.state.watch(),
            },
        };
        write(Holding {
            app_version: self.version.as_deref().unwrap_or_default(),
            exported_at: self.clock.now_millis(),
            preferences: self.state.preferences(),
            content,
            copy,
            title_links: links.as_slice(),
            credentials,
        })
    }

    /// The copy kept before `incoming` is taken: every profile that holds data,
    /// and every one the file is about to write, with no credential.
    pub(super) fn previous_copy(&self, incoming: &DataFile) -> Result<Exported, DataFileError> {
        let open = self.data_profile();
        let mut ids: BTreeSet<ProfileId> = self
            .store
            .read_profile_ids()
            .map_err(store_error)?
            .into_iter()
            .collect();
        ids.insert(open);
        if let Some(named) = &incoming.named {
            ids.extend(
                named
                    .profiles
                    .iter()
                    .map(|entry| self.place_of(named, entry.profile, self.data_profile())),
            );
        }
        if self.profiles.account.is_none() && ids.iter().all(|id| *id == open) {
            return self.written(None, &[], true);
        }
        let profiles = ids
            .into_iter()
            .map(|id| self.data_of(id))
            .collect::<Result<Vec<_>, _>>()?;
        self.written(Some(&profiles), &[], true)
    }
}
