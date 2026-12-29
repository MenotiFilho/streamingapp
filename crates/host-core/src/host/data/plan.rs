//! What an import would leave behind, decided before anything moves: the
//! profiles written, the keys and the record.

use std::collections::{BTreeMap, BTreeSet};

use super::{secret_error, store_error};
use crate::host::Host;
use crate::owner_data::{new_links, newer_watch, DataFile, DataFileError, Named};
use crate::preferences::Preferences;
use crate::profile::{ProfileId, ProfileRecord};
use crate::progress::WatchProgress;
use crate::secret::CredentialKind;
use crate::state::drop_dead_featured;
use crate::store::{ProfileData, Replacement};

pub(super) struct Plan {
    pub(super) replacement: Replacement,
    /// What each slot should hold afterwards; `None` empties it.
    pub(super) keys: Vec<(CredentialKind, Option<String>)>,
    pub(super) record: ProfileRecord,
    /// The kinds of the file's credentials.
    pub(super) brought: Vec<CredentialKind>,
    /// When the Metadata source in effect changes with this.
    pub(super) switched: Option<i64>,
    pub(super) hidden: usize,
    pub(super) apart: bool,
}

/// `over` written on top of `under`, a Video once.
fn overlaid(under: &[WatchProgress], over: Vec<WatchProgress>) -> Vec<WatchProgress> {
    let mut held: BTreeMap<(String, String), WatchProgress> = under
        .iter()
        .cloned()
        .chain(over)
        .map(|entry| ((entry.video.r#type.clone(), entry.video.id.clone()), entry))
        .collect();
    std::mem::take(&mut held).into_values().collect()
}

/// `file`'s preferences and Addons with what of `held` is this Host's own:
/// the permission to keep the Addons in step (ADR-0060 §1).
fn profile_preferences(mut file: Preferences, held: &Preferences) -> Preferences {
    file.set_addon_sync(held.addon_sync());
    file
}

impl Host {
    /// One profile's data as this Host holds it.
    pub(super) fn data_of(&self, profile: ProfileId) -> Result<ProfileData, DataFileError> {
        if !self.closed() && profile == self.data_profile() {
            return Ok(ProfileData {
                profile,
                preferences: self.state.preferences().clone(),
                addons: self.state.addons().to_vec(),
                watch: self.state.watch().to_vec(),
            });
        }
        let store = self.store.for_profile(&profile);
        Ok(ProfileData {
            profile,
            preferences: store.read_preferences().map_err(store_error)?,
            addons: store.read_addons().map_err(store_error)?,
            watch: store.read_watch_progress().map_err(store_error)?,
        })
    }

    /// Where an entry of a named file goes. What was in use on a Host with no
    /// account goes into what is in use here.
    pub(super) fn place_of(&self, named: &Named, entry: ProfileId, open: ProfileId) -> ProfileId {
        match entry.is_unowned() {
            true if named.account.is_none() || entry == ProfileId::pending() => open,
            true => ProfileId::local(),
            false => entry,
        }
    }

    pub(super) fn plan_import(&self, data: &DataFile) -> Result<Plan, DataFileError> {
        let record = &self.profiles;
        let mut next = record.clone();
        let mut open = self.data_profile();
        let local = ProfileId::local();
        let held_ids: BTreeSet<ProfileId> = self
            .store
            .read_profile_ids()
            .map_err(store_error)?
            .into_iter()
            .collect();

        // The device's half. This Host's mode, and its record of when the
        // Titles it keeps became stale, are not the file's (ADR-0054).
        let mut device = data.preferences.clone();
        if let Some(limits) = self.state.limits() {
            limits.fit(&mut device);
        }
        device.set_mode(self.state.preferences().mode());
        let switched = (device.metadata_source() != self.state.preferences().metadata_source())
            .then(|| self.clock.now_millis());
        if let Some(at) = switched.or_else(|| self.state.preferences().metadata_source_changed_at())
        {
            device.set_metadata_source_changed_at(Some(at));
        }

        let mut brought_main = None;
        let mut brought_extra = None;
        let mut keys: Vec<(CredentialKind, Option<String>)> = Vec::new();
        for (kind, value) in &data.credentials {
            match kind {
                CredentialKind::StremioAuthKey => brought_main = Some(value.clone()),
                CredentialKind::ProfileAuthKey(profile) => brought_extra = Some(*profile),
                _ => {}
            }
        }

        let mut written: BTreeMap<ProfileId, ProfileData> = BTreeMap::new();
        let mut cleared = Vec::new();
        let mut hidden = 0;
        let mut apart = false;

        // A file newer than one still waiting for its owner takes its turn.
        let brings_another = brought_main.is_some()
            && self
                .secrets
                .read(CredentialKind::StremioAuthKey)
                .map_err(|_| secret_error(CredentialKind::StremioAuthKey))?
                != brought_main;
        let aside = match record.joining && (data.named.is_some() || brings_another) {
            true => self.set_aside().map_err(store_error)?,
            false => None,
        };
        if record.joining && (data.named.is_some() || brings_another) {
            next.joining = false;
        }
        if let Some(aside) = &aside {
            cleared.push(ProfileId::pending());
            written.insert(local, aside.clone());
            if next.open == Some(ProfileId::pending()) {
                next.open = Some(local);
                open = local;
            }
        }
        // What a place holds before this file.
        let base_of = |target: ProfileId| match &aside {
            Some(aside) if target == local => Ok(aside.clone()),
            Some(_) if target == ProfileId::pending() => Ok(ProfileData {
                profile: target,
                preferences: Preferences::new(),
                addons: Vec::new(),
                watch: Vec::new(),
            }),
            _ => self.data_of(target),
        };

        match &data.named {
            None => {
                let held = self
                    .secrets
                    .read(CredentialKind::StremioAuthKey)
                    .map_err(|_| secret_error(CredentialKind::StremioAuthKey))?;
                let differs = brought_main.is_some() && brought_main != held;
                // A key that may be another account's: its data waits apart
                // until Stremio says whose it is.
                let waits = differs && record.local_adopted;
                let target = if waits { ProfileId::pending() } else { open };
                let base = base_of(target)?;
                let mut preferences = profile_preferences(device.clone(), &base.preferences);
                if target == open {
                    preferences.set_mode(device.mode());
                }
                written.insert(
                    target,
                    ProfileData {
                        profile: target,
                        preferences,
                        addons: data.addons.clone(),
                        watch: match data.copy {
                            true => data.watch.clone(),
                            false => newer_watch(&base.watch, &data.watch),
                        },
                    },
                );
                if data.copy {
                    cleared.push(target);
                }
                if brought_main.is_some() {
                    next.signing_out = false;
                }
                if differs {
                    next.owner_known = false;
                }
                // Asked who is watching once the owner is known.
                next.joining |= differs;
                if waits {
                    next.open = Some(target);
                }
                apart = target == local && record.local_adopted;
            }
            Some(named) => {
                let brings = brought_main.is_some() || brought_extra.is_some();
                let same = record.account.is_some()
                    && record.account.as_deref() == named.account.as_ref().map(ProfileId::as_str);
                // What was in use is put last, so that it wins its place.
                let mut entries: Vec<&ProfileData> = named.profiles.iter().collect();
                entries.sort_by_key(|entry| entry.profile.is_unowned());
                for entry in &entries {
                    let target = self.place_of(named, entry.profile, open);
                    let held = base_of(target)?;
                    let watch = match data.copy {
                        true => entry.watch.clone(),
                        false => newer_watch(&held.watch, &entry.watch),
                    };
                    if data.copy {
                        cleared.push(target);
                    }
                    written.insert(
                        target,
                        ProfileData {
                            profile: target,
                            preferences: profile_preferences(
                                entry.preferences.clone(),
                                &held.preferences,
                            ),
                            addons: entry.addons.clone(),
                            watch,
                        },
                    );
                }

                if brings {
                    let account = named.account.ok_or(DataFileError::Invalid {
                        field: "account".to_owned(),
                    })?;
                    // A Host never signed in gives its local data to the
                    // profile signed in, as a first sign-in does; the file then
                    // wins where it names that profile.
                    if !record.local_adopted && held_ids.contains(&local) {
                        let target = brought_extra.unwrap_or(account);
                        let mine = base_of(local)?;
                        let theirs = base_of(target)?;
                        let had = held_ids.contains(&target);
                        let mut addons = if had { theirs.addons } else { Vec::new() };
                        let more: Vec<_> = mine
                            .addons
                            .into_iter()
                            .filter(|one| addons.iter().all(|held| held.id() != one.id()))
                            .collect();
                        addons.extend(more);
                        let under =
                            overlaid(&theirs.watch, newer_watch(&theirs.watch, &mine.watch));
                        let named_here = named.profiles.iter().find(|one| one.profile == target);
                        match (named_here, written.get_mut(&target)) {
                            (Some(entry), Some(data)) => {
                                data.watch = overlaid(&under, newer_watch(&under, &entry.watch));
                            }
                            _ => {
                                let preferences = match had {
                                    true => theirs.preferences,
                                    false => mine.preferences,
                                };
                                written.insert(
                                    target,
                                    ProfileData {
                                        profile: target,
                                        preferences,
                                        addons,
                                        watch: under,
                                    },
                                );
                            }
                        }
                        if !cleared.contains(&local) {
                            cleared.push(local);
                        }
                    }

                    // Another account's keys go, every one.
                    if !same {
                        keys.extend(record.key_slots().into_iter().map(|slot| (slot, None)));
                        next.used_here.clear();
                        next.addons_read.clear();
                        next.list.clear();
                    }
                    next.account = Some(account.as_str().to_owned());
                    next.local_adopted = true;
                    next.signing_out = false;
                    next.imported.clear();
                    if next.list.is_empty() {
                        next.list = named.listed.clone();
                    }
                    if let Some(extra) = brought_extra {
                        next.used_here.insert(extra);
                    }
                    next.open = match next.list.as_slice() {
                        [only] => Some(only.id),
                        _ => None,
                    };
                } else if record.account.is_none() && !record.local_adopted {
                    next.imported
                        .extend(written.keys().filter(|id| !id.is_unowned()));
                }

                let listed = |list: &[crate::profile::AccountProfile]| {
                    list.iter().map(|profile| profile.id).collect::<Vec<_>>()
                };
                let signed_in = self.state.protection().stremio_held;
                let reachable: Vec<ProfileId> = match (brings, signed_in && same) {
                    (true, _) => listed(&next.list),
                    (false, true) => listed(&record.list).into_iter().chain([open]).collect(),
                    (false, false) => vec![open],
                };
                hidden = entries
                    .iter()
                    .filter(|entry| {
                        let empty = entry.addons.is_empty() && entry.watch.is_empty();
                        // An empty entry of the copy of before only empties.
                        !((entry.profile.is_unowned() || data.copy) && empty)
                            && !reachable.contains(&self.place_of(named, entry.profile, open))
                    })
                    .count();
            }
        }

        // Each slot once: what the file brings wins over its removal.
        for (kind, value) in &data.credentials {
            keys.retain(|(slot, _)| slot != kind);
            keys.push((*kind, Some(value.clone())));
        }
        if data.named.is_some() && (brought_main.is_some() || brought_extra.is_some()) {
            let mut changed = false;
            for (slot, value) in &keys {
                if *slot != CredentialKind::TmdbKey {
                    let held = self.secrets.read(*slot).map_err(|_| secret_error(*slot))?;
                    changed |= held != *value;
                }
            }
            let same = record.account == next.account;
            next.owner_known = same && record.owner_known && !changed;
        }

        let mut profiles: Vec<ProfileData> = written.into_values().collect();
        for data in &mut profiles {
            drop_dead_featured(&mut data.preferences, &data.addons);
            // Imported Addons are the owner's own list: none is read over them.
            if !data.profile.is_unowned() && !data.addons.is_empty() {
                next.addons_read.insert(data.profile);
            }
        }

        let links = self.shared.title_links();
        Ok(Plan {
            replacement: Replacement {
                device: Some(device),
                cleared,
                profiles,
                title_links: new_links(links.as_slice(), &data.title_links),
                record: None,
            },
            keys,
            record: next,
            brought: data.credentials.iter().map(|(kind, _)| *kind).collect(),
            switched,
            hidden,
            apart,
        })
    }
}
