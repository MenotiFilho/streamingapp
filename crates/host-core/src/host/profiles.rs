//! Whose data the Host holds (ADR-0063 §4): who a key is for, and what moves
//! when that changes.
//!
//! The order of the writes is what a crash is judged by. The record says first
//! that the owner is unknown, so that nothing is written to an account; then
//! the keys move; then the record names the owner, with the local place given
//! to it in the same transaction. A Host that stops in between asks Stremio
//! again and gets to the same place.

use std::sync::Arc;

use super::account::Reach;
use super::{tell_player, Host, Resolved};
use crate::action::{ActionError, ValidatedAction};
use crate::addon::Addon;
use crate::preferences::Preferences;
use crate::profile::{AccountProfile, ProfileId, ProfileRecord};
use crate::progress::WatchProgress;
use crate::response::Response;
use crate::secret::CredentialKind;
use crate::state::Change;
use crate::store::{Store, StoreError};
use crate::stremio::{ListedProfile, StremioApi, SyncError};
use crate::watch_migrate;

/// Who Stremio says a key is for.
pub(crate) struct Owned {
    main: ProfileId,
    profile: ProfileId,
    /// `None` where the list could not be read.
    list: Option<Vec<AccountProfile>>,
}

/// Ask Stremio whose `key` is. Only the owner's id has to be readable: a list
/// with an odd entry keeps nobody out.
pub(super) fn read_owner(stremio: &dyn StremioApi, key: &str) -> Result<Owned, SyncError> {
    let user = stremio.user(key)?;
    let named = |raw: &str| {
        ProfileId::parse(raw)
            .filter(|id| *id != ProfileId::local())
            .ok_or_else(|| SyncError::Malformed {
                detail: "getUser answered an unusable id".to_owned(),
            })
    };
    let profile = named(&user.id)?;
    let main = match &user.main_id {
        Some(main) => named(main)?,
        None => profile,
    };
    let list = stremio
        .profiles(key)
        .ok()
        .filter(|list| list.main == main)
        .map(|list| listed(main, &list.profiles));
    Ok(Owned {
        main,
        profile,
        list,
    })
}

/// The list as the record keeps it, main included even where Stremio names
/// nobody.
fn listed(main: ProfileId, profiles: &[ListedProfile]) -> Vec<AccountProfile> {
    let mut list: Vec<AccountProfile> = profiles
        .iter()
        .map(|held| AccountProfile {
            id: held.id,
            name: held.name.clone().unwrap_or_default(),
            has_pin: held.asks_pin(),
            can_manage_addons: held.can_manage_addons.unwrap_or(true),
            main: held.id == main,
        })
        .collect();
    if !list.iter().any(|held| held.main) {
        let alone = list.is_empty();
        list.insert(
            0,
            AccountProfile {
                id: main,
                name: String::new(),
                has_pin: !alone,
                can_manage_addons: true,
                main: true,
            },
        );
    }
    list
}

/// One profile's data, read before the Host moves to it.
struct Place {
    store: Arc<dyn Store>,
    preferences: Preferences,
    addons: Vec<Addon>,
    watch: Vec<WatchProgress>,
}

impl Place {
    fn read(store: Arc<dyn Store>) -> Result<Self, StoreError> {
        Ok(Self {
            preferences: store.read_preferences()?,
            addons: store.read_addons()?,
            watch: store.read_watch_progress()?,
            store,
        })
    }
}

fn kept(error: StoreError) -> ActionError {
    ActionError::Store {
        detail: error.to_string(),
    }
}

fn secret(error: impl std::fmt::Display) -> ActionError {
    ActionError::Secret {
        detail: error.to_string(),
    }
}

/// The question the Host owes before it writes to an account.
struct Identify {
    stremio: Arc<dyn StremioApi>,
    key: String,
    sign_ins: u64,
}

/// Learn whose the held key is, with the lock released, where the Host does not
/// know; `listing` asks again for a list it never read. Answers whether the
/// data in front changed.
pub(super) fn identify(host: &mut impl Reach, listing: bool) -> bool {
    let Some(job) = host.reach(|host| host.plan_identify(listing)) else {
        return false;
    };
    let owned = read_owner(job.stremio.as_ref(), &job.key);
    host.reach(|host| host.finish_identify(job, owned))
}

impl Host {
    fn plan_identify(&self, listing: bool) -> Option<Identify> {
        let unlisted = listing && self.profiles.list.is_empty();
        if !self.state.protection().stremio_held || (self.profiles.owner_known && !unlisted) {
            return None;
        }
        let stremio = self.stremio.clone()?;
        // The signed-in slot, else the key of a profile: a move of an extra's
        // key that a crash cut short leaves it only there.
        let key = std::iter::once(CredentialKind::StremioAuthKey)
            .chain(
                self.profiles
                    .open
                    .into_iter()
                    .chain(self.profiles.key_holders())
                    .map(CredentialKind::ProfileAuthKey),
            )
            .find_map(|slot| self.secrets.read(slot).ok().flatten())?;
        Some(Identify {
            stremio,
            key,
            sign_ins: self.sign_ins,
        })
    }

    fn finish_identify(&mut self, job: Identify, owned: Result<Owned, SyncError>) -> bool {
        if job.sign_ins != self.sign_ins || !self.state.protection().stremio_held {
            return false;
        }
        let Ok(owned) = owned else {
            return false;
        };
        if self.profiles.owner_known {
            self.keep_list(owned);
            return false;
        }
        let another = self
            .profiles
            .account
            .as_deref()
            .is_some_and(|account| account != owned.main.as_str());
        let before = self.data_profile();
        let taken = self.take_owner(&job.key, owned).and_then(|()| {
            // As a sign-in does, where what was in front was another account's.
            match another {
                true => self
                    .commit(
                        Change::SignInStremio {
                            backend: self.secrets.backend(),
                        },
                        None,
                    )
                    .map(drop),
                false => Ok(()),
            }
        });
        if let Err(error) = taken {
            tracing::warn!(kind = error.kind(), "the account's owner was not kept");
            return false;
        }
        another && before != self.data_profile()
    }

    fn keep_list(&mut self, owned: Owned) {
        let same = self.profiles.account.as_deref() == Some(owned.main.as_str());
        if let (true, Some(list)) = (same, owned.list) {
            let next = ProfileRecord {
                list,
                ..self.profiles.clone()
            };
            if self.store.write_profiles(&next).is_ok() {
                self.profiles = next;
            }
        }
    }

    /// Keep a key a sign-in answered with, by password or by code.
    pub(super) fn sign_in(&mut self, key: &str, owned: Owned) -> Result<Response, ActionError> {
        self.take_owner(key, owned)?;
        self.commit(
            Change::SignInStremio {
                backend: self.secrets.backend(),
            },
            None,
        )
    }

    /// Put `key` where its profile's is held and that profile's data in front.
    ///
    /// The local place goes to the first owner the Host ever learns of. Another
    /// account's data stays under its own ids, and its keys go.
    fn take_owner(&mut self, key: &str, owned: Owned) -> Result<(), ActionError> {
        let Owned {
            main,
            profile,
            list,
        } = owned;
        let before = self.profiles.clone();
        let local = ProfileId::local();
        let another = before
            .account
            .as_deref()
            .is_some_and(|account| account != main.as_str());
        let adopt = !before.local_adopted && !another;
        let from = self.data_profile();
        let moves = from != profile && !(adopt && from == local);
        if moves {
            self.stop_for_leaving()?;
        }

        let mut pending = before.clone();
        pending.owner_known = false;
        pending.used_here.insert(profile);
        let holders = pending.key_holders();
        let slots: Vec<CredentialKind> = std::iter::once(CredentialKind::StremioAuthKey)
            .chain(holders.iter().copied().map(CredentialKind::ProfileAuthKey))
            .collect();
        let held = self.read_slots(&slots)?;

        let mut next = pending.clone();
        next.account = Some(main.as_str().to_owned());
        next.owner_known = true;
        next.local_adopted = true;
        next.open = Some(profile);
        match list {
            Some(list) => next.list = list,
            None if another => next.list.clear(),
            None => {}
        }
        if another {
            next.used_here = [profile].into();
        }

        self.store.write_profiles(&pending).map_err(kept)?;
        let written = self.move_keys(key, main, profile, another, &holders);
        let place = written.and_then(|()| {
            let handle = self.store.for_profile(&profile);
            if adopt {
                let had = handle.read_profile_ids().map_err(kept)?.contains(&profile);
                self.store.adopt_local(&profile, &next).map_err(kept)?;
                // Where it held nothing, what is in memory is what it holds now.
                match had {
                    true => Ok((Some(Place::read(handle).map_err(kept)?), None)),
                    false => Ok((None, Some(handle))),
                }
            } else {
                let place = (from != profile)
                    .then(|| Place::read(handle))
                    .transpose()
                    .map_err(kept)?;
                self.store.write_profiles(&next).map_err(kept)?;
                Ok((place, None))
            }
        });
        let (place, same_data) = match place {
            Ok(place) => place,
            Err(error) => {
                self.restore_slots(&held);
                // Where this cannot be written either, the owner stays unknown.
                let restored = self.store.write_profiles(&before);
                self.profiles = if restored.is_ok() { before } else { pending };
                return Err(error);
            }
        };

        // Pushes queued before anyone knew the owner are this profile's.
        self.adopted = adopt.then_some((self.sign_ins, profile));
        self.profiles = next;
        if let Some(handle) = same_data {
            self.store = handle;
            self.read_others_watch();
        }
        if let Some(place) = place {
            self.enter(place);
        }
        if from != profile {
            // A sync planned for the place before would never finish.
            self.addon_sync.reset();
            self.queue_addon_sync();
        }
        Ok(())
    }

    fn move_keys(
        &self,
        key: &str,
        main: ProfileId,
        profile: ProfileId,
        another: bool,
        holders: &std::collections::BTreeSet<ProfileId>,
    ) -> Result<(), ActionError> {
        let signed_in = CredentialKind::StremioAuthKey;
        let own = match profile == main {
            true => signed_in,
            false => CredentialKind::ProfileAuthKey(profile),
        };
        self.secrets.write(own, key).map_err(secret)?;
        if another {
            for id in holders.iter().filter(|id| **id != profile) {
                let slot = CredentialKind::ProfileAuthKey(*id);
                self.secrets.remove(slot).map_err(secret)?;
            }
        }
        // Last: until it goes, a restart still finds the key where it was.
        if own != signed_in {
            let held = self.secrets.read(signed_in).map_err(secret)?;
            if another || held.as_deref() == Some(key) {
                self.secrets.remove(signed_in).map_err(secret)?;
            }
        }
        Ok(())
    }

    fn read_slots(
        &self,
        slots: &[CredentialKind],
    ) -> Result<Vec<(CredentialKind, Option<String>)>, ActionError> {
        slots
            .iter()
            .map(|slot| Ok((*slot, self.secrets.read(*slot).map_err(secret)?)))
            .collect()
    }

    fn restore_slots(&self, held: &[(CredentialKind, Option<String>)]) {
        for (slot, value) in held {
            let restored = match value {
                Some(value) => self.secrets.write(*slot, value),
                None => self.secrets.remove(*slot),
            };
            if restored.is_err() {
                tracing::warn!("a key could not be put back");
            }
        }
    }

    /// Stop whatever is on, and write where it got to, before another profile's
    /// data comes in front.
    fn stop_for_leaving(&mut self) -> Result<(), ActionError> {
        self.cancel_plays();
        if self.state.playback().has_stream() {
            if let Resolved::Change(change) = self.change(ValidatedAction::StopPlayback)? {
                self.commit(change, None)?;
            }
        }
        Ok(())
    }

    fn enter(&mut self, place: Place) {
        self.store = place.store;
        self.state
            .enter(place.preferences, place.addons, place.watch);
        self.read_others_watch();
        self.unattended = 0;
        tell_player(self.player.as_ref(), self.state.preferences());
        self.watch_migration_pending = watch_migrate::has_candidates(self.state.watch());
        let now = self.clock.now_millis();
        self.queue_watch_read_ahead(false, now);
    }

    fn read_others_watch(&mut self) {
        let mine = self.data_profile();
        match self.store.read_all_watch_progress() {
            Ok(all) => {
                self.others_watch = Arc::new(
                    all.into_iter()
                        .filter_map(|(id, entry)| (id != mine).then_some(entry))
                        .collect(),
                );
            }
            Err(error) => tracing::warn!(%error, "other profiles' progress was not read"),
        }
    }

    /// Sign out: every key goes. With one profile the data stays in use; with
    /// two or more it is all hidden, and the empty local place takes its place.
    pub(super) fn sign_out(&mut self) -> Result<Response, ActionError> {
        let open = self.data_profile();
        let local = ProfileId::local();
        let record = &self.profiles;
        let extra = open != local && record.account.as_deref() != Some(open.as_str());
        // A Host already signed out has hidden what it was going to.
        let hides = self.state.protection().stremio_held
            && (record.list.len() >= 2 || record.used_here.len() >= 2 || extra);
        if hides {
            if self.busy() {
                return Err(ActionError::SignOutWhilePlaying);
            }
            self.stop_for_leaving()?;
        }

        let before = self.profiles.clone();
        let mut next = before.clone();
        next.owner_known = false;
        if hides {
            next.open = Some(local);
        }
        let place = hides
            .then(|| Place::read(self.store.for_profile(&local)))
            .transpose()
            .map_err(kept)?;
        let slots: Vec<CredentialKind> = std::iter::once(CredentialKind::StremioAuthKey)
            .chain(
                before
                    .key_holders()
                    .into_iter()
                    .map(CredentialKind::ProfileAuthKey),
            )
            .collect();
        let held = self.read_slots(&slots)?;
        // First, so that a Host that stops here has not shown what it was to
        // hide: with a key left it is still signed in.
        self.store.write_profiles(&next).map_err(kept)?;
        for slot in &slots {
            if let Err(error) = self.secrets.remove(*slot) {
                self.restore_slots(&held);
                let _ = self.store.write_profiles(&before);
                return Err(secret(error));
            }
        }

        // Committed while the profile signed out of is still in front.
        let committed = self.commit(Change::SignOutStremio, None);
        self.profiles = next;
        let Some(place) = place else {
            return committed;
        };
        self.enter(place);
        committed?;
        self.revision += 1;
        Ok(Response::changed(vec![self.snapshot()], None))
    }
}
