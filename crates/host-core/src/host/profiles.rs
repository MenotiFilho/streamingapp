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
use crate::account::avatar;
use crate::action::{ActionError, ValidatedAction};
use crate::addon::Addon;
use crate::owner_data::newer_watch;
use crate::preferences::Preferences;
use crate::profile::{AccountProfile, ProfileId, ProfileRecord};
use crate::progress::WatchProgress;
use crate::response::Response;
use crate::secret::{CredentialKind, SecretStore};
use crate::state::{drop_dead_featured, Change};
use crate::store::{ProfileData, Replacement, Store, StoreError};
use crate::stremio::{ProfileList, StremioApi, SyncError};
use crate::watch_migrate;

/// Who Stremio says a key is for.
pub(crate) struct Owned {
    main: ProfileId,
    profile: ProfileId,
    /// `None` where the list could not be read.
    list: Option<Vec<AccountProfile>>,
    /// The account's own picture: main's, where the list names none.
    picture: Option<String>,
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
    let read = stremio.profiles(key).ok().filter(|list| list.main == main);
    Ok(Owned {
        main,
        profile,
        picture: read.as_ref().and_then(account_picture),
        list: read.map(|list| listed(main, &list)),
    })
}

fn account_picture(list: &ProfileList) -> Option<String> {
    list.account_avatar.as_deref().and_then(avatar)
}

/// The list as Stremio names it. Main with no picture of its own shows the
/// account's.
fn listed(main: ProfileId, list: &ProfileList) -> Vec<AccountProfile> {
    let account = account_picture(list);
    list.profiles
        .iter()
        .map(|held| AccountProfile {
            id: held.id,
            name: held.name.clone().unwrap_or_default(),
            has_pin: held.asks_pin(),
            // Main owns the account, and a list may leave the word out.
            can_manage_addons: held.id == main || held.can_manage_addons.unwrap_or(true),
            main: held.id == main,
            picture: held.picture.clone().or_else(|| {
                account
                    .clone()
                    .filter(|_| held.id == main && list.profiles.len() >= 2)
            }),
        })
        .collect()
}

/// The list to keep. A read without main says nothing against one already held;
/// with none held, main stands in it even where Stremio does not name it.
fn with_main(
    main: ProfileId,
    mut list: Vec<AccountProfile>,
    held: bool,
    picture: Option<String>,
) -> Option<Vec<AccountProfile>> {
    if list.iter().any(|profile| profile.main) {
        return Some(list);
    }
    if held {
        return None;
    }
    let alone = list.is_empty();
    list.insert(
        0,
        AccountProfile {
            id: main,
            name: String::new(),
            has_pin: !alone,
            can_manage_addons: true,
            main: true,
            // Alone there is nobody to tell apart, and the account's own
            // picture stays out of the Snapshot.
            picture: picture.filter(|_| !alone),
        },
    );
    Some(list)
}

/// One profile's data, read before the Host moves to it.
pub(super) struct Place {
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

/// Each profile's permission to keep its Addons in step was for the account
/// signed out of (ADR-0060), not only the one in front.
pub(super) fn forget_permissions(store: &dyn Store) {
    let forget = |id: &ProfileId| -> Result<(), StoreError> {
        let store = store.for_profile(id);
        let mut preferences = store.read_preferences()?;
        if preferences.addon_sync() {
            preferences.set_addon_sync(false);
            store.write_preferences(&preferences)?;
        }
        store.write_synced_addons(None)
    };
    let forgot = store
        .read_profile_ids()
        .and_then(|ids| ids.iter().try_for_each(forget));
    if let Err(error) = forgot {
        tracing::warn!(%error, "a profile's Addon sync permission was not taken back");
    }
}

/// The question the Host owes before it writes to an account.
struct Identify {
    stremio: Arc<dyn StremioApi>,
    /// The signed-in slot first, else the key of a profile: a move of an
    /// extra's key that a crash cut short leaves it only there.
    secrets: Arc<dyn SecretStore>,
    slots: Vec<CredentialKind>,
    sign_ins: u64,
}

/// Learn whose the held key is, with the lock released, where the Host does not
/// know; `listing` asks again for a list it never read. Answers whether the
/// data in front changed.
pub(super) fn identify(host: &mut impl Reach, listing: bool) -> bool {
    let Some(job) = host.reach(|host| host.plan_identify(listing)) else {
        return false;
    };
    let Some(key) = job
        .slots
        .iter()
        .find_map(|slot| job.secrets.read(*slot).ok().flatten())
    else {
        return false;
    };
    let owned = read_owner(job.stremio.as_ref(), &key);
    host.reach(|host| host.finish_identify(job, &key, owned))
}

impl Host {
    fn plan_identify(&self, listing: bool) -> Option<Identify> {
        let unlisted = listing && self.profiles.list.is_empty();
        // A key half moved by an import is nobody's to ask about.
        let half_moved = self
            .profiles
            .importing
            .as_ref()
            .is_some_and(|journal| !journal.committed);
        if half_moved
            || !self.state.protection().stremio_held
            || (self.profiles.owner_known && !unlisted)
        {
            return None;
        }
        let stremio = self.stremio.clone()?;
        Some(Identify {
            stremio,
            secrets: self.secrets.clone(),
            slots: self.profiles.key_slots().into_iter().collect(),
            sign_ins: self.sign_ins,
        })
    }

    fn finish_identify(
        &mut self,
        job: Identify,
        key: &str,
        owned: Result<Owned, SyncError>,
    ) -> bool {
        if job.sign_ins != self.sign_ins || !self.state.protection().stremio_held {
            return false;
        }
        let Ok(owned) = owned else {
            return false;
        };
        if self.profiles.owner_known {
            return self.keep_list(owned);
        }
        let another = self
            .profiles
            .account
            .as_deref()
            .is_some_and(|account| account != owned.main.as_str());
        let before = self.data_profile();
        // An install signed in already: the owner's data is the profile's,
        // whatever it holds, and nothing more is brought to it.
        let upgraded = !self.profiles.local_adopted;
        // Learning an owner mid-use asks nobody to choose: that waits for the
        // next start. Another account does, and so does a Host with its
        // account's data out of sight: already closed, or hidden by a sign-out.
        let in_use = !self.closed();
        let hidden = before.is_unowned() && self.profiles.local_adopted;
        let joined = self.profiles.joining;
        let asks = another || hidden || joined;
        let taken = self.take_owner(key, owned).and_then(|()| {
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
        let taken = taken.and_then(|()| match asks {
            true => self.close_if_many(),
            false => Ok(()),
        });
        if let Err(error) = taken {
            tracing::warn!(kind = error.kind(), "the account's owner was not kept");
            return false;
        }
        // One that may not manage them takes the account's at each opening.
        if upgraded && !self.addons_restricted() {
            if let Some(profile) = self.profiles.open {
                self.mark_addons_read(profile);
            }
        }
        ((another || joined) && before != self.data_profile()) || (in_use && self.closed())
    }

    /// Keep a list read again, and answer whether the data in front changed.
    /// The profile in use gone from it closes; a single one left opens, PIN or
    /// not. A list that only grew waits for the next start.
    fn keep_list(&mut self, owned: Owned) -> bool {
        let same = self.profiles.account.as_deref() == Some(owned.main.as_str());
        let held = !self.profiles.list.is_empty();
        let list = owned
            .list
            .and_then(|list| with_main(owned.main, list, held, owned.picture));
        let (true, Some(list)) = (same, list) else {
            return false;
        };
        let listed = |id: ProfileId| list.iter().any(|profile| profile.id == id);
        let gone = self
            .profiles
            .open
            .is_some_and(|open| !open.is_unowned() && !listed(open));
        let only = match list.as_slice() {
            [only] if gone || self.closed() => Some(only.id),
            _ => None,
        };
        let next = ProfileRecord {
            list,
            ..self.profiles.clone()
        };
        if self.store.write_profiles(&next).is_err() {
            return false;
        }
        self.profiles = next;
        let moved = match only {
            Some(only) => self.open_in_front(only),
            None if gone => self.close(),
            None => return false,
        };
        moved.map_or_else(
            |error| {
                tracing::warn!(kind = error.kind(), "the profile in use was not left");
                false
            },
            |()| true,
        )
    }

    /// Put a profile's data in front.
    fn open_in_front(&mut self, profile: ProfileId) -> Result<(), ActionError> {
        self.stop_for_leaving()?;
        let place = Place::read(self.store.for_profile(&profile)).map_err(kept)?;
        let mut next = self.profiles.clone();
        next.open = Some(profile);
        next.used_here.insert(profile);
        self.store.write_profiles(&next).map_err(kept)?;
        let before = self.profiles.open;
        self.profiles = next;
        self.addon_sync.leave(before);
        self.drop_what_was_asked();
        self.addon_sync.come_back(profile);
        self.enter(place);
        self.queue_pull();
        Ok(())
    }

    /// Leave nobody chosen: what is playing stops and is kept, and what was
    /// asked under the profile left is dropped. Its writes owed to the account
    /// stay queued, under its own key.
    pub(super) fn close(&mut self) -> Result<(), ActionError> {
        // Not `closed`, which a close still owed also says.
        if self.profiles.open.is_none() {
            return Ok(());
        }
        self.stop_for_leaving()?;
        let local = self.store.for_profile(&ProfileId::local());
        let preferences = local.read_preferences().map_err(kept)?;
        let next = ProfileRecord {
            open: None,
            ..self.profiles.clone()
        };
        self.store.write_profiles(&next).map_err(kept)?;
        self.addon_sync.leave(self.profiles.open);
        self.profiles = next;
        self.overdue = false;
        self.store = local;
        self.state.close(preferences);
        self.drop_what_was_asked();
        self.read_others_watch();
        tell_player(self.player.as_ref(), self.state.preferences());
        Ok(())
    }

    /// What was asked for the profile before is answered to nobody.
    pub(super) fn drop_what_was_asked(&mut self) {
        // A sign-in by code asked for goes on.
        let waiting = self.code_epoch == self.account_epoch;
        self.account_epoch += 1;
        if waiting {
            self.code_epoch = self.account_epoch;
        }
        self.library_writes += 1;
        {
            let mut queue = self.shared.background();
            queue.clear_sync(|owner| self.stands(owner));
            queue.take();
        }
        self.shared.library().clear();
        self.addon_sync.reset();
        self.shared.catalog().clear();
        self.shared.moved_on();
    }

    fn close_if_many(&mut self) -> Result<(), ActionError> {
        match self.profiles.list.len() >= 2 {
            true => self.close(),
            false => Ok(()),
        }
    }

    /// Keep a key a sign-in answered with, by password or by code.
    pub(super) fn sign_in(&mut self, key: &str, owned: Owned) -> Result<Response, ActionError> {
        // A file still waiting goes only to the account its own key is for,
        // which a sign-in of another, or after a sign-out, cannot show.
        let another = (self.profiles.account.as_deref())
            .is_some_and(|account| account != owned.main.as_str());
        if another || !self.state.protection().stremio_held {
            self.drop_join()?;
        }
        self.take_owner(key, owned)?;
        let response = self.commit(
            Change::SignInStremio {
                backend: self.secrets.backend(),
            },
            None,
        )?;
        // Any sign-in that finds two or more asks at once (ADR-0063 §4). Asked
        // after the commit, so the push the stop queues is this sign-in's.
        if self.profiles.list.len() < 2 {
            return Ok(response);
        }
        self.close()?;
        Ok(Response::changed(vec![self.snapshot()], None))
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
            picture,
        } = owned;
        let before = self.profiles.clone();
        let local = ProfileId::local();
        let another = before
            .account
            .as_deref()
            .is_some_and(|account| account != main.as_str());
        let adopt = !before.local_adopted && !another;
        // An imported file whose data waits for this owner.
        let waits = before.joining && before.local_adopted;
        let from = self.data_profile();
        let moves = from != profile && !(adopt && from == local);
        if moves {
            self.stop_for_leaving()?;
        }

        let mut pending = before.clone();
        pending.owner_known = false;
        pending.used_here.insert(profile);
        let holders = pending.key_holders();
        let held = self.read_slots(&pending.key_slots())?;

        let mut next = pending.clone();
        next.account = Some(main.as_str().to_owned());
        next.owner_known = true;
        next.local_adopted = true;
        next.open = Some(profile);
        next.signing_out = false;
        next.importing = None;
        next.joining = false;
        next.imported.clear();
        let holds = !another && !before.list.is_empty();
        match list.and_then(|list| with_main(main, list, holds, picture)) {
            Some(list) => next.list = list,
            None if another => next.list.clear(),
            None => {}
        }
        if another {
            next.used_here = [profile].into();
        }

        // Adopted Addons are the owner's own list: none is read over them, in
        // the same write that hands them over.
        let local_addons = match (waits, adopt) {
            (true, _) => {
                let pending = self.store.for_profile(&ProfileId::pending());
                pending.read_addons().map_err(kept)?
            }
            (false, true) => self.store.for_profile(&local).read_addons().map_err(kept)?,
            (false, false) => Vec::new(),
        };
        if !local_addons.is_empty() {
            next.addons_read.insert(profile);
        }

        self.store.write_profiles(&pending).map_err(kept)?;
        let written = self.move_keys(key, main, profile, another, &holders);
        let place = written.and_then(|()| {
            let handle = self.store.for_profile(&profile);
            if waits {
                self.join(ProfileId::pending(), profile, &next, false)?;
                Ok((Some(Place::read(handle).map_err(kept)?), None))
            } else if adopt && before.imported.contains(&profile) {
                // What a file brought for this profile before anybody signed
                // in here stands; what was done here since joins it.
                self.join(local, profile, &next, true)?;
                Ok((Some(Place::read(handle).map_err(kept)?), None))
            } else if adopt {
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

        // What an unfinished import set aside is older than this sign-in.
        if let Some(journal) = &before.importing {
            for (slot, _) in &journal.slots {
                if self.secrets.remove(slot.before_import()).is_err() {
                    tracing::warn!("a key set aside by an import was not removed");
                }
            }
        }
        // Pushes queued before anyone knew the owner are this profile's.
        self.adopted = (adopt || waits).then_some((self.sign_ins, profile));
        if from != profile {
            self.addon_sync.leave(before.open);
        }
        self.profiles = next;
        self.note_main_key();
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
            self.addon_sync.come_back(profile);
            self.queue_addon_sync();
        }
        Ok(())
    }

    /// The local place as it will be with what waits in the pending one moved
    /// into it: what it holds of its own stands, the file's other Addons behind
    /// and the later Watch progress winning. `None` where nothing waits there.
    pub(super) fn set_aside(&self) -> Result<Option<ProfileData>, StoreError> {
        // A Host that never had an owner took the file into the local place.
        if !(self.profiles.joining && self.profiles.local_adopted) {
            return Ok(None);
        }
        let held = self.store.read_profile_ids()?;
        if !held.contains(&ProfileId::pending()) {
            return Ok(None);
        }
        let waiting = Place::read(self.store.for_profile(&ProfileId::pending()))?;
        let local = Place::read(self.store.for_profile(&ProfileId::local()))?;
        let own = held.contains(&ProfileId::local());
        let mut preferences = match own {
            true => local.preferences,
            false => waiting.preferences,
        };
        let mut addons = local.addons;
        let more: Vec<Addon> = waiting
            .addons
            .into_iter()
            .filter(|one| addons.iter().all(|held| held.id() != one.id()))
            .collect();
        addons.extend(more);
        drop_dead_featured(&mut preferences, &addons);
        Ok(Some(ProfileData {
            profile: ProfileId::local(),
            preferences,
            addons,
            watch: newer_watch(&local.watch, &waiting.watch),
        }))
    }

    /// Stop an imported file waiting for its key's owner: whoever signs in from
    /// here on cannot be told to be that one. Its data goes to the signed-out
    /// place, which joins no account. Answers whether anything was waiting.
    fn drop_join(&mut self) -> Result<bool, ActionError> {
        if !self.profiles.joining {
            return Ok(false);
        }
        let aside = self.set_aside().map_err(kept)?;
        let mut next = self.profiles.clone();
        next.joining = false;
        next.local_adopted = true;
        if next.open == Some(ProfileId::pending()) {
            next.open = Some(ProfileId::local());
        }
        match &aside {
            Some(data) => self.store.replace_owner_data(&Replacement {
                device: None,
                cleared: vec![ProfileId::pending()],
                profiles: vec![data.clone()],
                title_links: Vec::new(),
                record: Some(next.clone()),
            }),
            None => self.store.write_profiles(&next),
        }
        .map_err(kept)?;
        self.profiles = next;
        tracing::info!("a file waiting for its owner stays in the signed-out place");
        if !self.closed() && self.data_profile() == ProfileId::local() {
            let place = Place::read(self.store.for_profile(&ProfileId::local())).map_err(kept)?;
            self.enter(place);
            self.addon_sync.reset();
        }
        Ok(true)
    }

    /// What an import set aside of `slot` is older than what was just written
    /// there: it is not put back.
    pub(super) fn forget_set_aside(&mut self, slot: CredentialKind) {
        let Some(mut journal) = self.profiles.importing.clone() else {
            return;
        };
        if !journal.slots.iter().any(|(named, _)| *named == slot) {
            return;
        }
        journal.slots.retain(|(named, _)| *named != slot);
        let mut next = self.profiles.clone();
        next.importing = (!journal.slots.is_empty()).then_some(journal);
        // The record first: a slot it names with nothing set aside is emptied
        // at the next start where it held nothing before.
        if self.store.write_profiles(&next).is_err() {
            tracing::warn!("an unfinished import could not be told of a new key");
            return;
        }
        self.profiles = next;
        if self.secrets.remove(slot.before_import()).is_err() {
            tracing::warn!("a key set aside by an import was not removed");
        }
    }

    /// Move what `from` holds into `into`, with the record. Watch progress is
    /// merged, the later write winning. The preferences and Addons are `from`'s,
    /// or with `keep` `into`'s own with `from`'s other Addons behind them.
    fn join(
        &self,
        from: ProfileId,
        into: ProfileId,
        record: &ProfileRecord,
        keep: bool,
    ) -> Result<(), ActionError> {
        let source = Place::read(self.store.for_profile(&from)).map_err(kept)?;
        let target = Place::read(self.store.for_profile(&into)).map_err(kept)?;
        let (mut preferences, mut addons) = match keep {
            true => (target.preferences, target.addons),
            false => {
                let mut preferences = source.preferences;
                preferences.set_addon_sync(target.preferences.addon_sync());
                (preferences, Vec::new())
            }
        };
        let more: Vec<Addon> = source
            .addons
            .into_iter()
            .filter(|one| addons.iter().all(|held| held.id() != one.id()))
            .collect();
        addons.extend(more);
        drop_dead_featured(&mut preferences, &addons);
        self.store
            .replace_owner_data(&Replacement {
                device: None,
                cleared: vec![from],
                profiles: vec![ProfileData {
                    profile: into,
                    preferences,
                    addons,
                    watch: newer_watch(&target.watch, &source.watch),
                }],
                title_links: Vec::new(),
                record: Some(record.clone()),
            })
            .map_err(kept)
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
        // A store that takes no writes still says what it holds.
        if self.secrets.read(own).map_err(secret)?.as_deref() != Some(key) {
            self.secrets.write(own, key).map_err(secret)?;
        }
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
            if self.secrets.read(*slot).is_ok_and(|now| now == *value) {
                continue;
            }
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

    /// Read what the record says is in use, and put it in front.
    pub(super) fn load_in_front(&mut self) -> Result<(), StoreError> {
        match self.profiles.open {
            Some(profile) => {
                let place = Place::read(self.store.for_profile(&profile))?;
                self.enter(place);
            }
            None => {
                let local = self.store.for_profile(&ProfileId::local());
                let preferences = local.read_preferences()?;
                self.store = local;
                self.state.close(preferences);
                self.read_others_watch();
            }
        }
        Ok(())
    }

    fn enter(&mut self, place: Place) {
        self.overdue = false;
        self.shared.moved_on();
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
        // With none open, every profile's is another's.
        let mine = self.profiles.open;
        match self.store.read_all_watch_progress() {
            Ok(all) => {
                self.others_watch = Arc::new(
                    all.into_iter()
                        .filter_map(|(id, entry)| (Some(id) != mine).then_some(entry))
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
        let extra = !open.is_unowned() && record.account.as_deref() != Some(open.as_str());
        // A Host already signed out has hidden what it was going to.
        // Closed, it is all hidden already and stays so.
        let hides = self.closed()
            || (self.state.protection().stremio_held
                && (record.list.len() >= 2 || record.used_here.len() >= 2 || extra));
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
        let mut slots = before.key_slots();
        // What an unfinished import set aside is a key too.
        if before.importing.is_some() {
            let aside: Vec<_> = slots.iter().map(|slot| slot.before_import()).collect();
            slots.extend(aside);
        }
        let held = self.read_slots(&slots)?;
        // Marked first: a Host that stops among the removals finishes them at
        // its next start, so no key that is left signs it in.
        next.signing_out = true;
        next.importing = None;
        self.store.write_profiles(&next).map_err(kept)?;
        for slot in &slots {
            if let Err(error) = self.secrets.remove(*slot) {
                self.restore_slots(&held);
                let _ = self.store.write_profiles(&before);
                return Err(secret(error));
            }
        }
        next.signing_out = false;
        if self.store.write_profiles(&next).is_err() {
            tracing::warn!("the sign-out is marked unfinished; the next start ends it");
        }
        forget_permissions(self.store.as_ref());

        // Committed while the profile signed out of is still in front.
        let committed = self.commit(Change::SignOutStremio, None);
        self.profiles = next;
        let entered = place.is_some();
        if let Some(place) = place {
            self.enter(place);
        }
        let waited = self.drop_join();
        if !entered && !matches!(waited, Ok(true)) {
            return committed;
        }
        committed?;
        waited?;
        self.revision += 1;
        Ok(Response::changed(vec![self.snapshot()], None))
    }
}

mod choose;
pub(super) use choose::{fresh_list, Unread};
pub(crate) use choose::{relist, ChooseJob, Choosing, ListJob};

#[cfg(test)]
mod gate_tests;
