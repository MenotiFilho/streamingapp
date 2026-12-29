//! What the Host and every [`crate::HostView`] hold in common, and how each is
//! locked. A lock is taken to read or to write and never held across a fetch
//! (ADR-0022).
//!
//! Held together, take the Title cache, then title links, then ARM misses.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::arm::ArmMisses;
use crate::background::BackgroundQueue;
use crate::cache::CatalogCache;
use crate::library::LibraryCache;
use crate::title_cache::TitleCache;
use crate::title_link::TitleLinks;

/// A clone is another handle on the same seven, never a copy of them.
#[derive(Clone)]
pub(crate) struct Shared {
    catalog: Arc<Mutex<CatalogCache>>,
    library: Arc<Mutex<LibraryCache>>,
    titles: Arc<Mutex<TitleCache>>,
    title_links: Arc<Mutex<TitleLinks>>,
    arm_misses: Arc<Mutex<ArmMisses>>,
    background: Arc<Mutex<BackgroundQueue>>,
    /// Counts the changes of whose data is in front.
    moves: Arc<AtomicU64>,
}

impl Shared {
    /// The three the store keeps, as loaded; the rest start empty.
    pub(crate) fn new(titles: TitleCache, title_links: TitleLinks, arm_misses: ArmMisses) -> Self {
        Self {
            catalog: Arc::default(),
            library: Arc::default(),
            titles: Arc::new(Mutex::new(titles)),
            title_links: Arc::new(Mutex::new(title_links)),
            arm_misses: Arc::new(Mutex::new(arm_misses)),
            background: Arc::default(),
            moves: Arc::default(),
        }
    }

    pub(crate) fn moves(&self) -> u64 {
        self.moves.load(Ordering::SeqCst)
    }

    /// What was asked until now is answered to nobody.
    pub(crate) fn moved_on(&self) {
        self.moves.fetch_add(1, Ordering::SeqCst);
    }

    /// Pages the Addons have already answered, so that a re-request inside the
    /// Addon's own `cacheMaxAge` never reaches the network.
    pub(crate) fn catalog(&self) -> MutexGuard<'_, CatalogCache> {
        self.catalog
            .lock()
            .expect("nothing panics while holding the catalog cache")
    }

    /// The raw account Library documents. Never state, never a Snapshot;
    /// cleared when the account changes (ADR-0029).
    pub(crate) fn library(&self) -> MutexGuard<'_, LibraryCache> {
        self.library
            .lock()
            .expect("the Library cache is not poisoned")
    }

    /// The Titles the Host has read, kept in memory and written through the
    /// store: a question reads it before it fetches, and keeps what it fetches
    /// (ADR-0038).
    pub(crate) fn titles(&self) -> MutexGuard<'_, TitleCache> {
        self.titles.lock().expect("the Title cache is not poisoned")
    }

    /// Kept links between outside ids (`tt...`) and TMDB records, loaded once
    /// at startup (ADR-0048).
    pub(crate) fn title_links(&self) -> MutexGuard<'_, TitleLinks> {
        self.title_links
            .lock()
            .expect("the title links are not poisoned")
    }

    /// Kept confirmed ARM misses, loaded once at startup (ADR-0049).
    pub(crate) fn arm_misses(&self) -> MutexGuard<'_, ArmMisses> {
        self.arm_misses
            .lock()
            .expect("the ARM misses are not poisoned")
    }

    /// The work waiting to run outside the change lock: a stale open, resolved
    /// by a view, queues its refresh here (ADR-0038 §2, §3).
    pub(crate) fn background(&self) -> MutexGuard<'_, BackgroundQueue> {
        self.background
            .lock()
            .expect("the background queue is not poisoned")
    }
}
