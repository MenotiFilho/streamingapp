//! Account sync, run off the change lock (#455).
//!
//! Every piece is three steps: take what it needs under the lock, reach the
//! account (and TMDB, and an Addon) with the lock released, then take the lock
//! again and merge against the Watch progress as it is at that moment. The
//! account is judged again there, so a result for one that was signed out of
//! meanwhile is dropped.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::{addon_sync, Host};
use crate::background::{Push, SyncJob};
use crate::progress::{TitleStub, WatchProgress};
use crate::request::{ResourceRequest, TitleRef, META};
use crate::snapshot::Snapshot;
use crate::stremio::StremioApi;
use crate::sync::{is_account_safe, merge_for_account, respell_order, Merged, RemoteItem};
use crate::title_link::TitleLinks;
use crate::tmdb;
use crate::view::HostView;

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
    match job {
        SyncJob::Push(push) => run_push(&mut host, &push),
        SyncJob::Pull { epoch } => run_pull(&mut host, epoch),
    }
}

/// What a piece of sync carries off the lock.
struct Start {
    stremio: Arc<dyn StremioApi>,
    key: String,
    /// Watch progress and the time as the sync began: what tells an entry that
    /// moved while it ran.
    watch: Vec<WatchProgress>,
    at: i64,
    view: HostView,
    links: Arc<Mutex<TitleLinks>>,
}

fn run_push(host: &mut impl Reach, push: &Push) -> bool {
    let Some(start) = host.reach(|host| host.begin_sync(push.epoch)) else {
        return false;
    };
    let (r#type, title) = (push.r#type.as_str(), push.title.as_str());
    let Some(account_id) = account_id_for_title(&start, r#type, title) else {
        return false;
    };
    let ids = [account_id.clone()];
    let Ok(items) = start.stremio.library(&start.key, Some(&ids)) else {
        return false;
    };
    let remote = items
        .into_iter()
        .filter_map(|raw| RemoteItem::parse(raw).ok())
        .find(|item| item.id() == account_id && item.r#type().is_none_or(|held| held == r#type));
    let order = order_for(&start, &push.watch, &account_id, remote.as_ref());

    let merged = host.reach(|host| {
        (host.account_epoch == push.epoch).then(|| {
            // What comes in is merged with the Watch progress as it is now;
            // what goes out is what was owed.
            let merged = host.merged_title(
                Some(r#type),
                title,
                &account_id,
                remote.as_ref(),
                order.as_deref(),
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
    if let Some(item) = item.filter(is_account_safe) {
        let _ = start.stremio.put_library(&start.key, &[item.into_value()]);
    }
    moved
}

fn run_pull(host: &mut impl Reach, epoch: u64) -> bool {
    let start = host.reach(|host| {
        let start = host.begin_sync(epoch);
        // With no account there is no Library to read: the cache's bound can be
        // settled now, with nothing more to protect than Watch progress.
        if host.account_epoch == epoch && host.account().is_none() {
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
    let mut orders: HashMap<(Option<String>, String), Vec<String>> = HashMap::new();
    for item in &parsed {
        let local_id = {
            let links = start
                .links
                .lock()
                .expect("the title links are not poisoned");
            local_title_for_remote(&links, &start.watch, item)
        };
        let Some(local_id) = local_id else {
            continue;
        };
        let held = entries_of(&start.watch, item.r#type(), &local_id);
        if let Some(order) = order_for(&start, &held, item.id(), Some(item)) {
            orders.insert((item.r#type().map(str::to_owned), local_id), order);
        }
    }

    host.reach(|host| host.commit_pull(epoch, &start, &items, &parsed, &orders))
}

impl Host {
    /// Owe the account a Title's progress.
    pub(super) fn queue_push(&mut self, r#type: &str, title: &str) {
        let watch = entries_of(self.state.watch(), Some(r#type), title);
        if self.stremio.is_none() || watch.is_empty() {
            return;
        }
        let push = Push {
            epoch: self.account_epoch,
            r#type: r#type.to_owned(),
            title: title.to_owned(),
            watch,
        };
        self.background
            .lock()
            .expect("the background queue is not poisoned")
            .enqueue_push(push);
    }

    pub(crate) fn queue_pull(&mut self) {
        self.queue_addon_sync();
        self.background
            .lock()
            .expect("the background queue is not poisoned")
            .enqueue_pull(self.account_epoch);
    }

    pub(crate) fn take_push(&mut self) -> Option<SyncJob> {
        self.background
            .lock()
            .expect("the background queue is not poisoned")
            .take_push()
            .map(SyncJob::Push)
    }

    pub(crate) fn take_pull(&mut self) -> Option<SyncJob> {
        self.background
            .lock()
            .expect("the background queue is not poisoned")
            .take_pull()
    }

    /// Run the account sync waiting, inline, and answer a Snapshot where it
    /// moved something. The windowed Host runs this through
    /// [`crate::HostDoor::sync`], off the change lock; this form is for tests
    /// and direct callers.
    pub fn sync(&mut self) -> Option<Snapshot> {
        let mut moved = false;
        // Pushes first: they are short, and a pull downloads the whole Library.
        loop {
            if let Some(job) = self.take_push().or_else(|| self.take_pull()) {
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
        account
    }

    fn begin_sync(&mut self, epoch: u64) -> Option<Start> {
        if self.account_epoch != epoch {
            return None;
        }
        let (stremio, key) = self.account()?;
        Some(Start {
            stremio,
            key,
            watch: self.state.watch().to_vec(),
            at: self.clock.now_millis(),
            view: self.view(),
            links: self.title_links.clone(),
        })
    }

    fn commit_pull(
        &mut self,
        epoch: u64,
        start: &Start,
        items: &[Value],
        parsed: &[RemoteItem],
        orders: &HashMap<(Option<String>, String), Vec<String>>,
    ) -> bool {
        if self.account_epoch != epoch {
            return false;
        }
        let now = self.clock.now_millis();
        let mut moved = false;
        for item in parsed {
            let local_id = {
                let links = self
                    .title_links
                    .lock()
                    .expect("the title links are not poisoned");
                local_title_for_remote(&links, self.state.watch(), item)
            };
            let Some(local_id) = local_id else {
                continue;
            };
            let order = orders.get(&(item.r#type().map(str::to_owned), local_id.clone()));
            let merged = self.merged_title(
                item.r#type(),
                &local_id,
                item.id(),
                Some(item),
                order.map(Vec::as_slice),
            );
            moved |= self.adopt_synced(merged.local, start);
        }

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
    fn adopt_synced(&mut self, entries: Vec<WatchProgress>, start: &Start) -> bool {
        let mut moved = false;
        for mut entry in entries {
            let loaded = self
                .state
                .playback()
                .chosen()
                .is_some_and(|chosen| chosen.now_playing.video == entry.video);
            let live = self.state.watch().iter().find(|w| w.video == entry.video);
            if let Some(live) = live {
                if loaded || (live.updated_at >= start.at && !start.watch.contains(live)) {
                    if live.watched || !entry.watched {
                        continue;
                    }
                    entry = live.clone();
                    entry.watched = true;
                }
            }
            let _ = self.store.write_watch_progress(&entry);
            self.state.merge_watch(entry);
            moved = true;
        }
        moved
    }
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
        let links = start
            .links
            .lock()
            .expect("the title links are not poisoned");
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

    watch
        .iter()
        .any(|entry| {
            entry.title.id() == item_id
                && item_type.is_none_or(|r#type| entry.title.r#type() == r#type)
        })
        .then(|| item_id.to_owned())
}

/// The IMDb (`tt...`) id under which a local Title is held in Stremio, or
/// `None` if it has no `tt` id.
fn account_id_for_title(start: &Start, title_type: &str, title: &str) -> Option<String> {
    if tmdb::is_imdb_id(title) {
        return Some(title.to_owned());
    }
    let tmdb_id = title.strip_prefix("tmdb:").and_then(tmdb::TmdbId::parse)?;
    let kind = tmdb::Kind::parse(title_type)?;
    start.view.tmdb_imdb(kind, tmdb_id)
}

/// The Title's Videos, where the merge can need them: they are read only when
/// an episode is watched on one side or the other, so a merge of plain
/// positions is not a fetch per Title.
fn order_for(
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

/// The ids of a Title's Videos in the account's spelling (`tt...:s:e`) — what
/// places an episode in Stremio's watched bitfield.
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

    Some(title.videos.iter().map(|video| video.id.clone()).collect())
}
