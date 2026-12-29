use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::addon::Addon;
use crate::addon_sync::SyncedList;
use crate::arm::ArmMiss;
use crate::device::{Device, DeviceId};
use crate::meta::TitleKey;
use crate::preferences::Preferences;
use crate::profile::{ProfileId, ProfileRecord};
use crate::progress::WatchProgress;
use crate::request::VideoRef;
use crate::title_cache::CachedTitle;
use crate::title_link::TitleLink;

/// Where the Host's non-secret state lives between runs.
///
/// Domain operations only: no SQL, no schema and no file layout show up above this
/// seam, and the same trait is implemented in memory for tests and over SQLite for
/// real. State is read once at startup and written once per change; the Title
/// cache is also written from questions, so a question may keep a Title while
/// another reads one. An implementation serializes its own access rather than
/// relying on the Host's change lock for that.
///
/// A store is a handle on one Account profile's data, the local profile's when
/// opened: Watch progress, Addons, the merge base and the preferences that are a
/// profile's. Everything else is the device's and the same through every handle.
pub trait Store: Send + Sync + 'static {
    /// The same store, reading and writing this profile's data.
    fn for_profile(&self, profile: &ProfileId) -> Arc<dyn Store>;

    /// What is kept about the account's profiles; the default before any of it.
    fn read_profiles(&self) -> Result<ProfileRecord, StoreError>;

    /// Replace it.
    fn write_profiles(&self, record: &ProfileRecord) -> Result<(), StoreError>;

    /// Give the local profile's data to `into` and write the record, in one
    /// transaction. The local Addons come first, then those of `into` they do
    /// not name; any local preference replaces those of `into` as a whole; the
    /// local Watch progress and merge base win where both hold one.
    fn adopt_local(&self, into: &ProfileId, record: &ProfileRecord) -> Result<(), StoreError>;

    /// The profiles that hold Watch progress, Addons or preferences, in order.
    fn read_profile_ids(&self) -> Result<Vec<ProfileId>, StoreError>;

    /// Watch progress of every profile, whichever handle asks: most recently
    /// written first, a tie going by profile and then by Video id.
    fn read_all_watch_progress(&self) -> Result<Vec<(ProfileId, WatchProgress)>, StoreError>;

    /// The preferences that were persisted, or the defaults when nothing has ever
    /// been written.
    fn read_preferences(&self) -> Result<Preferences, StoreError>;

    /// Replace the persisted preferences.
    fn write_preferences(&self, preferences: &Preferences) -> Result<(), StoreError>;

    /// The Addons the Host is configured with, in the configured order: the
    /// order they were configured in, as a reorder may have moved one since
    /// (#74).
    fn read_addons(&self) -> Result<Vec<Addon>, StoreError>;

    /// Replace the configured Addons.
    fn write_addons(&self, addons: &[Addon]) -> Result<(), StoreError>;

    /// Take an imported Data file's part of the store in one transaction: all
    /// of it, or none (ADR-0055).
    fn replace_owner_data(&self, replacement: &Replacement) -> Result<(), StoreError>;

    /// Every Video the Host has Watch progress in, most recently written first.
    ///
    /// The whole of it in one read: the Host holds it in memory and consults it
    /// between Actions (a resume point, a next episode), so it is read once at
    /// startup rather than per Action.
    fn read_watch_progress(&self) -> Result<Vec<WatchProgress>, StoreError>;

    /// Write one Video's Watch progress, replacing whatever the entry was.
    ///
    /// One entry at a time because this is the write the Host makes while it
    /// plays: playback moves, and the position written down moves with it (#29).
    fn write_watch_progress(&self, progress: &WatchProgress) -> Result<(), StoreError>;

    /// Atomically remove old Watch progress rows and write replacement rows in
    /// one transaction.
    ///
    /// Used when migrating legacy Watch progress onto `tmdb:<id>`: either every
    /// old row is gone and every merged row is present, or nothing changes.
    fn replace_watch_progress(
        &self,
        remove: &[VideoRef],
        write: &[WatchProgress],
    ) -> Result<(), StoreError>;

    /// The Titles the Host has read, oldest read first.
    ///
    /// Read once at startup, like Watch progress: the Host holds the cache in
    /// memory and consults it on every open (ADR-0038). A Title is written from
    /// a question as well as a change, so a question may write one while
    /// another reads another; implementations serialize their own access.
    fn read_titles(&self) -> Result<Vec<CachedTitle>, StoreError>;

    /// Keep one Title, replacing whatever was held for its identity.
    fn write_title(&self, title: &CachedTitle) -> Result<(), StoreError>;

    /// Drop one Title by its identity, as the bound or TMDB's terms require.
    fn remove_title(&self, key: &TitleKey) -> Result<(), StoreError>;

    /// Every kept link between an outside id and a TMDB record.
    ///
    /// Read once at startup like Watch progress and the Title cache: lookups
    /// happen in memory with no disk I/O per open or Snapshot.
    fn read_title_links(&self) -> Result<Vec<TitleLink>, StoreError>;

    /// Persist one link between an outside id and a TMDB record, replacing any
    /// existing link for the same `(type, source_id)`.
    fn write_title_link(&self, link: &TitleLink) -> Result<(), StoreError>;

    /// Every kept ARM miss (outside anime id that ARM reported as unmapped).
    fn read_arm_misses(&self) -> Result<Vec<ArmMiss>, StoreError>;

    /// Persist one ARM miss, replacing any existing entry for `(type, source_id)`.
    fn write_arm_miss(&self, miss: &ArmMiss) -> Result<(), StoreError>;

    /// Remove a kept ARM miss once ARM returns a hit for `(type, source_id)`.
    fn remove_arm_miss(&self, r#type: &str, source_id: &str) -> Result<(), StoreError>;

    /// The devices the Host has paired, in the order they paired.
    ///
    /// Read once at startup, like Addons and Watch progress: the Host holds them
    /// in memory and judges every frame a remote client sends against them, so
    /// this is not a per-frame read. What is stored is a device and the digest of
    /// its token, never the token itself.
    fn read_devices(&self) -> Result<Vec<Device>, StoreError>;

    /// Write one paired device, replacing whatever was there for its id.
    fn write_device(&self, device: &Device) -> Result<(), StoreError>;

    /// Take a paired device out by name: its token matches nothing from here on.
    fn remove_device(&self, id: &DeviceId) -> Result<(), StoreError>;

    /// The Addon list as of the last sync with the account, and whose it is;
    /// `None` before the first (ADR-0060 §3). It holds addresses.
    fn read_synced_addons(&self) -> Result<Option<SyncedList>, StoreError>;

    /// Replace it; `None` forgets it, so that the next sync is a first one.
    fn write_synced_addons(&self, synced: Option<&SyncedList>) -> Result<(), StoreError>;
}

/// What an import writes.
#[derive(Clone)]
pub struct Replacement {
    /// Its device preferences replace the device's; the rest of it is not read.
    pub device: Option<Preferences>,
    /// Profiles whose whole data goes before anything is written.
    pub cleared: Vec<ProfileId>,
    /// The profiles written; every other one stays. The merge base of each is
    /// forgotten: what was synced is not what it holds now.
    pub profiles: Vec<ProfileData>,
    /// Added; a link already kept for an id stays.
    pub title_links: Vec<TitleLink>,
    /// The profile record to keep with them.
    pub record: Option<ProfileRecord>,
}

/// What an import writes for one profile.
#[derive(Clone)]
pub struct ProfileData {
    pub profile: ProfileId,
    /// Its profile preferences replace the profile's.
    pub preferences: Preferences,
    /// Replaces the Addons, in this order.
    pub addons: Vec<Addon>,
    /// Written over the entries of the same Videos; every other one stays.
    pub watch: Vec<WatchProgress>,
}

// Counts only: an Addon's address is in here.
impl std::fmt::Debug for Replacement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Replacement")
            .field("profiles", &self.profiles.len())
            .field("title_links", &self.title_links.len())
            .finish_non_exhaustive()
    }
}

/// Something went wrong at the store, in the store's own terms.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("the store could not be read: {detail}")]
    Read { detail: String },
    #[error("the store could not be written: {detail}")]
    Write { detail: String },
    #[error("the store could not be prepared: {detail}")]
    Prepare { detail: String },
}

impl StoreError {
    pub fn read(error: impl std::fmt::Display) -> Self {
        Self::Read {
            detail: error.to_string(),
        }
    }

    pub fn write(error: impl std::fmt::Display) -> Self {
        Self::Write {
            detail: error.to_string(),
        }
    }

    pub fn prepare(error: impl std::fmt::Display) -> Self {
        Self::Prepare {
            detail: error.to_string(),
        }
    }
}

/// The seam's in-memory implementation.
///
/// It is what drives the Action surface in tests, and `failing_writes` is what
/// proves the Host leaves its state alone when the store refuses a change.
#[derive(Debug)]
pub struct InMemoryStore {
    memory: Arc<Memory>,
    profile: ProfileId,
}

impl Default for InMemoryStore {
    fn default() -> Self {
        Self {
            memory: Arc::default(),
            profile: ProfileId::local(),
        }
    }
}

#[derive(Debug, Default)]
struct ProfileMemory {
    /// `None` until written; only the profile's half of it is ever read.
    preferences: Option<Preferences>,
    addons: Vec<Addon>,
    watch: Vec<WatchProgress>,
    synced_addons: Option<SyncedList>,
}

/// What every handle of one store shares.
#[derive(Debug, Default)]
struct Memory {
    /// Only the device's half is ever read.
    device: Mutex<Preferences>,
    profiles: Mutex<BTreeMap<ProfileId, ProfileMemory>>,
    record: Mutex<ProfileRecord>,
    titles: Mutex<Vec<CachedTitle>>,
    title_links: Mutex<Vec<TitleLink>>,
    arm_misses: Mutex<Vec<ArmMiss>>,
    devices: Mutex<Vec<Device>>,
    failing_writes: AtomicBool,
    failing_replacement: AtomicBool,
}

impl InMemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start from preferences the Host would have found on disk.
    pub fn holding(preferences: Preferences) -> Self {
        let store = Self::new();
        store.keep_preferences(&preferences);
        store
    }

    /// The same, with Addons the Host would have found on disk too.
    pub fn holding_addons(self, addons: Vec<Addon>) -> Self {
        self.with_mine(|mine| mine.addons = addons);
        self
    }

    /// The same, with the Watch progress a previous run left behind.
    pub fn holding_watch(self, watch: Vec<WatchProgress>) -> Self {
        self.with_mine(|mine| mine.watch = watch);
        self
    }

    /// Read or change this handle's profile.
    fn with_mine<T>(&self, act: impl FnOnce(&mut ProfileMemory) -> T) -> T {
        act(self.profiles().entry(self.profile).or_default())
    }

    fn profiles(&self) -> std::sync::MutexGuard<'_, BTreeMap<ProfileId, ProfileMemory>> {
        self.memory
            .profiles
            .lock()
            .expect("the in-memory store is not poisoned")
    }

    fn keep_preferences(&self, preferences: &Preferences) {
        *self
            .memory
            .device
            .lock()
            .expect("the in-memory store is not poisoned") = preferences.clone();
        self.with_mine(|mine| mine.preferences = Some(preferences.clone()));
    }

    fn refuse_if_failing(&self) -> Result<(), StoreError> {
        if self.memory.failing_writes.load(Ordering::SeqCst) {
            return Err(StoreError::Write {
                detail: "the store is failing every write".to_owned(),
            });
        }
        Ok(())
    }

    /// The same, with the Titles a previous run kept.
    pub fn holding_titles(self, titles: Vec<CachedTitle>) -> Self {
        *self
            .memory
            .titles
            .lock()
            .expect("the in-memory store is not poisoned") = titles;
        self
    }

    /// The same, with the outside-id-to-TMDB links a previous run kept.
    pub fn holding_title_links(self, links: Vec<TitleLink>) -> Self {
        *self
            .memory
            .title_links
            .lock()
            .expect("the in-memory store is not poisoned") = links;
        self
    }

    /// The same, with the ARM misses a previous run kept.
    pub fn holding_arm_misses(self, misses: Vec<ArmMiss>) -> Self {
        *self
            .memory
            .arm_misses
            .lock()
            .expect("the in-memory store is not poisoned") = misses;
        self
    }

    /// The same, with the devices a previous run left paired.
    pub fn holding_devices(self, devices: Vec<Device>) -> Self {
        *self
            .memory
            .devices
            .lock()
            .expect("the in-memory store is not poisoned") = devices;
        self
    }

    /// Make every write fail — a store that is read-only, full, or gone.
    pub fn failing_writes(&self) -> &Self {
        self.memory.failing_writes.store(true, Ordering::SeqCst);
        self
    }

    /// The store that was failing takes writes again.
    pub fn working_writes(&self) -> &Self {
        self.memory.failing_writes.store(false, Ordering::SeqCst);
        self
    }

    /// Make only an import's write fail, leaving every other one working.
    pub fn failing_replacement(&self) -> &Self {
        self.memory
            .failing_replacement
            .store(true, Ordering::SeqCst);
        self
    }

    /// One locked look at what is persisted, for tests that assert the store was
    /// or was not touched.
    pub fn persisted(&self) -> Preferences {
        let device = self
            .memory
            .device
            .lock()
            .expect("the in-memory store is not poisoned")
            .clone();
        let profile = self.with_mine(|mine| mine.preferences.clone());
        Preferences::merged(device, profile.unwrap_or_default())
    }

    /// The same look, at the Addons.
    pub fn persisted_addons(&self) -> Vec<Addon> {
        self.with_mine(|mine| mine.addons.clone())
    }

    /// The same look, at the Watch progress.
    pub fn persisted_watch(&self) -> Vec<WatchProgress> {
        self.with_mine(|mine| mine.watch.clone())
    }

    /// The same look, at the kept Titles, oldest read first.
    pub fn persisted_titles(&self) -> Vec<CachedTitle> {
        let mut titles = self
            .memory
            .titles
            .lock()
            .expect("the in-memory store is not poisoned")
            .clone();
        titles.sort_by_key(|title| title.read_at);
        titles
    }

    /// The same look, at the kept outside-id-to-TMDB links.
    pub fn persisted_title_links(&self) -> Vec<TitleLink> {
        self.memory
            .title_links
            .lock()
            .expect("the in-memory store is not poisoned")
            .clone()
    }

    /// The same look, at the kept ARM misses.
    pub fn persisted_arm_misses(&self) -> Vec<ArmMiss> {
        self.memory
            .arm_misses
            .lock()
            .expect("the in-memory store is not poisoned")
            .clone()
    }

    /// The same look, at the paired devices.
    pub fn persisted_devices(&self) -> Vec<Device> {
        self.memory
            .devices
            .lock()
            .expect("the in-memory store is not poisoned")
            .clone()
    }
}

impl Store for InMemoryStore {
    fn for_profile(&self, profile: &ProfileId) -> Arc<dyn Store> {
        Arc::new(Self {
            memory: Arc::clone(&self.memory),
            profile: *profile,
        })
    }

    fn read_profiles(&self) -> Result<ProfileRecord, StoreError> {
        Ok(self
            .memory
            .record
            .lock()
            .expect("the in-memory store is not poisoned")
            .clone())
    }

    fn write_profiles(&self, record: &ProfileRecord) -> Result<(), StoreError> {
        self.refuse_if_failing()?;
        *self
            .memory
            .record
            .lock()
            .expect("the in-memory store is not poisoned") = record.clone();
        Ok(())
    }

    fn adopt_local(&self, into: &ProfileId, record: &ProfileRecord) -> Result<(), StoreError> {
        self.write_profiles(record)?;
        if *into == ProfileId::local() {
            return Ok(());
        }
        let mut profiles = self.profiles();
        let Some(local) = profiles.remove(&ProfileId::local()) else {
            return Ok(());
        };
        let target = profiles.entry(*into).or_default();
        target.preferences = local.preferences.or(target.preferences.take());
        target.synced_addons = local.synced_addons.or(target.synced_addons.take());
        target
            .addons
            .retain(|held| local.addons.iter().all(|addon| addon.id() != held.id()));
        target.addons.splice(0..0, local.addons);
        target
            .watch
            .retain(|held| local.watch.iter().all(|entry| entry.video != held.video));
        target.watch.extend(local.watch);
        Ok(())
    }

    fn read_profile_ids(&self) -> Result<Vec<ProfileId>, StoreError> {
        Ok(self
            .profiles()
            .iter()
            .filter(|(_, held)| {
                held.preferences.is_some() || !held.addons.is_empty() || !held.watch.is_empty()
            })
            .map(|(id, _)| *id)
            .collect())
    }

    fn read_all_watch_progress(&self) -> Result<Vec<(ProfileId, WatchProgress)>, StoreError> {
        let mut all: Vec<(ProfileId, WatchProgress)> = self
            .profiles()
            .iter()
            .flat_map(|(id, held)| held.watch.iter().map(|entry| (*id, entry.clone())))
            .collect();
        all.sort_by(|(id, entry), (other_id, other)| {
            (other.updated_at, id, &entry.video.id).cmp(&(
                entry.updated_at,
                other_id,
                &other.video.id,
            ))
        });
        Ok(all)
    }

    fn read_preferences(&self) -> Result<Preferences, StoreError> {
        Ok(self.persisted())
    }

    fn write_preferences(&self, preferences: &Preferences) -> Result<(), StoreError> {
        self.refuse_if_failing()?;
        self.keep_preferences(preferences);
        Ok(())
    }

    fn read_addons(&self) -> Result<Vec<Addon>, StoreError> {
        Ok(self.persisted_addons())
    }

    fn write_addons(&self, addons: &[Addon]) -> Result<(), StoreError> {
        self.refuse_if_failing()?;
        self.with_mine(|mine| mine.addons = addons.to_vec());
        Ok(())
    }

    fn replace_owner_data(&self, replacement: &Replacement) -> Result<(), StoreError> {
        if self.memory.failing_replacement.load(Ordering::SeqCst) {
            return Err(StoreError::Write {
                detail: "the store is failing the replacement".to_owned(),
            });
        }
        // Each of these refuses only when every write does, and this one
        // refuses first: nothing is half taken.
        self.refuse_if_failing()?;
        if let Some(device) = &replacement.device {
            *self
                .memory
                .device
                .lock()
                .expect("the in-memory store is not poisoned") = device.clone();
        }
        for profile in &replacement.cleared {
            self.profiles().remove(profile);
        }
        for data in &replacement.profiles {
            let handle = Self {
                memory: Arc::clone(&self.memory),
                profile: data.profile,
            };
            handle.with_mine(|mine| {
                mine.preferences = Some(data.preferences.clone());
                mine.addons = data.addons.clone();
                mine.synced_addons = None;
            });
            handle.replace_watch_progress(&[], &data.watch)?;
        }
        if let Some(record) = &replacement.record {
            *self
                .memory
                .record
                .lock()
                .expect("the in-memory store is not poisoned") = record.clone();
        }
        let mut links = self
            .memory
            .title_links
            .lock()
            .expect("the in-memory store is not poisoned");
        for link in &replacement.title_links {
            let kept = links
                .iter()
                .any(|held| held.r#type == link.r#type && held.source_id == link.source_id);
            if !kept {
                links.push(link.clone());
            }
        }
        Ok(())
    }

    fn read_watch_progress(&self) -> Result<Vec<WatchProgress>, StoreError> {
        let mut watch = self.persisted_watch();
        // The same order the real store reads in — most recently written first —
        // so a test cannot pass on an order production would not give.
        watch.sort_by_key(|entry| std::cmp::Reverse(entry.updated_at));
        Ok(watch)
    }

    fn write_watch_progress(&self, progress: &WatchProgress) -> Result<(), StoreError> {
        self.refuse_if_failing()?;
        self.with_mine(|mine| {
            // One entry per Video, and the one just written is the most recent:
            // the entry it replaces goes wherever it was, and the new one leads.
            mine.watch.retain(|entry| entry.video != progress.video);
            mine.watch.insert(0, progress.clone());
        });
        Ok(())
    }

    fn replace_watch_progress(
        &self,
        remove: &[VideoRef],
        write: &[WatchProgress],
    ) -> Result<(), StoreError> {
        self.refuse_if_failing()?;
        if remove.is_empty() && write.is_empty() {
            return Ok(());
        }
        self.with_mine(|mine| {
            mine.watch.retain(|entry| !remove.contains(&entry.video));
            for progress in write {
                mine.watch.retain(|entry| entry.video != progress.video);
                mine.watch.push(progress.clone());
            }
            mine.watch
                .sort_by_key(|entry| std::cmp::Reverse(entry.updated_at));
        });
        Ok(())
    }

    fn read_titles(&self) -> Result<Vec<CachedTitle>, StoreError> {
        Ok(self.persisted_titles())
    }

    fn write_title(&self, title: &CachedTitle) -> Result<(), StoreError> {
        if self.memory.failing_writes.load(Ordering::SeqCst) {
            return Err(StoreError::Write {
                detail: "the store is failing every write".to_owned(),
            });
        }

        let mut held = self
            .memory
            .titles
            .lock()
            .expect("the in-memory store is not poisoned");
        held.retain(|existing| existing.title.key != title.title.key);
        held.push(title.clone());
        Ok(())
    }

    fn remove_title(&self, key: &TitleKey) -> Result<(), StoreError> {
        if self.memory.failing_writes.load(Ordering::SeqCst) {
            return Err(StoreError::Write {
                detail: "the store is failing every write".to_owned(),
            });
        }

        self.memory
            .titles
            .lock()
            .expect("the in-memory store is not poisoned")
            .retain(|title| &title.title.key != key);
        Ok(())
    }

    fn read_title_links(&self) -> Result<Vec<TitleLink>, StoreError> {
        Ok(self.persisted_title_links())
    }

    fn write_title_link(&self, link: &TitleLink) -> Result<(), StoreError> {
        if self.memory.failing_writes.load(Ordering::SeqCst) {
            return Err(StoreError::Write {
                detail: "the store is failing every write".to_owned(),
            });
        }

        let mut held = self
            .memory
            .title_links
            .lock()
            .expect("the in-memory store is not poisoned");
        held.retain(|existing| {
            !(existing.r#type == link.r#type && existing.source_id == link.source_id)
        });
        held.push(link.clone());
        Ok(())
    }

    fn read_arm_misses(&self) -> Result<Vec<ArmMiss>, StoreError> {
        Ok(self.persisted_arm_misses())
    }

    fn write_arm_miss(&self, miss: &ArmMiss) -> Result<(), StoreError> {
        if self.memory.failing_writes.load(Ordering::SeqCst) {
            return Err(StoreError::Write {
                detail: "the store is failing every write".to_owned(),
            });
        }

        let mut held = self
            .memory
            .arm_misses
            .lock()
            .expect("the in-memory store is not poisoned");
        held.retain(|existing| {
            !(existing.r#type == miss.r#type && existing.source_id == miss.source_id)
        });
        held.push(miss.clone());
        Ok(())
    }

    fn remove_arm_miss(&self, r#type: &str, source_id: &str) -> Result<(), StoreError> {
        if self.memory.failing_writes.load(Ordering::SeqCst) {
            return Err(StoreError::Write {
                detail: "the store is failing every write".to_owned(),
            });
        }

        self.memory
            .arm_misses
            .lock()
            .expect("the in-memory store is not poisoned")
            .retain(|existing| !(existing.r#type == r#type && existing.source_id == source_id));
        Ok(())
    }

    fn read_devices(&self) -> Result<Vec<Device>, StoreError> {
        Ok(self
            .memory
            .devices
            .lock()
            .expect("the in-memory store is not poisoned")
            .clone())
    }

    fn write_device(&self, device: &Device) -> Result<(), StoreError> {
        if self.memory.failing_writes.load(Ordering::SeqCst) {
            return Err(StoreError::Write {
                detail: "the store is failing every write".to_owned(),
            });
        }

        let mut held = self
            .memory
            .devices
            .lock()
            .expect("the in-memory store is not poisoned");
        // One row per device, in paired order: a device written again keeps its
        // place.
        match held
            .iter_mut()
            .find(|existing| existing.id() == device.id())
        {
            Some(existing) => *existing = device.clone(),
            None => held.push(device.clone()),
        }
        Ok(())
    }

    fn remove_device(&self, id: &DeviceId) -> Result<(), StoreError> {
        if self.memory.failing_writes.load(Ordering::SeqCst) {
            return Err(StoreError::Write {
                detail: "the store is failing every write".to_owned(),
            });
        }

        self.memory
            .devices
            .lock()
            .expect("the in-memory store is not poisoned")
            .retain(|device| device.id() != id);
        Ok(())
    }

    fn read_synced_addons(&self) -> Result<Option<SyncedList>, StoreError> {
        Ok(self.with_mine(|mine| mine.synced_addons.clone()))
    }

    fn write_synced_addons(&self, synced: Option<&SyncedList>) -> Result<(), StoreError> {
        self.refuse_if_failing()?;
        self.with_mine(|mine| mine.synced_addons = synced.cloned());
        Ok(())
    }
}
