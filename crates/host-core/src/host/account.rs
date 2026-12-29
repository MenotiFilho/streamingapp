//! Account sync, run off the change lock (#455).
//!
//! Every piece is three steps: take what it needs under the lock, reach the
//! account (and TMDB, and an Addon) with the lock released, then take the lock
//! again and merge against the Watch progress as it is at that moment. The
//! account is judged again there, so a result for one that was signed out of
//! meanwhile is dropped.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::pull::run_title_pull;
use super::{addon_sync, profiles, Host};
use crate::background::{Owner, Push, SyncJob};
use crate::profile::ProfileId;
use crate::progress::{finished, TitleCard, TitleStub, WatchProgress};
use crate::request::{ResourceRequest, TitleRef, VideoRef, META};
use crate::secret::CredentialKind;
use crate::shared::Shared;
use crate::snapshot::Snapshot;
use crate::stremio::StremioApi;
use crate::sync::{
    account_order, is_account_safe, merge_for_account, respell_order, spelling_of, to_local_video,
    Merged, RemoteItem,
};
use crate::title_link::TitleLinks;
use crate::tmdb;
use crate::view::HostView;
use crate::watch_migrate;

/// How a piece of sync reaches the Host: through the door's lock, or directly
/// where the caller already owns it.
pub(crate) trait Reach {
    fn reach<T>(&mut self, step: impl FnOnce(&mut Host) -> T) -> T;
}

impl Reach for &Mutex<Host> {
    fn reach<T>(&mut self, step: impl FnOnce(&mut Host) -> T) -> T {
        step(&mut self.lock().expect("nothing panics while holding the Host"))
    }
}

impl Reach for &mut Host {
    fn reach<T>(&mut self, step: impl FnOnce(&mut Host) -> T) -> T {
        step(self)
    }
}

/// Run one piece of sync, and answer whether it moved Watch progress.
pub(crate) fn run(mut host: impl Reach, job: SyncJob) -> bool {
    // Nothing is sent, and nothing merged, before Stremio has said whose the
    // key is.
    let identified = profiles::identify(&mut host, matches!(job, SyncJob::Pull { .. }));
    let moved = match job {
        SyncJob::Push(push) => run_push(&mut host, &push),
        SyncJob::Pull { epoch } => run_pull(&mut host, epoch),
        SyncJob::TitlePull { epoch, title } => run_title_pull(&mut host, epoch, &title),
    };
    moved || identified
}

/// What a piece of sync carries off the lock.
pub(super) struct Start {
    pub(super) stremio: Arc<dyn StremioApi>,
    pub(super) key: String,
    /// Whose Watch progress and Addons this is, and whose key `key` is.
    pub(super) profile: ProfileId,
    /// [`Host::account_writes`].
    writes: Arc<Mutex<()>>,
    /// Watch progress and the time as the sync began: what tells an entry that
    /// moved while it ran.
    watch: Vec<WatchProgress>,
    at: i64,
    pub(super) view: HostView,
    shared: Shared,
}

impl Start {
    pub(super) fn writes(&self) -> Arc<Mutex<()>> {
        self.writes.clone()
    }
}

fn run_push(host: &mut impl Reach, push: &Push) -> bool {
    let Some(start) = host.reach(|host| host.begin_write(&push.owner)) else {
        return false;
    };
    let (r#type, title) = (push.r#type.as_str(), push.title.as_str());
    let ids = account_ids(&start, r#type, title);
    if ids.is_empty() {
        return false;
    }
    let writing = start.writes();
    let _writing = writing.lock().expect("nothing panics while writing");
    let Ok(items) = start.stremio.library(&start.key, Some(&ids)) else {
        return false;
    };
    let held: Vec<RemoteItem> = items
        .iter()
        .filter_map(|raw| RemoteItem::parse(raw.clone()).ok())
        .filter(|item| is_of_title(item, r#type, &ids))
        .collect();
    let (account_id, remote) = if held.is_empty() {
        // Only an IMDb id is ever created under (ADR-0061 §2).
        let Some(imdb) = ids.into_iter().find(|id| tmdb::is_imdb_id(id)) else {
            return false;
        };
        // A write replaces the whole document: an item already under that id,
        // though not this Title's, would be lost.
        if items.iter().any(|raw| raw["_id"] == imdb.as_str()) {
            return false;
        }
        (imdb, None)
    } else {
        // The one touched last of those that can be written to; a tie goes to
        // the IMDb one. Where none can, nothing is written and none is created.
        let written = held
            .into_iter()
            .filter_map(|item| Some((account_spelling(&item, &ids)?, item)))
            .max_by_key(|(_, item)| (item.mtime(), tmdb::is_imdb_id(item.id())));
        let Some((spelling, item)) = written else {
            return false;
        };
        (spelling, Some(item))
    };
    let order = order_for(&start, &push.watch, &account_id, remote.as_ref());

    let merged = host.reach(|host| {
        let watch = host
            .stands(&push.owner)
            .then(|| host.watch_of(start.profile))
            .flatten()?;
        Some({
            // What comes in is merged with the Watch progress as it is now;
            // what goes out is what was owed.
            let merged = merge_for_account(
                &entries_of(&watch, Some(r#type), title),
                remote.as_ref(),
                order.as_deref(),
                &account_id,
                host.clock.now_millis(),
            );
            let owed = merge_for_account(
                &push.watch,
                remote.as_ref(),
                order.as_deref(),
                &account_id,
                host.clock.now_millis(),
            );
            // A Title read for its episode order can move a card too.
            let moved = host.adopt_synced(merged.local, &start) | start.view.moved();
            if moved {
                host.revision += 1;
            }
            (moved, owed.remote)
        })
    });
    let Some((moved, item)) = merged else {
        return false;
    };
    // A refused write is a sync that did not happen: the Host's own progress is
    // already kept.
    if let Some(item) = item.filter(|item| is_account_safe(item, remote.as_ref())) {
        let _ = start.stremio.put_library(&start.key, &[item.into_value()]);
    }
    moved
}

fn run_pull(host: &mut impl Reach, epoch: u64) -> bool {
    let start = host.reach(|host| {
        let start = host.begin_sync(epoch);
        // With no account there is no Library to read: the cache's bound can be
        // settled now, with nothing more to protect than Watch progress.
        if host.account_epoch == epoch && !host.closed() && host.account().is_none() {
            let now = host.clock.now_millis();
            host.settle_titles(&[], now);
        }
        start
    });
    let Some(start) = start else {
        return false;
    };
    let Ok(items) = start.stremio.library(&start.key, None) else {
        return false;
    };
    if !items.is_empty() {
        link_unlinked_tmdb_watch(&start);
    }
    let parsed: Vec<RemoteItem> = items
        .iter()
        .filter_map(|raw| RemoteItem::parse(raw.clone()).ok())
        .collect();
    let orders = orders_for(&start, &parsed);

    host.reach(|host| host.commit_pull(epoch, &start, &items, &parsed, &orders))
}

/// The episode order each pulled item's merge needs, read off the lock.
pub(super) fn orders_for(start: &Start, parsed: &[RemoteItem]) -> HashMap<String, Vec<String>> {
    // By the item's id: two items of one Title may spell their Videos apart.
    let mut orders: HashMap<String, Vec<String>> = HashMap::new();
    for item in parsed {
        let pulled = {
            let links = start.shared.title_links();
            pulled_title(&links, &start.watch, item)
        };
        let Some((local_id, account_id)) = pulled else {
            continue;
        };
        let held = entries_of(&start.watch, item.r#type(), &local_id);
        if let Some(order) = order_for(start, &held, &account_id, Some(item)) {
            orders.insert(item.id().to_owned(), order);
        }
    }
    orders
}

impl Host {
    /// Owe the account a Title's progress.
    pub(super) fn queue_push(&mut self, r#type: &str, title: &str) {
        let watch = entries_of(self.state.watch(), Some(r#type), title);
        if self.stremio.is_none() || watch.is_empty() {
            return;
        }
        let Some(owner) = self.owner() else {
            return;
        };
        let push = Push {
            owner,
            r#type: r#type.to_owned(),
            title: title.to_owned(),
            watch,
        };
        self.shared.background().enqueue_push(push);
    }

    pub(crate) fn queue_pull(&mut self) {
        self.queue_addon_sync();
        self.queue_addon_read();
        self.shared.background().enqueue_pull(self.account_epoch);
    }

    pub(crate) fn take_push(&mut self) -> Option<SyncJob> {
        self.shared.background().take_push().map(SyncJob::Push)
    }

    /// Run the account sync waiting, inline, and answer a Snapshot where it
    /// moved something. The windowed Host runs this through
    /// [`crate::HostDoor::sync`], off the change lock; this form is for tests
    /// and direct callers.
    pub fn sync(&mut self) -> Option<Snapshot> {
        let mut moved = false;
        // Pushes first: they are short, and a pull downloads the whole Library.
        loop {
            if self.take_relist() {
                moved |= profiles::relist(&mut *self);
            } else if let Some(job) = self.take_push().or_else(|| self.take_pull()) {
                moved |= run(&mut *self, job);
            } else if let Some(job) = self.take_addon_sync() {
                moved |= addon_sync::run(&mut *self, job);
            } else {
                break;
            }
        }
        moved.then(|| self.snapshot())
    }

    /// Merge what the Stremio account holds into the Host's Watch progress:
    /// remote progress that is newer than the Host's record is taken in.
    ///
    /// The Host's *open* (#30): the shell does this once at startup, and signing
    /// in queues it too. It *pulls* and does not push: what the Host has that
    /// the account does not is pushed when the owner pauses or stops, which is
    /// when it is known to be the newer write.
    ///
    /// With no account signed in it asks nothing, and a Stremio that cannot
    /// answer leaves the Host's Watch progress as it was.
    pub fn pull_remote(&mut self) -> Option<Snapshot> {
        self.queue_pull();
        self.sync()
    }

    /// The Host is going away: write down where the Stream got to, and tell the
    /// account where one is signed in (#30). Answers whether an account was
    /// told, so the shell can *say* what it did.
    pub fn shutdown(&mut self) -> bool {
        let account = self.begin_shutdown();
        while let Some(job) = self.take_push() {
            run(&mut *self, job);
        }
        account
    }

    /// Everything leaving does but reach the account: the last position is
    /// written and its push queued. Answers whether an account is held.
    pub(crate) fn begin_shutdown(&mut self) -> bool {
        // Nothing still being found may open in a Host that is leaving.
        self.cancel_plays();
        self.end_code_wait();
        self.stream += 1;
        let now = self.clock.now_millis();
        if let Some(entry) = self.state.refresh_watch(now, true) {
            let _ = self.store.write_watch_progress(&entry);
        }

        let account = self.account().is_some();
        if account {
            if let Some(title) = self.playing_title() {
                let (r#type, id) = (title.r#type().to_owned(), title.id().to_owned());
                self.queue_push(&r#type, &id);
            }
        }
        // Another profile's push may be waiting, with a key of its own.
        let waiting: Vec<ProfileId> = self
            .shared
            .background()
            .push_owners()
            .map(|owner| self.resolved(owner).profile)
            .collect();
        account
            || waiting
                .into_iter()
                .any(|profile| self.account_of(profile).is_some())
    }

    pub(super) fn begin_sync(&mut self, epoch: u64) -> Option<Start> {
        if self.account_epoch != epoch {
            return None;
        }
        self.start_for(self.profiles.open?)
    }

    /// Whose a write asked for now is; nobody's with no profile open.
    pub(super) fn owner(&self) -> Option<Owner> {
        Some(Owner {
            account: self.profiles.account.clone(),
            profile: self.profiles.open?,
            sign_ins: self.sign_ins,
            sign_outs: self.sign_outs,
        })
    }

    /// Whether the key a write was asked under is still its profile's. A
    /// profile's own key is not moved by signing in again; the signed-in key is.
    /// Signed out, no profile's is.
    pub(super) fn stands(&self, owner: &Owner) -> bool {
        let owner = self.resolved(owner);
        self.state.protection().stremio_held
            && self.profiles.owner_known
            && owner.sign_outs == self.sign_outs
            && owner.account == self.profiles.account
            && (self.profiles.key_of(owner.profile) != CredentialKind::StremioAuthKey
                || owner.sign_ins == self.sign_ins)
    }

    /// A write asked for before the Host knew its owner is the adopting
    /// profile's.
    fn resolved(&self, owner: &Owner) -> Owner {
        match self.adopted {
            Some((sign_ins, profile))
                if owner.sign_ins == sign_ins
                    && ((owner.account.is_none() && owner.profile == ProfileId::local())
                        || owner.profile == ProfileId::pending()) =>
            {
                Owner {
                    account: self.profiles.account.clone(),
                    profile,
                    ..owner.clone()
                }
            }
            _ => owner.clone(),
        }
    }

    /// Begin a write owed to `owner`, in use or not.
    fn begin_write(&mut self, owner: &Owner) -> Option<Start> {
        self.stands(owner)
            .then(|| self.start_for(self.resolved(owner).profile))
            .flatten()
    }

    pub(super) fn start_for(&self, profile: ProfileId) -> Option<Start> {
        if !self.profiles.owner_known {
            return None;
        }
        let (stremio, key) = self.account_of(profile)?;
        let view = if profile == self.data_profile() {
            self.view()
        } else {
            let addons = self.store.for_profile(&profile).read_addons().ok()?;
            self.view_holding(addons, Some(profile))
        };
        Some(Start {
            stremio,
            key,
            profile,
            writes: self.account_writes.clone(),
            watch: self.watch_of(profile)?,
            at: self.clock.now_millis(),
            view,
            shared: self.shared.clone(),
        })
    }

    /// The profile's Watch progress: held where it is in use, else in the store.
    pub(super) fn watch_of(&self, profile: ProfileId) -> Option<Vec<WatchProgress>> {
        if profile == self.data_profile() {
            Some(self.state.watch().to_vec())
        } else {
            self.store.for_profile(&profile).read_watch_progress().ok()
        }
    }

    pub(super) fn commit_pull(
        &mut self,
        epoch: u64,
        start: &Start,
        items: &[Value],
        parsed: &[RemoteItem],
        orders: &HashMap<String, Vec<String>>,
    ) -> bool {
        if self.account_epoch != epoch || self.profiles.open != Some(start.profile) {
            return false;
        }
        let now = self.clock.now_millis();
        let mut moved = self.merge_pulled(start, parsed, orders);

        // The Library is read after the Title cache, so this is the one moment
        // the bound can tell a Library-only Title from a cache entry nobody
        // protects — now including the progress this pull just merged
        // (ADR-0038 §1). A Library that could not be read settles nothing:
        // evicting a Title the row needs is the worse error.
        self.settle_titles(items, now);

        // The Library is read at startup, so its Titles are read ahead here.
        // Remote progress that arrived with it joins the row, and any Title it
        // named that the Host had not seen is read ahead too (#277).
        self.queue_library_read_ahead(items, now);
        self.queue_watch_read_ahead(false, now);

        moved |= start.view.moved();
        if moved {
            self.revision += 1;
        }
        moved
    }

    /// Merge each pulled item into the local Title it belongs to. One the Host
    /// has no Watch progress in is taken where the account's own row shows it.
    pub(super) fn merge_pulled(
        &mut self,
        start: &Start,
        parsed: &[RemoteItem],
        orders: &HashMap<String, Vec<String>>,
    ) -> bool {
        let row = account_row(parsed);
        let mut moved = false;
        for item in parsed {
            let pulled = {
                let links = self.shared.title_links();
                pulled_title(&links, self.state.watch(), item)
            };
            let Some((local_id, account_id)) = pulled else {
                if row.contains(item.id()) {
                    moved |= self.take_started_elsewhere(item);
                }
                continue;
            };
            let order = orders.get(item.id());
            let merged = self.merged_title(
                item.r#type(),
                &local_id,
                &account_id,
                Some(item),
                order.map(Vec::as_slice),
            );
            moved |= self.adopt_synced(merged.local, start);
        }
        moved
    }

    /// Keep a Title begun on another device as this Host's own Watch progress
    /// (ADR-0061 §4).
    fn take_started_elsewhere(&mut self, item: &RemoteItem) -> bool {
        let entry = {
            let links = self.shared.title_links();
            started_elsewhere(&links, item)
        };
        // A Video just opened here has a position of its own coming.
        let Some(entry) = entry.filter(|entry| !self.is_loaded(&entry.video)) else {
            return false;
        };
        let _ = self.store.write_watch_progress(&entry);
        self.state.merge_watch(entry);
        // It may be under an outside id: linked to TMDB's like any other.
        self.watch_migration_pending |= watch_migrate::has_candidates(self.state.watch());
        true
    }

    /// What merging a Title's entries, as they are now, with the account's item
    /// for it decides.
    fn merged_title(
        &self,
        title_type: Option<&str>,
        title: &str,
        account_id: &str,
        remote: Option<&RemoteItem>,
        order: Option<&[String]>,
    ) -> Merged {
        let local = entries_of(self.state.watch(), title_type, title);
        merge_for_account(&local, remote, order, account_id, self.clock.now_millis())
    }

    /// Keep entries that were merged in from the account, in state and in the
    /// store. A Video that is loaded, or that was played while the sync ran,
    /// keeps its own position: only the watched mark is taken. A store that
    /// refuses one has lost that write and not the merge: the next one will
    /// find the account still newer.
    ///
    /// Entries of a profile that is not in use are written to its own rows, and
    /// move nothing a client sees.
    fn adopt_synced(&mut self, entries: Vec<WatchProgress>, start: &Start) -> bool {
        if start.profile != self.data_profile() {
            self.adopt_parked(entries, start);
            return false;
        }
        let mut moved = false;
        for entry in entries {
            let loaded = self
                .state
                .playback()
                .chosen()
                .is_some_and(|chosen| chosen.now_playing.video == entry.video);
            let live = self.state.watch().iter().find(|w| w.video == entry.video);
            let Some(entry) = adopted(entry, live, loaded, start) else {
                continue;
            };
            let _ = self.store.write_watch_progress(&entry);
            self.state.merge_watch(entry);
            moved = true;
        }
        moved
    }

    fn adopt_parked(&self, entries: Vec<WatchProgress>, start: &Start) {
        let store = self.store.for_profile(&start.profile);
        let Ok(held) = store.read_watch_progress() else {
            return;
        };
        for entry in entries {
            let live = held.iter().find(|w| w.video == entry.video);
            if let Some(entry) = adopted(entry, live, false, start) {
                let _ = store.write_watch_progress(&entry);
            }
        }
    }
}

/// What to keep of a merged entry beside the one held now: the held one's
/// position where the Video is loaded or moved while the sync ran, taking only
/// the watched mark, and `None` where that leaves nothing to write.
fn adopted(
    mut entry: WatchProgress,
    live: Option<&WatchProgress>,
    loaded: bool,
    start: &Start,
) -> Option<WatchProgress> {
    if let Some(live) = live {
        if loaded || (live.updated_at >= start.at && !start.watch.contains(live)) {
            if live.watched || !entry.watched {
                return None;
            }
            entry = live.clone();
            entry.watched = true;
        }
    }
    Some(entry)
}

/// Every entry the Host has in one Title.
fn entries_of(
    watch: &[WatchProgress],
    title_type: Option<&str>,
    title: &str,
) -> Vec<WatchProgress> {
    watch
        .iter()
        .filter(|entry| {
            entry.title.id() == title
                && title_type.is_none_or(|r#type| entry.title.r#type() == r#type)
        })
        .cloned()
        .collect()
}

/// Resolve any unlinked local `tmdb:<id>` Watch progress entries via TMDB
/// `/external_ids` before scanning a pulled Stremio library.
///
/// Asking once per unlinked local `tmdb:` entry (typically zero or a few)
/// keeps the link in `title_links` and avoids asking TMDB `/find` once per
/// unrelated item in a large Stremio library.
fn link_unlinked_tmdb_watch(start: &Start) {
    let unlinked: Vec<(tmdb::Kind, tmdb::TmdbId)> = {
        let links = start.shared.title_links();
        let mut pending = Vec::new();
        for entry in &start.watch {
            let r#type = entry.title.r#type();
            let Some(kind) = tmdb::Kind::parse(r#type) else {
                continue;
            };
            let Some(tmdb_id) = entry
                .title
                .id()
                .strip_prefix("tmdb:")
                .and_then(tmdb::TmdbId::parse)
            else {
                continue;
            };
            if links.imdb_for_tmdb(r#type, tmdb_id).is_none() && !pending.contains(&(kind, tmdb_id))
            {
                pending.push((kind, tmdb_id));
            }
        }
        pending
    };
    for (kind, tmdb_id) in unlinked {
        let _ = start.view.tmdb_imdb(kind, tmdb_id);
    }
}

/// Resolve the local Title id matching a pulled account item: through a kept
/// whole-title link (scoped by `type`) first, then direct id match
/// (legacy/unmapped).
fn local_title_for_remote(
    links: &TitleLinks,
    watch: &[WatchProgress],
    item: &RemoteItem,
) -> Option<String> {
    let item_type = item.r#type();
    let item_id = item.id();

    if let Some(r#type) = item_type {
        if let Some(tmdb_id) = links.tmdb_for(r#type, item_id) {
            let tmdb_spelling = tmdb::video_spelling(tmdb_id, None);
            if watch
                .iter()
                .any(|entry| entry.title.r#type() == r#type && entry.title.id() == tmdb_spelling)
            {
                return Some(tmdb_spelling);
            }
        }
    }

    let held = |title: &str| {
        watch.iter().any(|entry| {
            entry.title.id() == title
                && item_type.is_none_or(|r#type| entry.title.r#type() == r#type)
        })
    };
    if held(item_id) {
        return Some(item_id.to_owned());
    }
    // A Title the Host knows by IMDb id, held by the account under TMDB's.
    let tmdb_id = item_id
        .strip_prefix("tmdb:")
        .and_then(tmdb::TmdbId::parse)?;
    links
        .imdb_for_tmdb(item_type?, tmdb_id)
        .filter(|imdb| held(imdb))
}

/// The local Title a pulled item is merged into, and what the item spells that
/// Title's Videos under. `None` where there is none, or the item is not to be
/// trusted or read.
fn pulled_title(
    links: &TitleLinks,
    watch: &[WatchProgress],
    item: &RemoteItem,
) -> Option<(String, String)> {
    if item.id().starts_with("tmdb:") && item.r#type().is_none() {
        return None;
    }
    let local_id = local_title_for_remote(links, watch, item)?;
    let account_id = account_id_for(links, item, &local_id)?;
    Some((local_id, account_id))
}

/// What the item spells the Videos of the local Title `local_id` under.
fn account_id_for(links: &TitleLinks, item: &RemoteItem, local_id: &str) -> Option<String> {
    let mut ids = vec![local_id.to_owned()];
    if let Some(r#type) = item.r#type() {
        let tmdb_id = local_id.strip_prefix("tmdb:").and_then(tmdb::TmdbId::parse);
        ids.extend(match tmdb_id {
            Some(id) => links.imdb_for_tmdb(r#type, id),
            None => links
                .tmdb_for(r#type, local_id)
                .map(|id| tmdb::video_spelling(id, None)),
        });
    }
    account_spelling(item, &ids)
}

/// How many Titles begun elsewhere the account's row holds: as many as
/// Stremio's own does.
const ACCOUNT_ROW: usize = 100;

/// The ids in the account's own Continue watching, the newest of them.
fn account_row(items: &[RemoteItem]) -> HashSet<String> {
    let mut row: Vec<(i64, &str)> = items
        .iter()
        .filter(|item| item.in_continue_watching())
        .filter_map(|item| Some((item.mtime()?, item.id())))
        .collect();
    row.sort_unstable_by(|one, other| other.cmp(one));
    row.truncate(ACCOUNT_ROW);
    row.into_iter().map(|(_, id)| id.to_owned()).collect()
}

/// The Watch progress an account's item stands for in a Title the Host has
/// none in, written when the account's was. A film the account has watched
/// through is watched, as the merge has it.
fn started_elsewhere(links: &TitleLinks, item: &RemoteItem) -> Option<WatchProgress> {
    let r#type = item.r#type()?;
    let movie = tmdb::Kind::parse(r#type)? == tmdb::Kind::Movie;
    let local_id = links
        .tmdb_for(r#type, item.id())
        .map_or_else(|| item.id().to_owned(), |id| tmdb::video_spelling(id, None));
    let account_id = account_id_for(links, item, &local_id)?;
    let video = to_local_video(&local_id, &account_id, item.video_id()?, movie)?;
    let title = TitleStub::parse(&TitleCard {
        addon: None,
        id: local_id,
        r#type: r#type.to_owned(),
        name: item.name().unwrap_or_default().to_owned(),
        poster: item.poster().map(str::to_owned),
        background: None,
        logo: None,
    })
    .ok()?;
    let video = VideoRef::parse(r#type, &video).ok()?;
    let position = item.offset_seconds();
    let mut entry = WatchProgress::starting(video, title, position, item.mtime()?);
    entry.duration = item.duration_seconds();
    entry.watched = (movie && item.times_watched() > 0)
        || position
            .zip(entry.duration)
            .is_some_and(|(at, of)| finished(at, of, &[]));
    Some(entry)
}

/// What an item spells a Title's Videos under. An item of TMDB's has to show
/// it; any other falls back to its own id, as a saved series never played shows
/// nothing.
pub(super) fn account_spelling(item: &RemoteItem, title_ids: &[String]) -> Option<String> {
    spelling_of(item, title_ids)
        .or_else(|| (!item.id().starts_with("tmdb:")).then(|| item.id().to_owned()))
}

/// Whether an item the account answered with is the Title's. A film and a series
/// can share a TMDB number, so a TMDB item has to say it is the same type.
pub(super) fn is_of_title(item: &RemoteItem, r#type: &str, ids: &[String]) -> bool {
    ids.iter().any(|id| id == item.id())
        && match item.r#type() {
            Some(held) => held == r#type,
            None => !item.id().starts_with("tmdb:"),
        }
}

/// The ids the account may hold a local Title under: IMDb's, then TMDB's. Empty
/// for a Title with neither.
pub(super) fn account_ids(start: &Start, title_type: &str, title: &str) -> Vec<String> {
    let kind = tmdb::Kind::parse(title_type);
    if tmdb::is_imdb_id(title) {
        let tmdb_id = kind.and_then(|kind| start.view.imdb_tmdb(kind, title));
        let tmdb_id = tmdb_id.map(|id| tmdb::video_spelling(id, None));
        return std::iter::once(title.to_owned()).chain(tmdb_id).collect();
    }
    let tmdb_id = title.strip_prefix("tmdb:").and_then(tmdb::TmdbId::parse);
    let (Some(tmdb_id), Some(kind)) = (tmdb_id, kind) else {
        return Vec::new();
    };
    let imdb = start.view.tmdb_imdb(kind, tmdb_id);
    imdb.into_iter().chain([title.to_owned()]).collect()
}

/// The Title's Videos, where the merge can need them: they are read only when
/// an episode is watched on one side or the other, so a merge of plain
/// positions is not a fetch per Title.
pub(super) fn order_for(
    start: &Start,
    local: &[WatchProgress],
    account_id: &str,
    remote: Option<&RemoteItem>,
) -> Option<Vec<String>> {
    let stub = &local.first()?.title;
    let matters = local.iter().any(|entry| entry.watched)
        || remote.is_some_and(|item| item.watched().is_some());
    matters
        .then(|| videos_of(start, stub, account_id))
        .flatten()
}

/// The ids of a Title's Videos in the account's spelling (`account_id:s:e`) —
/// what places an episode in Stremio's watched bitfield.
///
/// For a TMDB Title, reads the TMDB Title cache (falling back to
/// [`HostView::read_discovered`]) and respells from each Video's
/// `(season, episode)`, with or without a source Addon (ADR-0048). For an
/// unmapped Title, asks its source Addon's `meta` where configured, enabled,
/// and answering.
fn videos_of(start: &Start, stub: &TitleStub, account_id: &str) -> Option<Vec<String>> {
    if stub.r#type() == "movie" {
        return None;
    }
    if let Some(tmdb_id) = stub
        .id()
        .strip_prefix("tmdb:")
        .and_then(tmdb::TmdbId::parse)
    {
        let kind = tmdb::Kind::parse(stub.r#type())?;
        let videos = match start.view.cached_for_tmdb(tmdb_id, kind, start.at) {
            Some(held) if !held.title.videos.is_empty() => held.title.videos,
            _ => {
                let read = start.view.read_discovered(tmdb_id, kind, None).ok()?;
                start.view.keep_title(&read, None, start.at);
                read.title.videos
            }
        };
        let order = respell_order(account_id, &videos);
        return (!order.is_empty()).then_some(order);
    }

    let source = stub.addon()?;
    let addon = start
        .view
        .addons()
        .iter()
        .find(|addon| addon.id() == source && addon.is_enabled())?;
    let requested = ResourceRequest::new(META, stub.r#type(), stub.id());
    if !addon.manifest().answers(&requested) {
        return None;
    }
    let asked = TitleRef::parse(stub.r#type(), stub.id()).ok()?;
    let title = start.view.fetch_title(addon, &asked, &requested).ok()?;

    if account_id != stub.id() {
        return Some(respell_order(account_id, &title.videos));
    }
    let ordered = account_order(&title.videos);
    Some(ordered.into_iter().map(|video| video.id.clone()).collect())
}
