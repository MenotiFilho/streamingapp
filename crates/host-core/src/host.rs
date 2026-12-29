use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

use crate::account_copy::AccountCopies;
use crate::action::{Action, ActionError, ValidatedAction};
use crate::addon::{Addon, AddonId};
use crate::arm::ArmMisses;
use crate::autoplay::Pending;
use crate::background::{Job, RevisionSink, Work};
use crate::clock::Clock;
use crate::device::{Device, DeviceId, DeviceSummary, DeviceToken};
use crate::fetcher::Fetcher;
use crate::giveup::GiveUp;
use crate::idle::Idle;
use crate::limits::DeviceLimits;
use crate::meta::{self, Title, TitleKey, Video};
use crate::mode::{Mode, ModeSnapshot};
use crate::paired_devices::PairedDevices;
use crate::pairing::PairingCode;
use crate::playback::{
    ChapterStep, ChosenStream, Control, Observation, Picture, PlaybackState, Player, PlayerControl,
    StreamUrl, Telling, Track, TrackId, TrackKind,
};
use crate::preferences::{FeaturedCatalog, Language, Preferences, StreamBuffer, TorrentCache};
use crate::preview::{
    preview_ceiling, NoPreviewer, PreviewCeiling, Previewer, PREVIEW_BITRATE_GRACE_MS,
};
use crate::profile::{ProfileId, ProfileRecord};
use crate::progress::{ContinueEntry, TitleStub, WatchProgress};
use crate::provider::Provider;
use crate::request::{ResourceRequest, TitleRef, VideoRef, META};
use crate::response::{Answer, Response};
use crate::secret::{CredentialKind, SecretStore};
use crate::shared::Shared;
use crate::snapshot::{ProfileSnapshot, Serving, Snapshot};
use crate::state::{Change, Persist, Protection, State};
use crate::store::{Store, StoreError};
use crate::stream::Stream;
use crate::stremio::StremioApi;
use crate::subtitles::missing_languages;
use crate::sync::RemoteItem;
use crate::title_cache::{
    CachedTitle, TitleCache, TitleProbe, TitleProtection, MAX_CACHED_TITLES, RUNNING_FRESH_MILLIS,
};
use crate::title_link::TitleLinks;
use crate::tmdb;
use crate::torrent::{
    FailureKind, InfoHash, NoTorrentEngine, TorrentEngine, TorrentLimits, TorrentReport,
    TorrentStatus,
};
use crate::tracks::{self, SubtitleChoice};
use crate::view::{HostView, HostViewShared};
use crate::watch_migrate;

pub(crate) mod account;
pub(crate) mod addon_sync;
mod away;
mod code_sign_in;
mod countdown;
pub(crate) mod data;
pub(crate) mod library_write;
mod password_sign_in;
mod play;
#[cfg(test)]
mod profile_writes_tests;
pub(crate) mod profiles;
mod pull;
mod subtitles;
use account::Reach;
use countdown::{CountdownEffect, CountdownJob, Looking};
use play::Claims;
pub(crate) use play::{carry_out, PlayJob, Resolved as ResolvedPlay};
use subtitles::SubtitlesJob;

/// How often the Host looks for a caught-up Title whose record is now due: a
/// day, the shortest rhythm any caught-up check runs at. It is the scan that
/// makes a week pass while the Host stays open, and it is why a failing source
/// is not asked again on every tick (#277, ADR-0038 §5).
const READ_AHEAD_SCAN_MILLIS: i64 = RUNNING_FRESH_MILLIS;

/// The least gap between two Torrent statuses reaching the Snapshot: a second,
/// the engine's own cadence, so a client is not woken by every sample.
const TORRENT_STATUS_EVERY_MS: i64 = 1_000;

/// [`Host::drain`] and [`crate::HostDoor::drain`]: the Host is reached to take
/// the jobs and again to publish, never while they are fetched.
pub(crate) fn drain_queue(mut host: impl Reach) -> Drained {
    let (candidates, jobs, view) = host.reach(Host::begin_drain);
    if candidates.is_empty() && jobs.is_empty() {
        return Drained::nothing();
    }
    let resolved_links = !candidates.is_empty();
    if resolved_links {
        view.resolve_watch_links(&candidates);
    }
    let (ran, jobs_changed) = if jobs.is_empty() {
        (0, false)
    } else {
        view.drain(jobs)
    };
    let snapshot = if resolved_links || jobs_changed {
        host.reach(|host| {
            let migrated_changed = resolved_links && host.commit_watch_migration();
            (migrated_changed || jobs_changed).then(|| host.cache_changed())
        })
    } else {
        None
    };
    Drained { ran, snapshot }
}

/// [`Host::migrate_watch`] and [`crate::HostDoor::migrate_watch`]: the links are
/// looked up with the Host let go.
pub(crate) fn migrate_watch(mut host: impl Reach) -> Option<Snapshot> {
    let (candidates, view) = host.reach(|host| {
        host.watch_migration_pending = false;
        let candidates = watch_migrate::candidates(host.state.watch());
        (candidates, host.view())
    });
    if candidates.is_empty() {
        return None;
    }
    view.resolve_watch_links(&candidates);
    host.reach(|host| host.commit_watch_migration().then(|| host.cache_changed()))
}

/// The Host: its state, and the surface over it.
///
/// Every Action — from the window, from a remote client, from a timer — arrives
/// through [`crate::HostDoor`]'s one door, and every publication leaves as a
/// [`Response`]: the Snapshots every client is owed, and the answer only the
/// client that asked gets. [`Host::dispatch`] is the one-call form used by tests,
/// and it takes the same two paths the door does. There is no second surface
/// (ADR-0002).
///
/// The one thing that is not an Action is the Host reading its own Player
/// ([`Host::sample`]): playback moves on its own, and what the Player reports is
/// folded in where the Host's clock looks at it.
pub struct Host {
    store: Arc<dyn Store>,
    fetcher: Arc<dyn Fetcher>,
    secrets: Arc<dyn SecretStore>,
    /// Where playable candidates come from. The real Host is built with the
    /// addon protocol; a test hands in a fake (ADR-0010's questions, applied
    /// to Streams).
    provider: Arc<dyn Provider>,
    /// What plays a Stream. The real Host is built with mpv, in-process; a test
    /// hands in a fake.
    player: Arc<dyn Player>,
    /// What takes a still of a moment of the Stream, for a timeline tooltip. The
    /// real Host is built with a second, silent libmpv; a test hands in a fake,
    /// and a Host that never names one has a previewer that answers nothing
    /// (ADR-0028).
    previewer: Arc<dyn Previewer>,
    /// What turns a chosen torrent into a URL the Player can open (ADR-0042 §2).
    /// The real Host is built with the bundled engine; a test hands in a fake, and
    /// a Host that never names one has an engine that refuses every serve.
    torrent_engine: Arc<dyn TorrentEngine>,
    /// The torrent the Stream now open is being served from, where it is one: what
    /// the Host lets go at a stop, and when a Stream of another infoHash replaces
    /// it, and keeps across `Ended` and across another file of the same infoHash
    /// (ADR-0042 §2).
    held_torrent: Option<InfoHash>,
    /// The torrents being served for a Stream not yet applied (ADR-0052).
    claims: Claims,
    /// Counts clients' plays and what cancels them: only the newest is applied
    /// (ADR-0052). Shared so a resolve can stop asking once it has lost.
    asked: Arc<AtomicU64>,
    /// The number of a client's play still being resolved.
    standing: Option<u64>,
    /// Which Stream is on: moved by a new play, a stop and a failure, never by a
    /// reopen of the same Stream.
    stream: u64,
    /// Every Stream the Player was told to open, a reopen included: what was
    /// asked for the file it held before is not for the one it holds now.
    opens: u64,
    /// The Addon subtitles the last tick left to be asked for.
    subtitles_due: Option<SubtitlesJob>,
    /// The Autoplay resolve under way, and the count it is taken from.
    advancing: Option<u64>,
    advances: u64,
    /// Whether the Stream is waiting for the restarted Torrent engine.
    recovering: bool,
    /// How many times a pause was asked for.
    pauses: u64,
    /// What a Stream applied off the clock still owes every client.
    unpublished: bool,
    /// The engine's latest reading of the held torrent that has not been
    /// published yet: the Torrent status is published at most once every
    /// [`TORRENT_STATUS_EVERY_MS`], and what arrives between is kept, newest
    /// wins, until the second has passed.
    torrent_reading: Option<TorrentStatus>,
    /// When a Torrent status last reached the Snapshot, in the Host's own
    /// millis.
    torrent_status_at: Option<i64>,
    /// How long the held torrent's Stream has sat `Ended` or `Paused`, by the
    /// Host's own clock: what lets an idle torrent go (ADR-0042 §3).
    idle: Idle,
    /// How the held torrent has fared since it was served, by the Host's own
    /// clock, while its Stream is still opening: what lets the Host give up on a
    /// torrent nobody is sharing (ADR-0042 §5).
    give_up: GiveUp,
    /// Whether the torrent of the Stream now open was let go for being idle. The
    /// Stream stays Now playing, in the state it was left in, and the Host stops
    /// reading the Player about it: the Player still holds a URL nobody serves.
    /// Play, a seek or a track change serves the torrent again and reopens the
    /// same Stream; anything that opens or stops a Stream ends it.
    released: bool,
    /// Whether the Torrent engine has already been restarted for the Stream now
    /// open: it is restarted once, and a second exit ends the Stream
    /// (ADR-0042 §5). A new Stream, even another file of the same torrent,
    /// starts the count over.
    engine_restarted: bool,
    /// What the engine said when the held torrent had no file to play: the
    /// sentence the failed open shows in place of the Player's own words
    /// (ADR-0042 §4). It belongs to the open that failed, and the next open or
    /// a stop forgets it.
    engine_failure: Option<(InfoHash, String)>,
    /// Whether the Stream now open may be previewed, once the Player's first
    /// report has said what it costs. [`PreviewCeiling::Waiting`] until then, and
    /// decided once per Stream: a refusal is not revisited on a later report, and
    /// nothing here is published — it is a brake, not something a client sees
    /// (ADR-0028).
    preview_gate: PreviewCeiling,
    /// When the Stream was armed, in the Host's own millis: the Stream's moment
    /// to state what it costs before an absent bitrate is refused.
    preview_since: Option<i64>,
    /// The Host's clock: the one reading of time it makes, stamped onto the
    /// Watch progress it writes (#29). A seam, like the Player, so that "most
    /// recently played" is a fact a test decides.
    clock: Arc<dyn Clock>,
    /// Where the Player puts the picture, asked of it once: a fact about the
    /// machine rather than about a Stream, and one every Snapshot carries so a
    /// client sharing the Host's window knows where the hole for it goes.
    picture: Picture,
    /// The controls the Player lacks, asked of it once, like the picture.
    lacks: Vec<PlayerControl>,
    /// Where this Host answers remote clients on the network, told to it by the
    /// shell once the wire server has bound. A fact about this run rather than
    /// about a client, carried in every Snapshot so the window can read it out.
    serving: Option<Serving>,
    /// The running app's version, where the shell said one.
    version: Option<String>,
    /// How much of the picture's bottom the Player was last told is covered.
    picture_covered: f64,
    state: State,
    /// The state's devices, readable without the Host's lock (#458).
    paired: PairedDevices,
    revision: u64,
    /// The caches and the queue shared with every [`HostView`].
    shared: Shared,
    /// Stremio's account service, where this Host was built with one (#30).
    /// `None` is a Host that cannot sync, and a Host that holds no `authKey` is
    /// one that does not: in both, nothing here is ever called.
    stremio: Option<Arc<dyn StremioApi>>,
    /// Keeping the Addons in step with the account (ADR-0060).
    addon_sync: addon_sync::Runtime,
    /// Where the account's list is kept before this Host first writes to it.
    /// With none, the account is never written.
    account_copies: Option<Arc<dyn AccountCopies>>,
    /// When the account was last asked, for the once-a-minute limit.
    pulled: pull::Pulled,
    /// Counts signings in and out: sync queued or in flight under an earlier
    /// count belongs to an account no longer held (#455). Published so that what
    /// a client was answered about the account is asked again (#555), and seeded
    /// from the clock so that a restarted Host does not repeat a number.
    account_epoch: u64,
    /// Moves when the signed-in key does, and only then.
    sign_ins: u64,
    /// Moves at each sign-out: what was asked before one never stands again.
    sign_outs: u64,
    /// The profile the local place was given to, and the sign-ins at the time.
    adopted: Option<(u64, ProfileId)>,
    /// What is kept about the account's profiles. Its open one says whose data
    /// `store` and `state` hold, and whose key account calls use.
    profiles: ProfileRecord,
    /// The Watch progress of the profiles not in use, whose Titles are kept
    /// from eviction with the rest (ADR-0038).
    others_watch: Arc<Vec<WatchProgress>>,
    /// Whether the signed-in key, the main profile's, is held: asked when it
    /// can move, not at every Snapshot.
    main_key_held: bool,
    /// Whether Stremio has said that key is no longer a session.
    main_key_dead: bool,
    choosing: profiles::Choosing,
    /// Counts the sign-ins by password asked for.
    sign_in_ticket: u64,
    /// The last of them to be kept, and the sign-ins it left.
    password_kept: Option<(u64, u64)>,
    /// The account epoch the sign-in by code asked for last is good under.
    code_epoch: u64,
    /// The sign-in by code under way (ADR-0059), and the count that tells an
    /// answer for an ended one apart.
    code_wait: Option<code_sign_in::CodeWait>,
    code_ticket: u64,
    /// Held by whatever reads an account item and writes it back, so that two
    /// never cross. Never taken while the Host is locked.
    account_writes: Arc<Mutex<()>>,
    /// How many saves and removals the account has taken, and changes of account.
    library_writes: u64,
    /// Whether a background Watch progress migration pass should run on the
    /// next drain (#418). Set at startup when legacy candidates exist, and
    /// again when a TMDB key is saved or ARM linking is switched back on.
    watch_migration_pending: bool,
    /// When a caught-up Title was last looked for, so the scan that lets a week
    /// pass on an open Host runs at most once a day (#277).
    read_ahead_scanned_at: Option<i64>,
    /// The countdown Autoplay is running, or `None` — nearly always. The Host's
    /// own record beside the state: published in the playback Snapshot with the
    /// time left read off the clock, and never stored, so a restarted Host comes
    /// back with none (ADR-0040).
    autoplay: Option<Pending>,
    /// The episode list being read for that countdown, the read the last
    /// change or tick left to be done, and the count they are numbered from.
    looking: Option<Looking>,
    countdown_due: Option<CountdownJob>,
    lookups: u64,
    /// How many episodes in a row Autoplay has started with nobody touching
    /// anything: incremented on each auto-advance, reset by any client Change
    /// but a look hint, and read when an episode ends to decide between a
    /// countdown and the "Still watching?" hold. Never published and never
    /// stored (ADR-0040).
    unattended: u32,
    /// The TV app off screen (ADR-0063 §2); never a computer's.
    away: Option<away::Away>,
    /// The profile left should be closed and the store has refused it.
    overdue: bool,
}

/// What one look at the background queue did.
///
/// A background read that changes a kept Title moves Continue watching — a card
/// that was a finished Video becomes its Up next, or gains one — and every
/// client is owed a Snapshot for it. A read that changed nothing a client can
/// see publishes nothing (#277, #274).
#[derive(Debug, Clone)]
pub struct Drained {
    /// How many jobs ran.
    pub ran: usize,
    /// The Snapshot to publish, where a cache write changed what one carries.
    pub snapshot: Option<Snapshot>,
}

impl Drained {
    pub(crate) fn nothing() -> Self {
        Self {
            ran: 0,
            snapshot: None,
        }
    }
}

/// The cache key a read's work will be kept under, where the work names one.
/// What a Stream that ended for lack of disk says when the engine said nothing
/// of its own: the likeliest cause, a full disk.
const DISK_FULL: &str = "The disk is full, so the torrent could not be kept.";

/// What every client is told when the Host gives up on a torrent that never
/// began to arrive (ADR-0042 §5).
const NOBODY_SHARING: &str = "Nobody is sharing this torrent right now.";

/// The engine's own sentence for a storage failure, or the full disk's where it
/// sent none.
fn storage_sentence(engine_says: &str) -> String {
    match engine_says.trim() {
        "" => DISK_FULL.to_owned(),
        own => own.to_owned(),
    }
}

/// What a Stream that lost its Torrent engine twice says.
const ENGINE_STOPPED_TWICE: &str = "The torrent engine stopped twice while playing this Stream.";

/// What one look at the engine's reports found: the sentence the Stream must end
/// with, whether a Torrent status reached the Snapshot, and whether the engine
/// itself exited.
struct EngineReports {
    ending: Option<String>,
    status_moved: bool,
    exited: bool,
}

/// Tell the Player the preferences it draws and chooses by, at startup and
/// after an import. A Player that refuses one is not a Host that cannot hold
/// it, so a refusal is dropped.
fn tell_player(player: &dyn Player, preferences: &Preferences) {
    // Before anything is opened: the Player's first guess at a Stream's Tracks
    // (ADR-0041), and how a Stream is drawn (ADR-0024).
    let _ = player.tell(Telling::SubtitleLanguages(
        preferences.subtitle_languages().clone(),
    ));
    let _ = player.tell(Telling::AudioLanguages(
        preferences.audio_languages().clone(),
    ));
    let _ = player.tell(Telling::SubtitleColor(preferences.subtitle_color().clone()));
    let _ = player.tell(Telling::SubtitleScale(preferences.subtitle_scale()));
    // A Stream that starts before its limits are known begins with the
    // Player's own (ADR-0026).
    let _ = player.tell(Telling::StreamBuffer(preferences.stream_buffer()));
}

fn key_of(work: &Work) -> Option<TitleKey> {
    match work {
        Work::Addon { addon, asked } => Some(TitleKey::Addon {
            addon: addon.clone(),
            id: asked.id.clone(),
        }),
        Work::Discovered { id, .. } | Work::CatchUp { id, .. } => Some(TitleKey::Tmdb { id: id.0 }),
    }
}

impl Host {
    /// Load the Host's state from the store.
    ///
    /// Preparing the store — creating the database, running its migrations — is
    /// the store's own concern; by the time this is called the store can be read.
    /// The fetching is only needed once an Action asks for something over the
    /// network, and the secret store only once a credential is looked up, so a
    /// Host with neither ever touches them.
    ///
    /// The secret store is asked once here — whether a TMDB key is already held
    /// — and the credential it answers with is read only as far as that word and
    /// dropped with it: state knows *what is held*, and holds none of it.
    pub fn new(
        store: Arc<dyn Store>,
        fetcher: Arc<dyn Fetcher>,
        secrets: Arc<dyn SecretStore>,
        provider: Arc<dyn Provider>,
        player: Arc<dyn Player>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, StoreError> {
        // A store that cannot answer cannot be disagreed with by a Snapshot:
        // the Host opens knowing no key is held, and finds out when one is
        // asked for.
        let held = |kind| matches!(secrets.read(kind), Ok(Some(_)));
        let mut profiles = store.read_profiles()?;
        // An import cut short is undone before any key is read.
        data::recover_import(store.as_ref(), secrets.as_ref(), &mut profiles)?;
        // A sign-out that was cut short is finished before anything is asked.
        if profiles.signing_out {
            let removed = profiles
                .key_slots()
                .into_iter()
                .filter(|slot| secrets.remove(*slot).is_err())
                .count();
            if removed == 0 {
                profiles.signing_out = false;
                store.write_profiles(&profiles)?;
                profiles::forget_permissions(store.as_ref());
            }
        }
        // With two or more, nobody is in use until chosen (ADR-0063 §2). A
        // sign-out leaves the local place in use, and that stays.
        // On a TV one left a short while ago stays open, the process ended or
        // not.
        let since_boot = clock.since_boot();
        let short = !crate::away::gone(profiles.left_at, since_boot.moment());
        let local = ProfileId::local();
        if profiles.list.len() >= 2 && !profiles.open.is_some_and(ProfileId::is_unowned) {
            if profiles.open.is_some() && !short {
                profiles.open = None;
                // Unwritten, it is still closed, and asked again next start.
                if store.write_profiles(&profiles).is_err() {
                    tracing::warn!("that nobody is chosen could not be kept");
                }
            }
        } else if profiles.open.is_none() {
            let main = profiles.list.iter().find(|profile| profile.main);
            profiles.open = Some(main.map_or(local, |profile| profile.id));
        }
        let data_profile = profiles.open.unwrap_or(local);
        let store = store.for_profile(&data_profile);
        // One that could not be finished is signed out all the same.
        let any_key = !profiles.signing_out && profiles.key_slots().into_iter().any(held);
        let closed = profiles.open.is_none();
        // Closed, every profile's Titles are another's, and none is loaded.
        let others_watch = store
            .read_all_watch_progress()?
            .into_iter()
            .filter_map(|(id, entry)| (closed || id != data_profile).then_some(entry))
            .collect();
        let watch = match closed {
            true => Vec::new(),
            false => store.read_watch_progress()?,
        };
        let started_at = clock.now_millis() as u64;
        // The Titles the last run kept, loaded before any question can ask: the
        // Titles behind Watch progress are what the row and Up next are drawn
        // from, and they must open on a Host that started with no network
        // (ADR-0038 §1). Loading drops TMDB copies past the terms ceiling but
        // does not trim to the bound: the account's Library is read after this,
        // and a Library Title must not be evicted before it is known. The first
        // Library read settles the bound (ADR-0038 §1).
        let titles = TitleCache::load(store.clone(), MAX_CACHED_TITLES, clock.now_millis())?;
        let mut title_links = TitleLinks::load(store.clone())?;
        crate::title_link::learn_from_cache(titles.cached(), &mut title_links);
        let shared = Shared::new(titles, title_links, ArmMisses::load(store.clone())?);
        // Off screen until the app says otherwise: the system may have brought
        // the process back with no screen.
        let quiet = match short {
            true => profiles.left_at,
            false => since_boot.moment(),
        };
        let away = away::Away::since(since_boot, quiet, shared.moves());
        let mut state = State::holding(
            store.read_preferences()?,
            match closed {
                true => Vec::new(),
                false => store.read_addons()?,
            },
            Protection {
                backend: secrets.backend(),
                tmdb_held: held(CredentialKind::TmdbKey),
                stremio_held: any_key,
            },
            watch,
            store.read_devices()?,
            // A fresh code every run: a code is worth one pairing, and a Host
            // that was restarted is a Host whose screen nobody was reading.
            PairingCode::generate(),
        );
        // Holding cleared a Featured catalog whose Addon was not loaded: a
        // later write of the device's half must not forget it.
        if closed {
            state.close(store.read_preferences()?);
        }
        if let Some(at) = state.preferences().metadata_source_changed_at() {
            shared.titles().source_switched(at);
        }
        let paired = PairedDevices::default();
        paired.follow(state.devices());
        let picture = player.picture();
        let lacks = player.lacks().to_vec();
        tell_player(player.as_ref(), state.preferences());
        let watch_migration_pending = watch_migrate::has_candidates(state.watch());
        let main_key_held = held(CredentialKind::StremioAuthKey);
        let mut host = Self {
            store,
            fetcher,
            secrets,
            provider,
            player,
            previewer: Arc::new(NoPreviewer),
            torrent_engine: Arc::new(NoTorrentEngine),
            held_torrent: None,
            claims: Claims::default(),
            asked: Arc::default(),
            standing: None,
            stream: 0,
            advancing: None,
            advances: 0,
            opens: 0,
            subtitles_due: None,
            recovering: false,
            pauses: 0,
            unpublished: false,
            torrent_reading: None,
            torrent_status_at: None,
            idle: Idle::default(),
            give_up: GiveUp::default(),
            released: false,
            engine_restarted: false,
            engine_failure: None,
            preview_gate: PreviewCeiling::Refused,
            preview_since: None,
            clock,
            picture,
            lacks,
            serving: None,
            version: None,
            picture_covered: 0.0,
            state,
            paired,
            revision: 0,
            shared,
            stremio: None,
            pulled: pull::Pulled::default(),
            account_epoch: started_at,
            sign_ins: 0,
            sign_outs: 0,
            adopted: None,
            profiles,
            others_watch: Arc::new(others_watch),
            main_key_held,
            main_key_dead: false,
            choosing: profiles::Choosing::default(),
            sign_in_ticket: 0,
            password_kept: None,
            code_epoch: started_at,
            addon_sync: addon_sync::Runtime::default(),
            account_copies: None,
            code_wait: None,
            code_ticket: 0,
            account_writes: Arc::default(),
            library_writes: 0,
            watch_migration_pending,
            read_ahead_scanned_at: None,
            autoplay: None,
            looking: None,
            countdown_due: None,
            lookups: 0,
            unattended: 0,
            away,
            overdue: false,
        };
        // A list held is read again at start (ADR-0063 §2).
        if !host.profiles.list.is_empty() {
            host.shared.background().owe_relist();
        }
        // The Titles behind Continue watching are known here, and they are the
        // ones the owner is most likely to open and the ones Up next is drawn
        // from: the queue is filled before any client asks (ADR-0038 §3, #277).
        let now = host.clock.now_millis();
        host.queue_watch_read_ahead(false, now);
        host.read_ahead_scanned_at = Some(now);
        Ok(host)
    }

    /// The same Host, able to take a still of a moment of the Stream playing
    /// (ADR-0028).
    ///
    /// A builder rather than a seventh argument to [`Host::new`], for the same
    /// reason sync is one: a Host built without a previewer is the default the
    /// repository's tests are written against, and every platform that cannot
    /// run a second player keeps it. Arm and disarm are the Host's own calls —
    /// a Stream's open is what arms the URL, and the Player's first report is
    /// what decides whether it may run — so nothing here needs a client to set
    /// anything.
    #[must_use]
    pub fn with_previewer(mut self, previewer: Arc<dyn Previewer>) -> Self {
        self.previewer = previewer;
        self
    }

    /// The same Host, publishing `version` as the running app's. The shell is
    /// what knows it: this crate's own version is not the release's.
    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    /// The same Host, able to play torrents through `engine` (ADR-0042).
    ///
    /// A builder for the same reason as [`Host::with_previewer`]: a Host built
    /// without one is the default every test and every build without the bundled
    /// engine is written against, and it refuses a torrent with a sentence.
    #[must_use]
    pub fn with_torrent_engine(mut self, engine: Arc<dyn TorrentEngine>) -> Self {
        self.torrent_engine = engine;
        // The limits are told as the engine is given, which is the Host's
        // startup: they are what the stored preferences say, and a torrent
        // served before they were known would be read ahead by the engine's own
        // guess (ADR-0042 §3).
        let preferences = self.state.preferences();
        self.tell_torrent_limits(preferences.stream_buffer(), preferences.torrent_cache());
        self
    }

    /// The same Host on a device that can take only so much (ADR-0058 §3): the
    /// shell reads the memory and says so. A computer's shell says nothing.
    #[must_use]
    pub fn with_device_limits(mut self, limits: DeviceLimits) -> Self {
        self.state.limit(limits);
        let buffer = self.state.preferences().stream_buffer();
        let _ = self.player.tell(Telling::StreamBuffer(buffer));
        self.tell_torrent_limits(buffer, self.state.preferences().torrent_cache());
        self
    }

    /// The same Host on a device that has these modes (ADR-0056 §2). A
    /// computer's shell says none.
    #[must_use]
    pub fn with_modes(mut self, modes: Vec<Mode>) -> Self {
        self.state.offer(modes);
        self
    }

    /// Tell the Torrent engine how far to read ahead and how much disk to take,
    /// from the two preferences that make it. Told at startup and on every change
    /// of either, so the limits reach a torrent that is already held (ADR-0042
    /// §3).
    fn tell_torrent_limits(&self, buffer: StreamBuffer, cache: TorrentCache) {
        self.torrent_engine
            .set_limits(TorrentLimits::from_preferences(buffer, cache));
    }

    /// The same Host, able to sync with a Stremio account (#30).
    ///
    /// A builder rather than a seventh argument to [`Host::new`]: sync is the one
    /// seam that is optional, and a Host built without it is the default the
    /// whole repository's tests and the sync-off path are written against. Even
    /// with it, nothing reaches Stremio until the owner signs in.
    #[must_use]
    pub fn with_stremio(mut self, stremio: Arc<dyn StremioApi>) -> Self {
        self.stremio = Some(stremio);
        self
    }

    /// The same Host, able to keep a copy of the account's Addon list before
    /// its first write to it (ADR-0060 §4).
    #[must_use]
    pub fn with_account_copies(mut self, copies: Arc<dyn AccountCopies>) -> Self {
        self.account_copies = Some(copies);
        self
    }

    /// Tell the Host where it answers remote clients.
    ///
    /// A setter rather than a builder: the address belongs to the wire server,
    /// which the shell starts after the Host exists and only then knows which
    /// port it got, and a Host that is never told one — every test, and a Host
    /// that could not bind — is the default. It is not an Action: nobody asked
    /// for it, no client can change it, and it is a fact about this run rather
    /// than state.
    pub fn set_serving(&mut self, serving: Serving) {
        self.serving = Some(serving);
    }

    /// The state as it stands — what a client that has just connected, or just
    /// reconnected, is owed.
    pub fn snapshot(&self) -> Snapshot {
        let titles = self.shared.titles();
        let links = self.shared.title_links();
        let mut snapshot = Snapshot::build(
            &self.state,
            titles.cached(),
            links.as_slice(),
            self.revision,
            self.picture,
            self.serving.as_ref(),
            self.autoplay
                .as_ref()
                .map(|pending| pending.snapshot(self.clock.now_millis())),
            self.version.as_deref(),
            self.addon_sync_snapshot(),
        );
        snapshot.library_revision = self.library_writes;
        snapshot.account_revision = self.account_epoch;
        let signed_in = self.state.protection().stremio_held;
        if self.closed() || (signed_in && self.profiles.owner_known) {
            snapshot.profiles = self
                .profiles
                .list
                .iter()
                .map(|profile| ProfileSnapshot {
                    id: profile.id,
                    name: profile.name.clone(),
                    has_pin: profile.has_pin,
                    can_manage_addons: profile.can_manage_addons,
                    picture: profile.picture.clone(),
                })
                .collect();
        }
        snapshot.open_profile = self
            .profiles
            .open
            .filter(|id| !id.is_unowned() && !self.overdue);
        snapshot.sign_in_again_to_switch = signed_in
            && snapshot.profiles.len() >= 2
            && (!self.main_key_held || self.main_key_dead);
        snapshot.playback.lacks = self.lacks.clone();
        // An end whose next episode is still being looked for is not told yet.
        if let Some(before) = self.looking.as_ref().and_then(|looking| looking.before) {
            if self.state.playback().has_ended() {
                snapshot.playback.state = before;
            }
        }
        if self.closed() {
            snapshot.redact();
        }
        snapshot
    }

    /// The device a presented token belongs to, or nothing.
    ///
    /// A read beside [`Host::snapshot`], not an Action: judging whether a
    /// connection may speak is the adapter's question, and it is answered from
    /// the same state every Snapshot is built from. A token for a device that has
    /// been revoked matches nothing, which is what revocation means.
    pub fn device(&self, token: &DeviceToken) -> Option<DeviceSummary> {
        self.state.device_for(token).map(|device| device.summary())
    }

    /// Draw another Pairing code, answering the Snapshot that owes. Not an
    /// Action: no client asks for it, the wire does when too many wrong codes
    /// were offered (#460).
    pub fn new_pairing_code(&mut self) -> Option<Snapshot> {
        let change = Change::NewPairingCode(PairingCode::generate());
        match self.commit(change, None) {
            Ok(response) => response.snapshots.into_iter().next(),
            Err(error) => {
                tracing::warn!(%error, "could not change the Pairing code");
                None
            }
        }
    }

    /// The paired devices, for a caller that checks tokens without the Host.
    pub fn paired_devices(&self) -> PairedDevices {
        self.paired.clone()
    }

    /// Note that a connection was accepted as this Device, answering the
    /// Snapshot that owes. A store that refuses the date costs the date and
    /// nothing else: the connection is already in (#459).
    pub fn connected(&mut self, id: &DeviceId) -> Option<Snapshot> {
        if !self.state.has_device(id) {
            return None;
        }
        match self.commit(Change::DeviceConnected(id.clone()), None) {
            Ok(response) => response.snapshots.into_iter().next(),
            Err(error) => {
                tracing::warn!(%error, "could not keep when a Device connected");
                None
            }
        }
    }

    /// The Host as one question sees it: the Addon list frozen now, and the
    /// seams the question resolves over.
    ///
    /// Cheap and short. The door calls this under its lock and lets the question
    /// fetch outside it (ADR-0022); a change that needs one of the same read-only
    /// helpers (a resume, an episode step) takes a view of its own and stays
    /// serialized around the change itself.
    pub fn view(&self) -> HostView {
        self.view_holding(self.state.addons().to_vec(), self.profiles.open)
    }

    /// [`Host::view`] with another profile's Addons, and its key.
    fn view_holding(&self, addons: Vec<Addon>, profile: Option<ProfileId>) -> HostView {
        HostView::new(
            addons,
            self.fetcher.clone(),
            self.provider.clone(),
            self.secrets.clone(),
            self.previewer.clone(),
            self.preview_gate,
            HostViewShared {
                shared: self.shared.clone(),
                stremio: self.stremio.clone(),
                stremio_key: profile
                    .filter(|_| self.state.protection().stremio_held)
                    .map(|id| self.profiles.key_of(id)),
                closed: self.closed(),
                library_generation: self.shared.library().generation(),
                others_watch: self.others_watch.clone(),
                seek_preview: !self.lacks.contains(&PlayerControl::SeekPreview),
                arm_enabled: self.state.preferences().arm_enabled(),
                metadata_source: self.state.preferences().metadata_source().cloned(),
                clock: self.clock.clone(),
                // The Watch progress frozen with the rest of the view: a cache
                // write must not evict a Title behind one of its cards, and a
                // write that moves a card publishes a Snapshot (ADR-0038 §1,
                // #274, #277).
                watch: self.state.watch().to_vec(),
            },
        )
    }

    /// Fill the queue with the Titles behind Continue watching that a read
    /// ahead is owed (#277).
    ///
    /// At startup every one that is not fresh is queued: the Titles behind the
    /// row are the ones most likely to be opened, and Up next is drawn from
    /// them (ADR-0038 §3). Once the Host is running, only a caught-up Title is
    /// looked for again, and only when its record has come due, so a week can
    /// pass with the Host open (ADR-0038 §5).
    fn queue_watch_read_ahead(&mut self, only_caught_up: bool, now: i64) {
        let mut groups: Vec<Vec<crate::progress::WatchProgress>> = Vec::new();
        for entry in self.state.watch() {
            match groups
                .iter_mut()
                .find(|group| crate::progress::same_title(&group[0], entry))
            {
                Some(group) => group.push(entry.clone()),
                None => groups.push(vec![entry.clone()]),
            }
        }

        for group in groups {
            let latest = group
                .iter()
                .max_by_key(|entry| entry.updated_at)
                .expect("a Title's progress is not empty");
            let probe = TitleProbe::from_stub(&latest.title);
            let cached = self.kept_copy(&probe);
            let caught_up = {
                let cache = self.shared.titles();
                crate::progress::caught_up(&group, cache.cached())
            };

            // An Unmapped Title has no TMDB record, so it is checked weekly
            // whether or not it is caught up; a mapped Title that is not caught
            // up is not periodically prefetched (ADR-0038 §3, §5, #277).
            let unmapped = cached
                .as_ref()
                .is_some_and(|held| matches!(held.title.key, TitleKey::Addon { .. }));
            if only_caught_up && !caught_up && !unmapped {
                continue;
            }
            let due = cached
                .as_ref()
                .is_none_or(|held| held.read_ahead_due(caught_up, now));
            if !due {
                continue;
            }
            if let Some((key, work, answered)) = self.read_ahead_job(&probe, cached, caught_up) {
                self.enqueue_read_ahead(key, work, answered);
            }
        }
    }

    /// Fill the queue with the Library Titles a read ahead is owed (#277).
    ///
    /// The account's Library is read at startup, so its Titles are queued then
    /// and only then: a Library Title with no Watch progress behind it has no
    /// caught-up check to run later. One already behind Continue watching is the
    /// same Title and the same job, collapsed by its key.
    fn queue_library_read_ahead(&mut self, items: &[serde_json::Value], now: i64) {
        for raw in items {
            let Ok(item) = RemoteItem::parse(raw.clone()) else {
                continue;
            };
            if item.removed() {
                continue;
            }
            let Some(r#type) = item.r#type() else {
                continue;
            };
            if tmdb::Kind::parse(r#type).is_none() {
                continue;
            }
            let probe_id = self.library_probe_id(r#type, item.id());
            let probe = TitleProbe::new(None, r#type, &probe_id);
            let cached = self.kept_copy(&probe);
            let due = cached
                .as_ref()
                .is_none_or(|held| held.read_ahead_due(false, now));
            if !due {
                continue;
            }
            if let Some((key, work, answered)) = self.read_ahead_job(&probe, cached, false) {
                self.enqueue_read_ahead(key, work, answered);
            }
        }
    }

    /// What one read-ahead job for a Title is, where the Title can be read at
    /// all: its key, the work, and the copy a client was answered with where one
    /// exists.
    fn read_ahead_job(
        &self,
        probe: &TitleProbe,
        cached: Option<CachedTitle>,
        caught_up: bool,
    ) -> Option<(TitleKey, Work, Option<Title>)> {
        match cached {
            None => {
                let work = self.whole_read_work(probe, None)?;
                Some((key_of(&work)?, work, None))
            }
            Some(held) => {
                // A caught-up series is watched by its TMDB record: the season
                // it announces, or the newest one the cached list holds, and
                // nothing else (ADR-0038 §5).
                let season = if caught_up {
                    match held.title.key {
                        TitleKey::Tmdb { .. } => held
                            .next_episode
                            .map(|next| next.season)
                            .or_else(|| held.newest_season()),
                        TitleKey::Addon { .. } => None,
                    }
                } else {
                    None
                };
                let work = match season {
                    Some(season) => match held.title.key {
                        TitleKey::Tmdb { id } => Work::CatchUp {
                            id: tmdb::TmdbId(id),
                            season,
                            source: held.source,
                        },
                        // A caught-up Unmapped Title re-reads its Addon's meta
                        // whole, because it has no record of seasons.
                        TitleKey::Addon { .. } => self.whole_read_work(probe, Some(&held))?,
                    },
                    None => self.whole_read_work(probe, Some(&held))?,
                };
                // A fallback past a switched-off Addon reads a Title of its own:
                // keyed by that read, so the kept copy is not replaced and is
                // still there when the Addon is back.
                if matches!(&held.title.key, TitleKey::Addon { addon, .. } if self.state.is_addon_disabled(addon))
                {
                    return Some((key_of(&work)?, work, None));
                }
                Some((held.title.key.clone(), work, Some(held.title)))
            }
        }
    }

    fn record_to_read_ahead(&self, r#type: &str, id: &str) -> Option<tmdb::TmdbId> {
        HostView::read_ahead_record(&self.shared, r#type, id, || {
            matches!(self.secrets.read(CredentialKind::TmdbKey), Ok(Some(_)))
                || self.state.metadata_source().is_some()
        })
    }

    /// The kept copy behind a probe, under its own id or under the record it is
    /// read ahead from: a season link leaves the two spelled apart.
    fn kept_copy(&self, probe: &TitleProbe) -> Option<CachedTitle> {
        let record = self.record_to_read_ahead(&probe.r#type, &probe.id);
        let cache = self.shared.titles();
        crate::title_cache::newest_matching(cache.cached(), probe)
            .or_else(|| {
                let id = tmdb::video_spelling(record?, None);
                let probe = TitleProbe::new(None, &probe.r#type, &id);
                crate::title_cache::newest_matching(cache.cached(), &probe)
            })
            .cloned()
    }

    /// The whole-Title read a Title is owed: its Addon's `meta` where an Addon
    /// can answer, TMDB's record where it cannot and the Title is TMDB's.
    fn whole_read_work(&self, probe: &TitleProbe, cached: Option<&CachedTitle>) -> Option<Work> {
        // A kept link wins regardless of the source Addon's state (ADR-0048).
        let linked = self.record_to_read_ahead(&probe.r#type, &probe.id);
        if let (Some(id), Some(kind)) = (linked, tmdb::Kind::parse(&probe.r#type)) {
            return Some(Work::Discovered { id, kind });
        }

        // The Addon that supplied the Title is the one to ask, where it is still
        // configured and enabled: it answers the same Title the client would
        // open. A configured Addon switched off by the owner is not contacted
        // in the background either (ADR-0044 §2), which leaves TMDB where the
        // kept copy is keyed by its record and nothing where it is not.
        if let Some(addon) = &probe.addon {
            if self.state.is_addon_enabled(addon) {
                return Some(Work::Addon {
                    addon: addon.clone(),
                    asked: TitleRef {
                        r#type: probe.r#type.clone(),
                        id: probe.id.clone(),
                    },
                });
            }
            let keyed_by_tmdb =
                cached.is_some_and(|held| matches!(held.title.key, TitleKey::Tmdb { .. }));
            if self.state.is_addon_disabled(addon) && !keyed_by_tmdb {
                return None;
            }
        }

        if let Some(cached) = cached {
            match cached.title.key.clone() {
                TitleKey::Tmdb { id } => {
                    return tmdb::Kind::parse(&cached.title.r#type).map(|kind| Work::Discovered {
                        id: tmdb::TmdbId(id),
                        kind,
                    })
                }
                // A copy read through an Addon since switched off cannot be
                // read through it again: the fallbacks below are asked instead.
                TitleKey::Addon { addon, id } if !self.state.is_addon_disabled(&addon) => {
                    return TitleRef::parse(&cached.title.r#type, &id)
                        .ok()
                        .map(|asked| Work::Addon { addon, asked })
                }
                TitleKey::Addon { .. } => {}
            }
        }

        if let (Some(tmdb::ExternalId::Tmdb(id)), Some(kind)) = (
            tmdb::ExternalId::parse(&probe.r#type, &probe.id),
            tmdb::Kind::parse(&probe.r#type),
        ) {
            return Some(Work::Discovered { id, kind });
        }
        if let Some(addon) = &probe.addon {
            return TitleRef::parse(&probe.r#type, &probe.id)
                .ok()
                .map(|asked| Work::Addon {
                    addon: addon.clone(),
                    asked,
                });
        }

        // A Library entry names no Addon: the first configured, enabled one
        // that offers the Title's `meta` is the one that can read it.
        let requested = ResourceRequest::new(META, &probe.r#type, &probe.id);
        self.state
            .addons()
            .iter()
            .filter(|addon| addon.is_enabled())
            .find(|addon| addon.manifest().answers(&requested))
            .and_then(|addon| {
                TitleRef::parse(&probe.r#type, &probe.id)
                    .ok()
                    .map(|asked| Work::Addon {
                        addon: addon.id().clone(),
                        asked,
                    })
            })
    }

    /// Queue one read-ahead. It has no askers: nobody is waiting for it, and a
    /// refresh that changes something publishes a Snapshot rather than an
    /// Answer (#277).
    fn enqueue_read_ahead(&mut self, key: TitleKey, work: Work, answered: Option<Title>) {
        self.shared.background().enqueue(Job {
            key,
            answered,
            work,
            askers: Vec::new(),
        });
    }

    /// Take an Action, and publish or answer what came of it.
    ///
    /// Validation is pure and comes first. A question then resolves from a view
    /// frozen at this moment; a change applies where this call stands, and an
    /// Action that is rejected, that cannot be fetched, or that the store
    /// refuses leaves state and every future Snapshot exactly as they were. A
    /// play is the exception: it stands (ADR-0062).
    ///
    /// This is the one-call form for tests. The app shell and the wire reach the
    /// same two halves through [`crate::HostDoor`], which holds the change lock
    /// around a change; a direct caller here is serialized by `&mut self`.
    pub fn dispatch(&mut self, action: Action) -> Result<Response, ActionError> {
        self.dispatch_asking(action, None)
    }

    /// The same dispatch, saying where an Answer that follows the Response goes.
    ///
    /// A stale Title's open queues a refresh and answers the cached copy; when
    /// the refresh lands and differs, `revisions` receives the revised Answer
    /// (ADR-0038 §2). A caller with nobody to tell — every test that does not
    /// care about the revision — uses [`Host::dispatch`].
    pub fn dispatch_asking(
        &mut self,
        action: Action,
        revisions: Option<Arc<dyn RevisionSink>>,
    ) -> Result<Response, ActionError> {
        let validated = action.validate()?;
        if validated.is_question() {
            // A question publishes no Snapshot unless keeping the Title it read
            // moved Continue watching: the Answer is the asker's own business,
            // but a row every client draws is not (#274, #277).
            let answered = self.view().ask(validated, revisions.as_ref())?;
            let mut response = Response::answered(answered.answer);
            if answered.moved {
                response.snapshots.push(self.cache_changed());
            }
            Ok(response)
        } else {
            self.apply(validated)
        }
    }

    pub(crate) fn shared(&self) -> Shared {
        self.shared.clone()
    }

    /// Take every background job waiting, so the caller can run it with the
    /// Host's change lock released.
    pub(crate) fn take_jobs(&self) -> Vec<Job> {
        let mut background = self.shared.background();
        // A small device reads no Title ahead while something plays: those
        // wait, and only what a client is owed runs (ADR-0058 §3).
        if self.state.limits().is_some() && self.state.playback().is_live() {
            background.take_asked()
        } else {
            background.take()
        }
    }

    /// Prepare one drain: take any pending Watch progress migration candidates,
    /// fill the queue with what has come due, and take the jobs and the view
    /// they resolve over.
    ///
    /// This is the *one* place the daily caught-up scan is taken, so that every
    /// adapter that drains runs the same policy (ADR-0022's "one policy"): the
    /// shell drains through [`crate::HostDoor::drain`], and a test drains
    /// through [`Host::drain`], and neither can leave a check behind the other
    /// would run. A caught-up Title is checked when its record has come due, so
    /// a week can pass while the Host stays open; the scan itself is daily,
    /// which is the shortest rhythm any check runs at (ADR-0038 §5).
    ///
    /// The candidates and jobs are taken under the change lock and run outside
    /// it: the caller resolves them with the returned view and no lock held
    /// (ADR-0022).
    pub(crate) fn begin_drain(&mut self) -> (Vec<(String, String)>, Vec<Job>, HostView) {
        let now = self.clock.now_millis();
        if self
            .read_ahead_scanned_at
            .is_none_or(|scanned| now.saturating_sub(scanned) >= READ_AHEAD_SCAN_MILLIS)
        {
            self.queue_watch_read_ahead(true, now);
            self.read_ahead_scanned_at = Some(now);
        }

        let candidates = self.take_watch_migration_candidates();
        (candidates, self.take_jobs(), self.view())
    }

    /// Take the legacy Watch progress candidates when a migration pass is
    /// pending, clearing the flag so a second drain does not repeat the pass.
    fn take_watch_migration_candidates(&mut self) -> Vec<(String, String)> {
        if !self.watch_migration_pending {
            return Vec::new();
        }
        self.watch_migration_pending = false;
        watch_migrate::candidates(self.state.watch())
    }

    /// Re-read live Watch progress under the change lock, atomically replace
    /// migrated rows in the store, and answer whether Continue watching changed.
    ///
    /// If the store refuses the transaction, in-memory state is left untouched
    /// and no Snapshot is owed.
    pub(crate) fn commit_watch_migration(&mut self) -> bool {
        let skip = self
            .state
            .playback()
            .chosen()
            .map(|chosen| &chosen.now_playing.video);
        let plan = {
            let titles = self.shared.titles();
            let links = self.shared.title_links();
            watch_migrate::plan_migration(
                self.state.watch(),
                links.as_slice(),
                titles.cached(),
                skip,
            )
        };
        if plan.is_empty() {
            return false;
        }
        if let Err(error) = self.store.replace_watch_progress(&plan.remove, &plan.write) {
            tracing::warn!(%error, "could not persist migrated Watch progress; leaving state unchanged");
            return false;
        }
        let titles = self.shared.titles();
        let before = crate::progress::continue_watching(self.state.watch(), titles.cached());
        self.state.apply_watch_migration(&plan);
        let after = crate::progress::continue_watching(self.state.watch(), titles.cached());
        before != after
    }

    /// Run one Watch progress migration pass inline, returning a Snapshot only
    /// when Continue watching changed (#418).
    ///
    /// The windowed Host runs this through [`crate::HostDoor::drain`] or
    /// [`crate::HostDoor::migrate_watch`] so link lookups happen off the
    /// change lock; this inline form is for tests and direct callers.
    pub fn migrate_watch(&mut self) -> Option<Snapshot> {
        migrate_watch(self)
    }

    /// Run every background job waiting, a bounded fan-out at a time, and
    /// answer what a client is owed.
    ///
    /// The shell's worker thread drains through [`crate::HostDoor::drain`],
    /// which takes its jobs from [`Host::begin_drain`] and runs them with the
    /// change lock released; this inline form exists for tests and for a caller
    /// that already owns the Host. A read that changed a kept Title — or a
    /// Watch progress migration that moved Continue watching — publishes the
    /// Snapshot once for the whole drain (#277, #418, ADR-0038 §3).
    pub fn drain(&mut self) -> Drained {
        drain_queue(self)
    }

    /// Bump the revision and build the Snapshot a background cache write owes.
    ///
    /// Under the change lock, like every publication: a Snapshot is built from
    /// the whole state, and a half-applied change is not a state any client may
    /// see. The queue's fetch runs outside this lock, so the door calls this
    /// once the drain has finished (ADR-0022).
    pub(crate) fn cache_changed(&mut self) -> Snapshot {
        self.judge_away();
        self.revision += 1;
        self.snapshot()
    }

    /// Apply one change, publishing the Snapshot it owes and answering where it
    /// also answers.
    ///
    /// A direct caller is serialized by `&mut self`. The door carries out the
    /// same plan, so that what [`play::Planned`] asks the network for runs with the
    /// change lock released (ADR-0022, ADR-0052).
    pub fn apply(&mut self, validated: ValidatedAction) -> Result<Response, ActionError> {
        let planned = self.plan(validated)?;
        carry_out(self, planned)
    }

    /// Fold one resolved change into the state, keep what it left behind, and
    /// publish the Snapshot it owes.
    ///
    /// The tail of [`Host::apply`], and what the Host's own countdown plays
    /// through when it runs out: a next episode started by Autoplay is the same
    /// change `next_episode` makes, taken the same way (ADR-0040).
    fn commit(&mut self, change: Change, answer: Option<Answer>) -> Result<Response, ActionError> {
        // The Player already holds the new Video, so the store does not get to
        // refuse a play (ADR-0062).
        let is_play = matches!(change, Change::Play { .. });
        // What the change does to the Autoplay countdown, settled below.
        let countdown = CountdownEffect::of(&change);

        // The Title a pause or a stop leaves is the one the account is owed: the
        // Stream is still the Host's here, and after a stop it is not.
        let leaving = match &change {
            Change::SetPaused(true) | Change::Stop => self
                .playing_title()
                .map(|title| (title.r#type().to_owned(), title.id().to_owned())),
            Change::EditWatch(entry) => {
                Some((entry.title.r#type().to_owned(), entry.title.id().to_owned()))
            }
            _ => None,
        };
        let signing_in = matches!(change, Change::SignInStremio { .. });
        let signing_out = matches!(change, Change::SignOutStremio);
        let retry_watch_migration = matches!(
            change,
            Change::SetTmdbKey { .. } | Change::SetArmEnabled(true)
        );
        let account_changed = matches!(
            change,
            Change::SignInStremio { .. } | Change::SignOutStremio
        );
        // Signing out, and turning it off or on, forget the last sync's list.
        let forgets = matches!(change, Change::SignOutStremio | Change::SetAddonSync(_));
        let asks_addon_sync = matches!(
            change,
            Change::SyncAddonsRequested
                | Change::AddAddon(_)
                | Change::ReorderAddon { .. }
                | Change::RemoveAddon(_)
        );

        let mut next = self.state.clone();
        let now = self.clock.now_millis();
        let persist = next.apply(change, now);
        // Another Addon, another manifest of it, or TMDB: what was read from
        // the source before is stale from here on (ADR-0054).
        let switched = next.metadata_source() != self.state.metadata_source();
        if switched {
            next.metadata_source_changed(now);
        }
        // Written first, so a change that is kept is never kept without it.
        let noted = if switched {
            self.store.write_preferences(next.preferences())
        } else {
            Ok(())
        };
        let noted = noted.and_then(|()| match forgets {
            true => self.store.write_synced_addons(None),
            false => Ok(()),
        });
        let kept = noted.and_then(|()| match persist {
            Persist::Preferences => self.store.write_preferences(next.preferences()),
            Persist::Addons => self.store.write_addons(next.addons()),
            // One change — removing the Addon that owned the Featured catalog —
            // left two parts of the store out of date, and both are written: the
            // preference first, so a store read between the two writes never has
            // a Featured catalog naming the Addon the change is removing (#74).
            Persist::AddonsAndPreferences => self
                .store
                .write_preferences(next.preferences())
                .and_then(|()| self.store.write_addons(next.addons())),
            // One Video's Watch progress, written where it happened: the part of
            // a play that outlives the play (#29).
            Persist::Watch(entry) => match self.store.write_watch_progress(&entry) {
                Err(error) if is_play => {
                    tracing::warn!(%error, "could not keep the Watch progress of a play; a later write tries again");
                    Ok(())
                }
                written => written,
            },
            // A device joining or leaving the paired list (#31): the digest of
            // its token is what the store keeps, so the row can never be the token
            // itself.
            Persist::Device(device) => self.store.write_device(&device),
            Persist::RemoveDevice(id) => self.store.remove_device(&id),
            // The credential lives where the secret store keeps it, and playback
            // is not stored at all: nothing the non-secret store holds was left
            // behind by those.
            Persist::Nothing => Ok(()),
        });
        kept.map_err(|error| ActionError::Store {
            detail: error.to_string(),
        })?;

        self.state = next;
        if switched {
            self.shared.titles().source_switched(now);
        }
        // Only after the store kept it, and before the Response leaves.
        self.paired.follow(self.state.devices());
        self.revision += 1;
        if retry_watch_migration && watch_migrate::has_candidates(self.state.watch()) {
            self.watch_migration_pending = true;
        }
        self.note_idle();
        self.settle_countdown(countdown);
        if forgets || account_changed {
            self.addon_sync.reset();
        }
        if asks_addon_sync {
            self.queue_addon_sync();
        }
        if account_changed {
            self.account_epoch += 1;
            self.sign_ins += 1;
            self.library_writes += 1;
            self.pulled = pull::Pulled::default();
            self.shared
                .background()
                .clear_sync(|owner| self.stands(owner));
            self.shared.library().clear();
        }
        if signing_out {
            self.addon_sync.forget();
            self.sign_outs += 1;
            // The signed-out account's Library is not this Host's to protect:
            // its Titles compete for the bound like any other.
            self.shared.titles().protect_library(Vec::new());
        }

        // The account, last, and only when there is one. Both are queued: the
        // change above is made and answered without waiting for the account
        // (#30, #455).
        if signing_in {
            self.queue_pull();
        }
        if let Some((r#type, title)) = leaving {
            self.queue_push(&r#type, &title);
        }
        Ok(Response::changed(vec![self.snapshot()], answer))
    }

    /// Settle the cache's bound with the Titles the Library holds, and leave the
    /// cache holding their probes for the writes that follow.
    ///
    /// The account's Library is read after the Host starts, so a cache loaded
    /// before it must not trim to the bound on its own: this is where the bound
    /// is applied with every Library Title protected (ADR-0038 §1).
    fn settle_titles(&mut self, items: &[serde_json::Value], now: i64) {
        let library: Vec<TitleProbe> = items
            .iter()
            .filter_map(|raw| RemoteItem::parse(raw.clone()).ok())
            .filter(|item| !item.removed())
            .filter_map(|item| {
                let r#type = item.r#type()?;
                // Both spellings: a season link leaves the record's copy apart
                // from the one the Addon kept without a key.
                let probe_id = self.library_probe_id(r#type, item.id());
                let own = TitleProbe::new(None, r#type, &probe_id);
                Some([Some(own), self.record_probe(r#type, item.id())])
            })
            .flatten()
            .flatten()
            .collect();

        let watch: Vec<TitleProbe> = self
            .state
            .watch()
            .iter()
            .chain(self.others_watch.iter())
            .flat_map(|progress| {
                let stub = &progress.title;
                [
                    Some(TitleProbe::from_stub(stub)),
                    self.record_probe(stub.r#type(), stub.id()),
                ]
            })
            .flatten()
            .collect();
        let mut cache = self.shared.titles();
        cache.protect_library(library);
        cache.settle(now, &TitleProtection::holding(watch));
    }

    /// A probe for the record a kept link opens this id from, where there is one.
    fn record_probe(&self, r#type: &str, id: &str) -> Option<TitleProbe> {
        let (record, _) = HostView::opening_record(&self.shared, r#type, id);
        let spelled = tmdb::video_spelling(record?, None);
        Some(TitleProbe::new(None, r#type, &spelled))
    }

    /// The account and the key it is signed in with — or nothing, which is a
    /// Host that does not sync: no seam, or no `authKey`.
    ///
    /// The key is read at the moment of use and dropped with the call, like the
    /// TMDB key: it reaches neither state nor a Snapshot.
    fn account(&self) -> Option<(Arc<dyn StremioApi>, String)> {
        self.account_of(self.profiles.open?)
    }

    /// The same for one profile's own calls, with its key and no other.
    fn account_of(&self, profile: ProfileId) -> Option<(Arc<dyn StremioApi>, String)> {
        // Signed out, a profile's key left behind is not used.
        if !self.state.protection().stremio_held {
            return None;
        }
        let stremio = self.stremio.clone()?;
        let key = self
            .secrets
            .read(self.profiles.key_of(profile))
            .ok()
            .flatten()?;
        Some((stremio, key))
    }

    /// Whether nobody is chosen: `state` then holds nobody's data, and
    /// `store` is the local place, for what is the device's.
    pub(super) fn closed(&self) -> bool {
        self.profiles.open.is_none() || self.overdue
    }

    fn note_main_key(&mut self) {
        let held = self.secrets.read(CredentialKind::StremioAuthKey);
        self.main_key_held = matches!(held, Ok(Some(_)));
        self.main_key_dead = false;
    }

    /// The profile whose data `store` and `state` hold.
    fn data_profile(&self) -> ProfileId {
        self.profiles.open.unwrap_or_else(ProfileId::local)
    }

    fn library_probe_id(&self, r#type: &str, id: &str) -> String {
        self.shared
            .title_links()
            .tmdb_for(r#type, id)
            .map(|tmdb_id| tmdb::video_spelling(tmdb_id, None))
            .unwrap_or_else(|| id.to_owned())
    }

    /// Read the Player, and publish where playback stands now.
    ///
    /// The one door that is not an Action: playback moves on its own, so the
    /// Host looks at its own Player between Actions and folds what it reports
    /// into state. A report that says exactly what the Host holds moves nothing
    /// and publishes nothing. A position that moved is not by itself a change:
    /// clients project the clock from the position a Snapshot anchored, so the
    /// tick updates the Host's own record and lets the next public change or
    /// Watch progress write carry the correction. A Stream that ended, an open
    /// that failed, a track list that arrived and a control that moved are what
    /// a client cannot invent and therefore what publishes.
    ///
    /// The Host holds no clock of its own — host-core has no threads and no
    /// timers — so whoever owns the shell's event loop calls this while
    /// something is playing (ADR-0013, ADR-0033).
    pub fn sample(&mut self) -> Option<Snapshot> {
        let signed_in = self
            .due_code_read()
            .and_then(|poll| self.finish_code_read(poll.read()));
        let (snapshot, job) = self.sample_step();
        if let Some(subtitles) = self.take_subtitles_job() {
            let found = subtitles.resolve();
            self.finish_subtitles(found);
        }
        let snapshot = self
            .take_countdown_job()
            .and_then(|job| self.finish_countdown(job.resolve()))
            .or(snapshot)
            .or(signed_in);
        match job {
            None => snapshot,
            Some(job) => {
                let resolved = job.resolve();
                self.finish_on_the_clock(resolved).or(snapshot)
            }
        }
    }

    /// One tick, without resolving what it found has to be opened.
    pub(crate) fn sample_step(&mut self) -> (Option<Snapshot>, Option<PlayJob>) {
        self.judge_away();
        let owed = std::mem::take(&mut self.unpublished);
        let (snapshot, job) = self.tick();
        (snapshot.or_else(|| owed.then(|| self.snapshot())), job)
    }

    /// Apply what a tick's job found, which no client is waiting for.
    pub(crate) fn finish_on_the_clock(&mut self, resolved: ResolvedPlay) -> Option<Snapshot> {
        // Looked up with the Host let go: a TV's time may have passed
        // meanwhile, and what was found is then nobody's to play.
        self.judge_away();
        match self.finish(resolved) {
            Ok(mut response) => response.snapshots.pop(),
            Err(error) => {
                tracing::warn!(
                    kind = error.kind(),
                    "what the Host opened on its own failed"
                );
                None
            }
        }
    }

    /// Note a Snapshot the next tick owes: a tick's job applied off the clock.
    pub(crate) fn owe_snapshot(&mut self) {
        self.unpublished = true;
    }

    fn tick(&mut self) -> (Option<Snapshot>, Option<PlayJob>) {
        // What the Player says of a Stream being left must not move its
        // position before the close is kept.
        if self.overdue {
            return (None, None);
        }
        let drained = self.drain_torrent_reports();
        if let Some(sentence) = drained.ending {
            return (Some(self.end_with_failure(sentence)), None);
        }
        let status_moved = drained.status_moved;
        if drained.exited {
            let (snapshot, job) = self.recover_from_engine_exit();
            if snapshot.is_some() {
                return (snapshot, job);
            }
        }

        // A released Stream is the Host's record of it: what the Player says
        // about a URL nobody serves is not news (ADR-0042 §3).
        if self.released || self.recovering {
            return (None, None);
        }
        let mut observation = self.player.observe();
        self.prefer_the_engines_failure(&mut observation);

        // A torrent nobody shares is given up on while its Stream is still
        // opening, and never after: a Stream the Player has got past opening is
        // not measured again (ADR-0042 §5).
        if self.giving_up_on_opening(&observation) {
            return (Some(self.end_with_failure(NOBODY_SHARING.to_owned())), None);
        }

        // The Host's own countdown is checked against its clock *before* an
        // unchanged report returns early below: nothing about a Stream that
        // sits on its last frame changes, and the countdown must still run out.
        // A report that says the Stream is no longer ended — a Stream that
        // came back to life — ends the countdown instead (ADR-0040).
        let mut countdown_ended = false;
        if !self.state.playback().has_ended() {
            self.drop_read();
        }
        if let Some(pending) = &self.autoplay {
            if observation.state != PlaybackState::Ended {
                self.autoplay = None;
                self.advancing = None;
                countdown_ended = true;
            } else if pending.expired(self.clock.now_millis())
                // A client's play beats the countdown, even before it is found.
                && self.advancing.is_none()
                && !self.play_pending()
            {
                return self.autoplay_expired();
            }
        }

        // A torrent idle long enough is let go here, after the countdown had its
        // turn — an episode that is about to play is not idle — and the report
        // that was read is dropped with it: from now on the Host's record stands
        // (ADR-0042 §3).
        if self.advancing.is_none() && self.idle.due(self.clock.now_millis()) {
            return (self.release_idle_torrent(), None);
        }

        // The first report of a Stream is where the Seek preview's ceiling is
        // decided: a Stream too dear to ask twice, or one that will not say what
        // it costs, is never previewed, and the worker is let go of here rather
        // than after it has already spent the connection. The decision is taken
        // once per Stream — a later report does not revisit it — and it is never
        // published: a brake is not something a client sees (ADR-0028). Only a
        // Stream that is actually playing is asked about: a report that still
        // describes the last file has nothing to say about this one.
        if self.preview_gate == PreviewCeiling::Waiting
            && matches!(
                observation.state,
                PlaybackState::Playing | PlaybackState::Paused
            )
        {
            let waited = self.preview_since.is_some_and(|since| {
                self.clock.now_millis().saturating_sub(since) >= PREVIEW_BITRATE_GRACE_MS
            });
            let decided = preview_ceiling(observation.statistics.as_ref(), waited);
            if decided != PreviewCeiling::Waiting {
                if !decided.affordable() {
                    self.previewer.disarm();
                }
                self.preview_gate = decided;
            }
        }

        // The first report of a Stream's Tracks is where the Host chooses the
        // soundtrack and then the subtitle itself (ADR-0041). They are told
        // before the report is folded in, and the choices are carried into the
        // folded record below, so the Snapshot already says what the Host chose.
        let mut initial = self.choose_initial_tracks(&observation);

        // A report that holds the Addon subtitles the Host added is where it
        // switches to the best of them, once (ADR-0041).
        if let Some(switched) = self.switch_to_addon_subtitle(&observation) {
            initial.subtitle = Some(switched);
        }

        // Reading the Player's report is also where the Host notices a Stream
        // that lacks a language it was asked for, and offers the Addon fallback
        // once: a Stream that needs subtitles needs them whether or not a client
        // has a menu open, so no client can cause or prevent it (ADR-0014). The
        // tick only plans the asking, which is made outside the change lock. It
        // follows the choice above: what is embedded shows at once, and the
        // added Tracks are chosen from when they appear in a later report.
        if self.offers_subtitles(&observation) {
            self.plan_subtitles(&observation);
        }

        let was_ended = self.state.playback().has_ended();
        let before = self.state.playback().state();
        let Some(mut next) = self.state.playback().advanced(&observation) else {
            // Nothing the Player said moved; only the countdown ending can.
            if countdown_ended || status_moved {
                self.revision += 1;
                return (Some(self.snapshot()), None);
            }
            return (None, None);
        };
        if let Some(id) = initial.audio {
            next.select(TrackKind::Audio, Some(id));
        }
        if let Some(choice) = initial.subtitle {
            next.select(TrackKind::Subtitle, choice.track());
        }
        // A Stream that ended or failed has no controls to clear (#432).
        if !next.is_live() {
            self.cover_picture(0.0);
        }
        let failed_open = next.state() == PlaybackState::Idle;
        if failed_open {
            next.clear_torrent_status();
        }
        let published = next.differs_publicly_from(self.state.playback());
        let reached_the_end = next.has_ended() && !was_ended;

        self.state.set_playback(next);
        if failed_open {
            self.let_go_failed_open_torrent();
        }
        self.note_idle();

        // The tick where an episode's Stream becomes `Ended` is the one that
        // plans the countdown, if one is owed. The list is read outside the
        // change lock, and the end is told with what was found.
        if reached_the_end {
            self.autoplay = None;
            self.drop_read();
            self.plan_countdown(Some(before));
        }

        // Where playback has got to is Watch progress the moment it is worth
        // writing — a position that moved a few seconds, a Video that finished,
        // a duration that arrived — and it is written *now* rather than on a
        // stop, which is what survives a Host killed mid-Stream (#29). A store
        // that refuses the write loses this tick and not the Stream: the next
        // write is seconds away, and playback is not the store's to stop. The
        // write is also the low-rate correction a projecting client gets: the
        // Snapshot carries the position its clock should be anchored to.
        let now = self.clock.now_millis();
        let written = self.state.refresh_watch(now, false);
        let corrected = written.is_some();
        if let Some(entry) = written {
            let _ = self.store.write_watch_progress(&entry);
        }

        // Reaching `Ended` finishes the Video in Watch progress above, so push
        // its Title once on the transition — never on later ticks that stay on
        // `Ended` (#315).
        if !was_ended && self.state.playback().has_ended() {
            if let Some(title) = self.playing_title() {
                let (r#type, id) = (title.r#type().to_owned(), title.id().to_owned());
                self.queue_push(&r#type, &id);
            }
        }

        if !published && !corrected && !countdown_ended && !status_moved {
            return (None, None);
        }

        self.revision += 1;
        (Some(self.snapshot()), None)
    }

    /// The soundtrack and the subtitle the Host tells the Player to select, on
    /// the first report of this Stream's Tracks, or nothing.
    ///
    /// The first observation with a track list while the Stream plays or is
    /// paused is the one the choice is made from, once per Stream: a report
    /// still describing an open in flight, or one that could not read the list,
    /// spends nothing, and a later report never re-chooses (a list changed
    /// mid-Stream applies from the next Stream). The Host ranks the audio Tracks
    /// against Audio languages, then the subtitle Tracks against Subtitle
    /// languages with the soundtrack's language to hand, and tells `AudioTrack`
    /// then `SubtitleTrack` only where its choice differs from the Track the Player has
    /// selected (ADR-0041). The Hand pick, where the owner made one earlier in
    /// this Title, is ranked ahead of the lists.
    fn choose_initial_tracks(&mut self, observation: &Observation) -> InitialChoice {
        let mut told = InitialChoice::default();
        if !self.state.playback().has_stream()
            || self.state.playback().chosen_initial()
            || !observation.is_running()
        {
            return told;
        }
        let Some(tracks) = observation.tracks.as_deref() else {
            return told;
        };
        self.state.record_initial_choice();

        // The soundtrack first. A Player that refuses leaves the Host's record
        // where the Player has it, and the subtitle is then chosen against what plays.
        let mut heard = tracks::selected(tracks, TrackKind::Audio).map(|track| track.id);
        if let Some(chosen) = tracks::choose_soundtrack(
            tracks,
            self.state.preferences().audio_languages(),
            self.state.hand_pick().audio(),
        ) {
            if heard == Some(chosen) {
                // Already what the Player plays.
            } else if self.player.tell(Telling::AudioTrack(chosen)).is_ok() {
                told.audio = Some(chosen);
                heard = Some(chosen);
            }
        }
        let soundtrack_language = heard
            .and_then(|id| tracks.iter().find(|track| track.id == id))
            .and_then(tracks::language_of);

        told.subtitle = self.tell_subtitle_choice(tracks, soundtrack_language.as_ref());
        told
    }

    /// Rank the subtitle Tracks and tell the Player where the answer differs
    /// from what it has selected: `Some(choice)` when the Player took the
    /// Telling.
    fn tell_subtitle_choice(
        &self,
        tracks: &[Track],
        soundtrack_language: Option<&Language>,
    ) -> Option<SubtitleChoice> {
        let chosen = tracks::choose_subtitle(
            tracks,
            self.state.preferences().subtitle_languages(),
            self.state.hand_pick().subtitle(),
            soundtrack_language,
        );
        let selected = tracks::selected(tracks, TrackKind::Subtitle).map(|track| track.id);
        if selected != chosen.track()
            && self
                .player
                .tell(Telling::SubtitleTrack(chosen.track()))
                .is_ok()
        {
            return Some(chosen);
        }
        None
    }

    /// The Host's one switch to an Addon subtitle, or nothing.
    ///
    /// On the first observation, after the Addons were asked, whose report
    /// accounts for every subtitle the Host added (a Track, or given up on), the subtitle is chosen again with the
    /// soundtrack that plays now, and the Player is told where the answer
    /// differs from what it has selected. This is decided once per Stream and
    /// never again, so a switch does not jump around while the owner watches,
    /// and where the Addons added nothing nothing is awaited and nothing
    /// happens (ADR-0041). A report that does not hold the Tracks yet, or could
    /// not be read, spends nothing.
    fn switch_to_addon_subtitle(&mut self, observation: &Observation) -> Option<SubtitleChoice> {
        let awaited = self.state.playback().addon_tracks_awaited();
        if awaited == 0 || !self.state.playback().has_stream() || !observation.is_running() {
            return None;
        }
        let tracks = observation.tracks.as_deref()?;
        let added = tracks
            .iter()
            .filter(|track| track.kind == TrackKind::Subtitle && !track.embedded)
            .count();
        if added + observation.failed_subtitles < awaited {
            return None;
        }
        self.state.record_addon_switch_done();

        let soundtrack_language =
            tracks::selected(tracks, TrackKind::Audio).and_then(tracks::language_of);
        self.tell_subtitle_choice(tracks, soundtrack_language.as_ref())
    }

    /// Whether the Addon subtitles fallback is owed right now.
    ///
    /// Only when the Stream is loaded and live — not merely opening — the
    /// Player has *said* what the Stream carries, and this Stream has not been
    /// asked about yet. What it has to lack depends on what the Host is
    /// choosing by (ADR-0041):
    ///
    /// - With Subtitle languages (or a Hand pick), some listed language has no
    ///   embedded subtitle Track that answers it: [`missing_languages`].
    /// - Following the file (an empty list), the file carries no embedded
    ///   subtitle Track at all, as it always was.
    ///
    /// The attempt is per Stream, so a Stream that lacks what it is asked for is
    /// asked about once rather than every tick.
    ///
    /// `tracks` being `None` is a Player that could not read the track list,
    /// which is not the same as a Stream with no subtitles in it: the fallback
    /// waits for a report it can act on, and a failed read leaves the attempt
    /// un-made rather than spending it on the wrong answer (ADR-0014).
    fn offers_subtitles(&self, observation: &Observation) -> bool {
        if !self.state.playback().has_stream() || self.state.playback().subtitles_attempted() {
            return false;
        }
        if !observation.is_running() {
            return false;
        }
        let Some(tracks) = observation.tracks.as_deref() else {
            return false;
        };

        if self.follows_the_file() {
            return !tracks
                .iter()
                .any(|track| track.kind == TrackKind::Subtitle && track.embedded);
        }
        !self.missing_subtitle_languages(tracks).is_empty()
    }

    /// Whether the Host follows the file for subtitles: no Subtitle languages
    /// and no subtitle Hand pick, so no language is asked of any Addon
    /// (ADR-0041).
    fn follows_the_file(&self) -> bool {
        self.state
            .preferences()
            .subtitle_languages()
            .as_slice()
            .is_empty()
            && self.state.hand_pick().subtitle().is_none()
    }

    /// The languages this Stream's file lacks: the Hand pick's, then the listed
    /// ones.
    fn missing_subtitle_languages(&self, tracks: &[Track]) -> Vec<Language> {
        missing_languages(
            tracks,
            self.state.preferences().subtitle_languages(),
            self.state.hand_pick().subtitle(),
        )
    }

    /// Turn a validated change into the change it will make.
    ///
    /// This is where a change's I/O under the lock happens: a credential is
    /// written, the Player is told, so that what reaches
    /// state is already a decided thing. A failure here has touched neither
    /// state nor store. A question never reaches this method (ADR-0022).
    fn change(&mut self, validated: ValidatedAction) -> Result<Resolved, ActionError> {
        Ok(match validated {
            ValidatedAction::SetSubtitleLanguages(languages) => {
                // The preference is the Host's and persists whether or not the
                // Player takes it; a Player that refuses is not a reason a
                // client cannot express a preference (ADR-0013). Told to the
                // Player as its first guess for the next Stream; the Stream
                // playing keeps its tracks (ADR-0041).
                let _ = self
                    .player
                    .tell(Telling::SubtitleLanguages(languages.clone()));
                Resolved::Change(Change::SetSubtitleLanguages(languages))
            }
            ValidatedAction::SetAudioLanguages(languages) => {
                let _ = self.player.tell(Telling::AudioLanguages(languages.clone()));
                Resolved::Change(Change::SetAudioLanguages(languages))
            }
            ValidatedAction::SetSubtitleColor(color) => {
                // A preference the Host keeps whether or not the Player takes
                // it: a Player that refuses is not a reason a client cannot
                // express one (ADR-0013, ADR-0024).
                let _ = self.player.tell(Telling::SubtitleColor(color.clone()));
                Resolved::Change(Change::SetSubtitleColor(color))
            }
            ValidatedAction::SetSubtitleScale(scale) => {
                let _ = self.player.tell(Telling::SubtitleScale(scale));
                Resolved::Change(Change::SetSubtitleScale(scale))
            }
            ValidatedAction::SetStreamBuffer(buffer) => {
                if let Some(limits) = self.state.limits() {
                    limits.check_stream_buffer(buffer)?;
                }
                // A buffer is a preference the Host keeps whether or not the
                // Player takes it, like the appearance beside it; the Player's
                // buffer limits move without reopening the Stream (ADR-0026).
                let _ = self.player.tell(Telling::StreamBuffer(buffer));
                // A torrent's read-ahead follows it too (ADR-0042 §3).
                self.tell_torrent_limits(buffer, self.state.preferences().torrent_cache());
                Resolved::Change(Change::SetStreamBuffer(buffer))
            }
            ValidatedAction::SetTorrentCache(cache) => {
                if let Some(limits) = self.state.limits() {
                    limits.check_torrent_cache(cache)?;
                }
                // Told at once, so a torrent already held is trimmed to it; a
                // refusing or absent engine does not stop the Host holding the
                // preference (ADR-0042 §3).
                self.tell_torrent_limits(self.state.preferences().stream_buffer(), cache);
                Resolved::Change(Change::SetTorrentCache(cache))
            }
            ValidatedAction::SetUpNextPlayback(playback) => {
                // A preference and nothing else: the Player is not told, because
                // what Play does is decided by the client that presses it from
                // the Snapshot (#276).
                Resolved::Change(Change::SetUpNextPlayback(playback))
            }
            ValidatedAction::SetAutoplay(autoplay) => {
                // A preference, and where it is switched on while the Host sits
                // on an ended episode, the countdown it was waiting for
                // ([`Host::commit`]).
                Resolved::Change(Change::SetAutoplay(autoplay))
            }
            ValidatedAction::SetShowAddonText(show) => {
                Resolved::Change(Change::SetShowAddonText(show))
            }
            ValidatedAction::SetShowCast(show) => Resolved::Change(Change::SetShowCast(show)),
            ValidatedAction::SetMode(mode) => {
                ModeSnapshot::check(self.state.modes(), mode)?;
                Resolved::Change(Change::SetMode(mode))
            }
            ValidatedAction::SetShowMoreLikeThis(show) => {
                Resolved::Change(Change::SetShowMoreLikeThis(show))
            }
            ValidatedAction::SetArmEnabled(enabled) => {
                Resolved::Change(Change::SetArmEnabled(enabled))
            }
            ValidatedAction::CancelAutoplay => {
                // With nothing counting down there is nothing to say: two
                // clients pressing Cancel together is harmless.
                if self.autoplay.is_none() && self.looking.is_none() {
                    Resolved::Silent
                } else {
                    Resolved::Change(Change::CancelAutoplay)
                }
            }
            ValidatedAction::ReorderAddon { id, position } => {
                if !self.state.has_addon(&id) {
                    return Err(ActionError::UnknownAddon {
                        id: id.as_str().to_owned(),
                    });
                }
                // A position is a place in the list the Host has, 0-based: the
                // last Addon stands at `count - 1`, and every number that is
                // not one of those places — a negative a client counted to, a
                // place past the end — is the same refusal (#74).
                let count = self.state.addons().len();
                let position = usize::try_from(position)
                    .ok()
                    .filter(|position| *position < count)
                    .ok_or_else(|| ActionError::InvalidPosition {
                        id: id.as_str().to_owned(),
                        position,
                        count,
                    })?;
                self.may_manage_addons()?;
                Resolved::Change(Change::ReorderAddon { id, position })
            }
            ValidatedAction::SetFeaturedCatalog { addon, catalog } => {
                let configured = self.addon(&addon)?;
                if !configured.is_enabled() {
                    return Err(ActionError::AddonDisabled {
                        id: configured.id().as_str().to_owned(),
                    });
                }
                // The Catalog is the Addon's own: one the manifest does not
                // declare is one the Host could never ask for, so it is refused
                // where it is named rather than left to fail on Home (#74).
                if configured
                    .manifest()
                    .catalog(&catalog.r#type, &catalog.id)
                    .is_none()
                {
                    return Err(ActionError::UnknownCatalog {
                        addon: configured.id().clone(),
                        catalog,
                    });
                }
                Resolved::Change(Change::SetFeaturedCatalog(FeaturedCatalog {
                    addon,
                    catalog,
                }))
            }
            ValidatedAction::ClearFeaturedCatalog => Resolved::Change(Change::ClearFeaturedCatalog),
            ValidatedAction::SetMetadataSource(chosen) => {
                if let Some(id) = &chosen {
                    // A disabled Addon may be chosen: it is in effect once
                    // enabled.
                    if !self.addon(id)?.manifest().can_be_metadata_source() {
                        return Err(ActionError::NotAMetadataSource {
                            id: id.as_str().to_owned(),
                        });
                    }
                }
                Resolved::Change(Change::SetMetadataSource(chosen))
            }
            ValidatedAction::RemoveAddon(id) => {
                if !self.state.has_addon(&id) {
                    return Err(ActionError::UnknownAddon {
                        id: id.as_str().to_owned(),
                    });
                }
                self.may_manage_addons()?;
                Resolved::Change(Change::RemoveAddon(id))
            }
            ValidatedAction::SetAddonEnabled { addon, enabled } => {
                if !self.state.has_addon(&addon) {
                    return Err(ActionError::UnknownAddon {
                        id: addon.as_str().to_owned(),
                    });
                }
                Resolved::Change(Change::SetAddonEnabled { addon, enabled })
            }
            ValidatedAction::SetTmdbKey(key) => {
                // The credential goes straight to where it lives and is not
                // carried anywhere past this call: the change that reaches
                // state is only where the store *is*.
                self.secrets
                    .write(CredentialKind::TmdbKey, key.as_str())
                    .map_err(|error| ActionError::Secret {
                        detail: error.to_string(),
                    })?;
                self.forget_set_aside(CredentialKind::TmdbKey);
                Resolved::Change(Change::SetTmdbKey {
                    backend: self.secrets.backend(),
                })
            }
            ValidatedAction::CancelStremioCode => {
                self.end_code_wait();
                Resolved::Silent
            }
            ValidatedAction::SetAddonSync(false, profile) => {
                self.drawn_for(profile)?;
                Resolved::Change(Change::SetAddonSync(false))
            }
            ValidatedAction::ChooseAddonSync {
                choice,
                shown,
                profile,
            } => {
                self.drawn_for(profile)?;
                if self.choose_addon_sync(choice, shown) {
                    Resolved::Change(Change::SyncAddonsRequested)
                } else {
                    Resolved::Silent
                }
            }
            ValidatedAction::SyncAddons => {
                if self.state.preferences().addon_sync() && !self.addon_sync_snapshot().choice_owed
                {
                    Resolved::Change(Change::SyncAddonsRequested)
                } else {
                    Resolved::Silent
                }
            }
            ValidatedAction::AddonsOpened => {
                if self.addons_opened() {
                    Resolved::Change(Change::SyncAddonsRequested)
                } else {
                    Resolved::Silent
                }
            }
            // Planned, so the account is read with the lock released.
            ValidatedAction::SetAddonSync(true, _) => {
                return Err(ActionError::Malformed {
                    detail: "turning Addon sync on is planned, not applied".to_owned(),
                })
            }
            // Planned, so Stremio is asked with the lock released.
            ValidatedAction::ChooseProfile { .. } | ValidatedAction::ProfilesOpened => {
                return Err(ActionError::Malformed {
                    detail: "choosing a profile is planned, not applied".to_owned(),
                })
            }
            // Planned, so Stremio is asked with the lock released.
            ValidatedAction::StartStremioCode => {
                return Err(ActionError::Malformed {
                    detail: "a sign-in by code is planned, not applied".to_owned(),
                })
            }
            // Its own way: the data in front may change with it.
            ValidatedAction::SignOutStremio => {
                return Err(ActionError::Malformed {
                    detail: "signing out is its own change".to_owned(),
                })
            }
            // Planned, so the manifest is fetched with the lock released.
            ValidatedAction::AddAddon(_) => {
                return Err(ActionError::Malformed {
                    detail: "adding an Addon is planned, not applied".to_owned(),
                })
            }
            // Planned, so Stremio is asked with the lock released.
            ValidatedAction::SignInStremio(_) => {
                return Err(ActionError::Malformed {
                    detail: "a sign-in by password is planned, not applied".to_owned(),
                })
            }
            ValidatedAction::SaveToLibrary(_) | ValidatedAction::RemoveFromLibrary(_) => {
                return Err(ActionError::Malformed {
                    detail: "a Library write is planned, not applied".to_owned(),
                })
            }
            ValidatedAction::PairDevice { code, name } => {
                // The code is the whole of what lets a device in, so it is the
                // one thing judged: whatever the Host is showing and nothing
                // else. A wrong, spent or expired code is the same refusal — the
                // Host has nothing useful to say about a string it refuses.
                if self.state.pairing() != &code {
                    return Err(ActionError::Pairing);
                }
                // The device and its token are minted here, where entropy is
                // available: what reaches state is a digest and what reaches the
                // device is the token, once.
                let (device, token) = Device::paired(name, self.clock.now_millis());
                let answer = Answer::Paired {
                    device: device.summary(),
                    token,
                };
                Resolved::Changed {
                    change: Change::PairDevice {
                        device: Box::new(device),
                        // Redeeming spends the code; the one the Host shows from
                        // here on is drawn with it.
                        next_code: PairingCode::generate(),
                    },
                    answer,
                }
            }
            ValidatedAction::RevokeDevice(id) => {
                if !self.state.has_device(&id) {
                    return Err(ActionError::UnknownDevice {
                        id: id.as_str().to_owned(),
                    });
                }
                Resolved::Change(Change::RevokeDevice(id))
            }
            // A question resolves from a view outside this lock; the door never
            // sends one here. Refused rather than answered if it does.
            ValidatedAction::BrowseCatalog { .. }
            | ValidatedAction::SearchCatalogs { .. }
            | ValidatedAction::Discover { .. }
            | ValidatedAction::Search { .. }
            | ValidatedAction::OpenTitle { .. }
            | ValidatedAction::OpenDiscoveredTitle { .. }
            | ValidatedAction::FindStreams { .. }
            | ValidatedAction::Preview { .. }
            | ValidatedAction::Library
            | ValidatedAction::StremioAccount => {
                return Err(ActionError::Malformed {
                    detail: "a question is not a change".to_owned(),
                })
            }
            // Every Action that opens a Stream is planned, and never reaches
            // here (ADR-0052).
            ValidatedAction::PlayStream { .. }
            | ValidatedAction::SwitchStream { .. }
            | ValidatedAction::Resume { .. }
            | ValidatedAction::PlayUpNext { .. }
            | ValidatedAction::NextEpisode
            | ValidatedAction::PreviousEpisode => {
                return Err(ActionError::Malformed {
                    detail: "an opening is planned, not applied".to_owned(),
                })
            }
            ValidatedAction::SetPaused { paused } => {
                self.playing(Control::Pause)?;
                self.told(Telling::Pause(paused))?;
                if paused {
                    self.pauses += 1;
                }
                Resolved::Change(Change::SetPaused(paused))
            }
            ValidatedAction::Seek { target } => {
                self.playing(Control::Seek)?;
                self.told(Telling::Seek(target))?;
                Resolved::Change(Change::Seek(target))
            }
            ValidatedAction::SetAudioTrack { track } => {
                self.playing(Control::AudioTrack)?;
                self.known_track(Control::AudioTrack, TrackKind::Audio, track)?;
                self.picked(Change::SetAudioTrack(track), Telling::AudioTrack(track))?
            }
            ValidatedAction::SetSubtitleTrack { track } => {
                self.playing(Control::SubtitleTrack)?;
                if let Some(id) = track {
                    self.known_track(Control::SubtitleTrack, TrackKind::Subtitle, id)?;
                }
                self.picked(
                    Change::SetSubtitleTrack(track),
                    Telling::SubtitleTrack(track),
                )?
            }
            ValidatedAction::SetSubtitleDelay { seconds } => {
                self.playing(Control::SubtitleDelay)?;
                self.told(Telling::SubtitleDelay { seconds })?;
                Resolved::Change(Change::SetSubtitleDelay(seconds))
            }
            ValidatedAction::SetSpeed { rate } => {
                self.playing(Control::Speed)?;
                self.told(Telling::Speed { rate })?;
                Resolved::Change(Change::SetSpeed(rate))
            }
            ValidatedAction::SetVolume { level } => {
                self.playing(Control::Volume)?;
                self.told(Telling::Volume { level })?;
                Resolved::Change(Change::SetVolume(level))
            }
            ValidatedAction::SetMuted { muted } => {
                self.playing(Control::Mute)?;
                self.told(Telling::Muted(muted))?;
                Resolved::Change(Change::SetMuted(muted))
            }
            ValidatedAction::NextChapter => self.chapter_jump(ChapterStep::Next)?,
            ValidatedAction::PreviousChapter => self.chapter_jump(ChapterStep::Previous)?,
            ValidatedAction::SetChapter { index } => {
                self.playing(Control::Chapter)?;
                // The chapter list is the Host's own record of what the Player
                // last reported, so an index past it names nothing to move to.
                if index >= self.state.playback().chapters().len() {
                    return Err(ActionError::UnknownChapter { index });
                }
                self.chapter_jump(ChapterStep::At { index })?
            }
            ValidatedAction::SetCrop { crop } => {
                self.playing(Control::Crop)?;
                self.told(Telling::Crop(crop.clone()))?;
                Resolved::Change(Change::SetCrop(crop))
            }
            ValidatedAction::Autocrop => {
                // The Player's own script does the detecting and moves the
                // crop; the Host only asks. Its record of the rectangle follows
                // the next report, so this Change moves nothing (#119).
                self.playing(Control::Autocrop)?;
                self.told(Telling::Autocrop)?;
                Resolved::Change(Change::Autocrop)
            }
            ValidatedAction::SetAspect { aspect } => {
                self.playing(Control::Aspect)?;
                self.told(Telling::Aspect(aspect))?;
                Resolved::Change(Change::SetAspect(aspect))
            }
            ValidatedAction::StopPlayback => {
                // A stop is allowed whenever the Host is on a Stream at all,
                // including a Stream that failed to open: it is how a client
                // clears the failure and goes back to what it was reading.
                // Stopping cancels what is still being found, even before
                // there is a Stream to stop (ADR-0052).
                let pending = self.play_pending();
                self.cancel_plays();
                if !self.state.playback().has_stream() {
                    if pending {
                        return Ok(Resolved::Silent);
                    }
                    return Err(ActionError::NothingPlaying {
                        control: Control::Stop,
                    });
                }
                self.player.stop().map_err(|error| ActionError::Playback {
                    detail: error.to_string(),
                })?;
                // Nothing is playing, so the previewer has nothing to be armed
                // for: letting the URL go ends a second connection the Stream
                // was only lent (ADR-0028).
                self.disarm_preview();
                self.let_go_held_torrent();
                self.released = false;
                self.recovering = false;
                self.stream += 1;
                self.cover_picture(0.0);
                Resolved::Change(Change::Stop)
            }
            ValidatedAction::RemoveFromContinueWatching { title } => {
                self.card(&title)?;
                let now = self.clock.now_millis();
                let entry = crate::progress::dismissal(self.state.watch(), &title, now)
                    .ok_or_else(|| not_on_the_row(&title))?;
                Resolved::Change(Change::EditWatch(Box::new(entry)))
            }
            ValidatedAction::MarkWatched { title } => {
                let card = self.card(&title)?;
                let now = self.clock.now_millis();
                let entry = crate::progress::marked_watched(self.state.watch(), &title, &card, now)
                    .ok_or_else(|| not_on_the_row(&title))?;
                Resolved::Change(Change::EditWatch(Box::new(entry)))
            }
            ValidatedAction::LookHint { addon, title } => {
                // Fire-and-forget: the queue holds the read, and nothing state
                // publishes is touched (ADR-0038 §3, #278).
                self.view().look_hint(addon, title);
                Resolved::Silent
            }
            ValidatedAction::CoverPicture { bottom } => {
                // Nothing to clear of anything where no Stream is up.
                if self.state.playback().is_live() || bottom == 0.0 {
                    self.cover_picture(bottom);
                }
                Resolved::Silent
            }
        })
    }

    /// Refuse a control about a Stream the Player is not on: one that never
    /// played, one whose open failed, or one that has ended. The episode steps
    /// and the Stream switch are the exceptions and go through
    /// [`Self::stepping`] and [`Self::switching`] instead.
    fn playing(&self, control: Control) -> Result<(), ActionError> {
        if self.state.playback().is_live() {
            return Ok(());
        }

        Err(ActionError::NothingPlaying { control })
    }

    /// Refuse an episode step about a Stream the Player is not on. A Stream
    /// that reached its end is still a position in its Title, so the step after
    /// it stays takeable — that is what the after-end affordance draws (#68);
    /// a stop or a failed open is not a position to step from.
    fn stepping(&self, control: Control) -> Result<(), ActionError> {
        let playback = self.state.playback();
        if playback.is_live() || playback.has_ended() {
            return Ok(());
        }

        Err(ActionError::NothingPlaying { control })
    }

    /// Refuse a Stream switch with no Stream to switch from. A Stream whose open
    /// failed is still one: the owner picks another without losing their place
    /// (ADR-0044 §3). A stopped or ended Stream is not.
    fn switching(&self) -> Result<(), ActionError> {
        let playback = self.state.playback();
        if playback.is_live() || playback.has_failed() {
            return Ok(());
        }

        Err(ActionError::NothingPlaying {
            control: Control::SwitchStream,
        })
    }

    /// The track a control names, or the refusal that the Stream has none.
    ///
    /// Decided against the Host's own record of the Stream — what the Player
    /// last reported — and before the Player hears of it, so a client that names
    /// a track that is not there is told rather than obeyed.
    fn known_track(
        &self,
        control: Control,
        kind: TrackKind,
        id: TrackId,
    ) -> Result<(), ActionError> {
        if self.state.playback().knows_track(kind, id) {
            Ok(())
        } else {
            Err(ActionError::UnknownTrack {
                control,
                id: id.get(),
            })
        }
    }

    /// Refuse a control the Player does not have, before it hears of it.
    fn honoured(&self, control: PlayerControl) -> Result<(), ActionError> {
        if self.lacks.contains(&control) {
            return Err(ActionError::MissingControl { control });
        }

        Ok(())
    }

    /// Tell the Player one thing, in the words a client reads where it refuses.
    fn told(&self, telling: Telling) -> Result<(), ActionError> {
        if let Some(control) = telling.control() {
            self.honoured(control)?;
        }
        self.player
            .tell(telling)
            .map_err(|error| ActionError::Playback {
                detail: error.to_string(),
            })
    }

    /// Tell the Player how much of the picture's bottom is covered, when that
    /// changed. The Host's own note and nothing more: not published, not stored
    /// (#432).
    fn cover_picture(&mut self, bottom: f64) {
        if bottom == self.picture_covered {
            return;
        }
        match self.player.tell(Telling::PictureCovered { bottom }) {
            Ok(()) => self.picture_covered = bottom,
            // A subtitle left where it was is not worth an alert.
            Err(error) => tracing::warn!(%error, "the Player did not move its subtitles"),
        }
    }

    /// Arm the previewer for a Stream that is opening, and leave the ceiling
    /// undecided until the Player's first report says what the Stream costs.
    ///
    /// Arming is free — the worker connects on the first still, not here — and
    /// the URL is held by the previewer and nowhere else (ADR-0028).
    fn arm_preview(&mut self, url: &StreamUrl) {
        // A Player with no Seek preview has no second connection opened for it.
        if self.lacks.contains(&PlayerControl::SeekPreview) {
            self.disarm_preview();
            return;
        }
        self.previewer.arm(url);
        self.preview_gate = PreviewCeiling::Waiting;
        self.preview_since = Some(self.clock.now_millis());
    }

    /// Let the Stream's URL go, and with it any second connection a still was
    /// being taken from. Nothing is armed afterwards, so nothing may be previewed.
    fn disarm_preview(&mut self) {
        self.previewer.disarm();
        self.preview_gate = PreviewCeiling::Refused;
        self.preview_since = None;
    }

    /// Let the torrent being served go, where the Stream is one: the engine stops
    /// fetching and uploading and deletes what it kept (ADR-0042 §2).
    fn let_go_held_torrent(&mut self) {
        self.engine_failure = None;
        if let Some(info_hash) = self.held_torrent.take() {
            self.let_go(&info_hash);
        }
        self.forget_torrent_readings();
    }

    fn let_go(&self, info_hash: &InfoHash) {
        self.claims.let_go(&*self.torrent_engine, info_hash);
    }

    /// Let the torrent being opened go after the Player reported `Idle` (a failed
    /// open): drops the torrent from disk and clears held-torrent state while
    /// preserving `engine_failure` so subsequent ticks of the same failed open
    /// keep the engine's `NoFile` sentence.
    fn let_go_failed_open_torrent(&mut self) {
        if let Some(info_hash) = self.held_torrent.take() {
            self.let_go(&info_hash);
        }
        self.forget_torrent_readings();
        self.idle.clear();
        self.released = false;
    }

    /// Whether `info_hash` is the torrent held right now, or the torrent whose
    /// open just failed (`Idle` with a failure). Letting go on a failed open
    /// drops `held_torrent` immediately, while a late `Failed { NoFile }` report
    /// (and later ticks keeping that sentence) still belongs to that failed open.
    fn matches_torrent_for_no_file(&self, info_hash: &InfoHash) -> bool {
        if self.held_torrent.as_ref() == Some(info_hash) {
            return true;
        }
        self.state.playback().state() == PlaybackState::Idle
            && self.state.playback().failure().is_some()
            && self
                .state
                .playback()
                .chosen()
                .and_then(ChosenStream::info_hash)
                == Some(info_hash)
    }

    /// Feed the Host's idle measure the state the Stream is in now, at the
    /// Host's own clock. Called wherever the state can have changed, so the
    /// measure begins at the moment a Stream was paused or ended and not at the
    /// next tick after it (ADR-0042 §3).
    fn note_idle(&mut self) {
        let held = self.held_torrent.is_some();
        self.idle
            .note(self.state.playback().state(), held, self.clock.now_millis());
    }

    /// Let the held torrent go for being idle, and keep the Stream where it is:
    /// still Now playing, in the state it was left in. Clears any stale Torrent
    /// status from the Snapshot and publishes if one was present (ADR-0042 §3).
    fn release_idle_torrent(&mut self) -> Option<Snapshot> {
        self.let_go_held_torrent();
        self.idle.clear();
        self.released = true;
        self.recovering = false;
        let cleared = self.state.clear_torrent_status();
        tracing::info!("an idle torrent was let go; its Stream stays as Now playing");
        if cleared {
            self.revision += 1;
            return Some(self.snapshot());
        }
        None
    }

    /// A chapter jump: a seek to where the chapter starts, told to the Player. A
    /// released torrent with a chapter to land on is reopened there instead (see
    /// `play`); with none, there is nothing to tell.
    fn chapter_jump(&mut self, step: ChapterStep) -> Result<Resolved, ActionError> {
        self.playing(Control::Chapter)?;
        if !self.released {
            self.told(Telling::Chapter(step))?;
        }
        Ok(Resolved::Change(Change::Chapter(step)))
    }

    /// A track the owner picked: told to the Player and recorded.
    fn picked(&mut self, pick: Change, telling: Telling) -> Result<Resolved, ActionError> {
        self.told(telling)?;
        Ok(Resolved::Change(pick))
    }

    /// Drop what the Host holds of a torrent's Torrent status: a reading kept
    /// back, and when the last one went out. What the Snapshot says goes with the
    /// Stream, and the next torrent's first reading must not wait on this one's.
    fn forget_torrent_readings(&mut self) {
        self.torrent_reading = None;
        self.torrent_status_at = None;
        self.give_up.clear();
    }

    /// Take what the engine has reported since the last tick. Two things come
    /// back: the sentence the Stream must end with when the torrent held could
    /// not be kept on disk (ADR-0042 §3), and whether a Torrent status reached
    /// the Snapshot, which is then news for this tick.
    ///
    /// A `Chosen` report is logged and goes nowhere else. A `Failed { NoFile }`
    /// for the torrent held is kept, for [`Self::prefer_the_engines_failure`];
    /// the other reports are for later handling in this same drain. A `Status`
    /// of the torrent being held is kept as the newest reading, and published by
    /// [`Self::publish_torrent_reading`]; one of any other torrent is not about
    /// this Stream.
    fn drain_torrent_reports(&mut self) -> EngineReports {
        let mut ending = None;
        let mut exited = false;
        for report in self.torrent_engine.reports() {
            match report {
                TorrentReport::Chosen {
                    info_hash,
                    file_idx,
                    name,
                } => tracing::info!(%info_hash, file_idx, name, "the torrent engine chose a file"),
                TorrentReport::Status {
                    info_hash,
                    phase,
                    peers,
                    rate,
                } => {
                    if self.held_torrent.as_ref() == Some(&info_hash) {
                        // Every reading counts for the give-up, whether or not
                        // the second's throttle lets it reach the Snapshot.
                        self.give_up.note(phase, peers, self.clock.now_millis());
                        self.torrent_reading = Some(TorrentStatus { phase, peers, rate });
                    }
                }
                TorrentReport::Failed {
                    info_hash,
                    kind: FailureKind::Storage,
                    sentence,
                } if self.held_torrent.as_ref() == Some(&info_hash) => {
                    tracing::warn!(%info_hash, sentence, "the torrent could not be kept on disk");
                    ending.get_or_insert_with(|| storage_sentence(&sentence));
                }
                TorrentReport::Failed {
                    info_hash,
                    kind: FailureKind::NoFile,
                    sentence,
                } if self.matches_torrent_for_no_file(&info_hash) => {
                    self.engine_failure = Some((info_hash, sentence));
                }
                TorrentReport::Exited => exited = true,
                TorrentReport::Failed { .. } => {}
            }
        }
        if ending.is_some() {
            // The Stream is about to end; a reading of it is not news.
            return EngineReports {
                ending,
                status_moved: false,
                exited,
            };
        }
        EngineReports {
            ending,
            status_moved: self.publish_torrent_reading(),
            exited,
        }
    }

    /// Let the newest kept reading into the Snapshot, once a second has passed
    /// since the last one did. A reading equal to the one held is not news, and
    /// does not start the second over.
    fn publish_torrent_reading(&mut self) -> bool {
        let Some(reading) = self.torrent_reading else {
            return false;
        };
        let now = self.clock.now_millis();
        if self
            .torrent_status_at
            .is_some_and(|at| now.saturating_sub(at) < TORRENT_STATUS_EVERY_MS)
        {
            return false;
        }
        self.torrent_reading = None;
        if self.state.set_torrent_status(reading) {
            self.torrent_status_at = Some(now);
            return true;
        }
        false
    }

    /// Whether the Host gives up now on the torrent it holds: the Stream is still
    /// opening, and the engine has shown no sign of anyone sharing it for 60 s.
    ///
    /// A report that the Stream is already past opening ends the measure for
    /// good — it is the one case where the clock and the Player disagree, and the
    /// Player is right — and a Player that failed the open has its own failure to
    /// publish, which the engine's words may still replace.
    fn giving_up_on_opening(&mut self, observation: &Observation) -> bool {
        let past_opening = matches!(
            observation.state,
            PlaybackState::Playing | PlaybackState::Paused | PlaybackState::Ended
        );
        if past_opening || self.state.playback().state() != PlaybackState::Opening {
            self.give_up.clear();
            return false;
        }
        observation.failure.is_none() && self.give_up.due(self.clock.now_millis())
    }

    /// End the Stream at once, for `sentence`: the Player is stopped, the
    /// torrent let go, Watch progress written where the Stream got to, and the
    /// failure published beside an `idle` state. Nothing is restarted. A torrent
    /// that cannot be kept on disk ends this way — a full disk does not fix
    /// itself — and so does an engine that stopped twice (ADR-0042 §3, §5).
    fn end_with_failure(&mut self, sentence: String) -> Snapshot {
        self.cover_picture(0.0);
        // The Player may already have lost the Stream; either way it is over.
        let _ = self.player.stop();
        self.disarm_preview();
        self.let_go_held_torrent();
        self.autoplay = None;
        self.drop_read();
        self.advancing = None;
        self.recovering = false;
        self.stream += 1;

        let leaving = self
            .playing_title()
            .map(|title| (title.r#type().to_owned(), title.id().to_owned()));
        let now = self.clock.now_millis();
        if let Some(entry) = self.state.refresh_watch(now, true) {
            let _ = self.store.write_watch_progress(&entry);
        }
        self.state.end_playback_with_failure(sentence);
        if let Some((r#type, title)) = leaving {
            self.queue_push(&r#type, &title);
        }

        // The Stream is gone and so is its torrent: the idle measure must not
        // carry the Paused or Ended that preceded it into whatever plays next.
        self.note_idle();
        self.revision += 1;
        self.snapshot()
    }

    /// Put the engine's sentence where the Player reports a failed open of the
    /// torrent held. The engine answered the Player with a `404`, so the Player's
    /// words are about a refusal and the engine's say why (ADR-0042 §4). A
    /// report with no failure is left alone, and so is a failure of some other
    /// Stream.
    fn prefer_the_engines_failure(&self, observation: &mut Observation) {
        let Some((info_hash, sentence)) = &self.engine_failure else {
            return;
        };
        if observation.failure.is_some() && self.matches_torrent_for_no_file(info_hash) {
            observation.failure = Some(sentence.clone());
        }
    }

    /// Tell the Player to open a served Stream at `start`, arm the Seek preview
    /// for its URL, and return the [`Change::Play`] every client is told. The
    /// finding and the serving came before, outside the change lock (ADR-0052).
    fn open_stream(
        &mut self,
        chosen: Box<ChosenStream>,
        url: StreamUrl,
        served: Option<InfoHash>,
        title: Option<TitleStub>,
        start: Option<f64>,
    ) -> Result<Change, ActionError> {
        // A new play replacing a loaded Stream (Opening, Playing, Paused, or
        // Ended) owes the account the Title it is leaving before `Change::Play`
        // moves Watch progress onto the next Video (#315). A failed open that
        // left playback `Idle` never loaded and pushes nothing.
        let leaving = (self.state.playback().is_live() || self.state.playback().has_ended())
            .then(|| self.playing_title())
            .flatten()
            .map(|title| (title.r#type().to_owned(), title.id().to_owned()));

        // A torrent is served before the Player is told to open: what the Player
        // is handed is the loopback URL the engine answered with, never the
        // infoHash (ADR-0042 §2).
        if let Err(error) = self.player.open(&url, start) {
            // A torrent served for a Stream that never opened is nobody's, unless
            // it is the one already held for the Stream that is still playing.
            if let Some(info_hash) = &served {
                if self.held_torrent.as_ref() != Some(info_hash) {
                    self.let_go(info_hash);
                }
            }
            return Err(ActionError::Playback {
                detail: error.to_string(),
            });
        }
        if served.is_some() {
            // A torrent's pieces arrive in the order the engine wants them, so a
            // second reader taking stills would fight playback for them: never
            // armed, and anything armed for the Stream it replaces is let go.
            self.disarm_preview();
            tracing::info!("the Seek preview is not armed for a torrent");
        } else {
            // Armed at the same moment the Stream opens, and cheap: the worker
            // does not connect until the first still is asked for (ADR-0028).
            self.arm_preview(&url);
        }
        // The torrent that was held goes once the Stream that replaces it has
        // opened, unless the replacement is the same torrent: a season pack is
        // one torrent across its episodes.
        self.engine_failure = None;
        self.engine_restarted = false;
        self.opens += 1;
        let previous = std::mem::replace(&mut self.held_torrent, served);
        self.forget_torrent_readings();
        if self.held_torrent.is_some() {
            // The 60 s the torrent has to show it is shared run from here, where
            // it was served (ADR-0042 §5).
            self.give_up.begin(self.clock.now_millis());
        }
        if let Some(previous) = previous {
            if self.held_torrent.as_ref() != Some(&previous) {
                self.let_go(&previous);
            }
        }
        // The Player keeps the position of its subtitles from one file to the
        // next, so the Stream now open starts uncovered (#432).
        self.cover_picture(0.0);
        // Whatever Stream this replaces, a torrent let go for being idle was the
        // last of it: the one now open is served, or direct, and not released.
        self.released = false;
        self.recovering = false;
        if let Some((r#type, title)) = leaving {
            self.queue_push(&r#type, &title);
        }
        Ok(Change::Play {
            chosen,
            title: title.map(Box::new),
            start,
            switched: false,
        })
    }

    /// The Title's card as the row holds it now, or why it has none.
    fn card(&self, title: &TitleRef) -> Result<ContinueEntry, ActionError> {
        let titles = self.shared.titles();
        crate::progress::continue_watching(self.state.watch(), titles.cached())
            .into_iter()
            .find(|entry| crate::progress::names(&entry.title, &title.r#type, &title.id))
            .ok_or_else(|| not_on_the_row(title))
    }

    /// The Title's Up next and the finished Video whose Stream it continues, or
    /// why the Title has no Up next to play.
    ///
    /// Which Video is the Up next is the Host's own Continue watching decision
    /// (#274): the newest Watch progress entry of the Title, moved on to the
    /// Video after it once it is finished. The entry named by the Action is
    /// matched by type and id, the identity the row groups by.
    fn up_next(&self, title: &TitleRef) -> Result<(ContinueEntry, WatchProgress), ActionError> {
        let cards = {
            let titles = self.shared.titles();
            crate::progress::continue_watching(self.state.watch(), titles.cached())
        };

        let entry = cards
            .into_iter()
            .find(|entry| crate::progress::names(&entry.title, &title.r#type, &title.id))
            .ok_or_else(|| ActionError::NoUpNext {
                detail: format!("{title} is not on Continue watching, so it has no Up next"),
            })?;
        if !entry.up_next {
            return Err(ActionError::NoUpNext {
                detail: format!("{title} has no Up next: its card is not one"),
            });
        }

        // The Video before the Up next is the Title's newest entry: the card an
        // Up next was moved on from. Its Stream's Addon and release are what the
        // play continues.
        let up_next_id = entry.video.id.clone();
        let previous = self
            .state
            .watch()
            .iter()
            .filter(|held| crate::progress::names(&held.title, &title.r#type, &title.id))
            .max_by_key(|held| held.updated_at)
            .cloned()
            .filter(|held| held.watched && held.video.id != up_next_id)
            .ok_or_else(|| ActionError::NoUpNext {
                detail: format!("{title} has no finished Video to continue"),
            })?;

        Ok((entry, previous))
    }

    /// The Title of the Video playing, as the Host was told it — which is also
    /// the neighbouring episode's Title. `None` for a Stream the Host was never
    /// told a Title of, which is played and not recorded.
    fn playing_title(&self) -> Option<TitleStub> {
        let video = self.state.playback().chosen()?.now_playing.video.clone();
        self.state
            .watch_for(&video)
            .map(|entry| entry.title.clone())
    }

    /// One configured Addon, or the refusal that names it.
    fn addon(&self, id: &AddonId) -> Result<Addon, ActionError> {
        self.state
            .addon(id)
            .cloned()
            .ok_or_else(|| ActionError::UnknownAddon {
                id: id.as_str().to_owned(),
            })
    }
}

/// What the Host told the Player on a Stream's first report of its Tracks: where
/// each field is set, the Host moved that selection, and the Snapshot says so.
#[derive(Debug, Default)]
struct InitialChoice {
    /// The soundtrack the Host selected, where it was not the Player's.
    audio: Option<TrackId>,
    /// The subtitle the Host selected, where it was not the Player's.
    subtitle: Option<SubtitleChoice>,
}

/// An Action with everything it needed already resolved.
enum Resolved {
    Change(Change),
    /// A change that also answers the client that asked. Pairing is the only one:
    /// a token goes to the device that redeemed the code, while the device it
    /// belongs to is state every client is told of.
    Changed {
        change: Change,
        answer: Answer,
    },
    /// A fire-and-forget Action that neither changes state nor answers anybody:
    /// the look hint only queues the read-ahead of the Title a card named
    /// (ADR-0038 §3, #278).
    Silent,
}

fn not_on_the_row(title: &TitleRef) -> ActionError {
    ActionError::NotOnContinueWatching {
        detail: format!("{title} is not on Continue watching"),
    }
}

/// A candidate for the next episode, judged: the Stream to play, or nothing
/// when this Host cannot open it — an `infoHash`, or a URL it will not open.
fn playable(video: &VideoRef, addon: &AddonId, stream: &Stream) -> Option<ChosenStream> {
    ChosenStream::parse(video.clone(), addon.clone(), stream).ok()
}

/// The Title id an episode's Video id carries, or why this Host will not take
/// it for an episode.
///
/// The one reading of the protocol's episode-id shape is [`meta::episode_of`],
/// which a Continue watching card goes through too, so the two cannot disagree
/// about what an episode is. The season and the episode numbers are deliberately
/// not returned: the neighbouring Video comes from the source's own list, walked
/// in the Host's series order — the path this is asked for, a TMDB-keyed Video
/// stepping through TMDB's list instead — and inventing an id by arithmetic is
/// exactly what ADR-0014 forbids.
fn episode_title(step: EpisodeStep, video: &VideoRef) -> Result<String, ActionError> {
    meta::episode_of(&video.id)
        .map(|(title, _, _)| title.to_owned())
        .ok_or_else(|| {
            step.refusal(format!(
                "{video} is playing, and it is not an episode of a series"
            ))
        })
}

/// Which way a step from the Video playing goes: to the one after it in its
/// Title's order, or the one before (ADR-0014, ADR-0021, ADR-0039).
///
/// The two directions are one rule read the other way, so the refusal they name
/// and the Video they take from the Host's series order are decided here once
/// rather than copied per direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EpisodeStep {
    Next,
    Previous,
}

impl EpisodeStep {
    /// The Video standing beside `id` in the Host's series order, in this
    /// direction — `None` at either end of the run, and never across the line
    /// between the numbered seasons and the specials (ADR-0039 §2).
    fn neighbour<'a>(self, videos: &'a [Video], id: &str) -> Option<&'a Video> {
        match self {
            Self::Next => meta::next_video(videos, id),
            Self::Previous => meta::previous_video(videos, id),
        }
    }

    /// The one word a refusal's sentence uses for this direction.
    fn side(self) -> &'static str {
        match self {
            Self::Next => "after",
            Self::Previous => "before",
        }
    }

    /// The control a refusal with nothing playing names.
    fn control(self) -> Control {
        match self {
            Self::Next => Control::NextEpisode,
            Self::Previous => Control::PreviousEpisode,
        }
    }

    /// The refusal this direction reports: `no_next_episode`, or its twin.
    fn refusal(self, detail: String) -> ActionError {
        match self {
            Self::Next => ActionError::NoNextEpisode { detail },
            Self::Previous => ActionError::NoPreviousEpisode { detail },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FixtureClock;
    use crate::fetcher::FixtureFetcher;
    use crate::playback::{FixturePlayer, PlaybackError};
    use crate::preview::FixturePreviewer;
    use crate::provider::FixtureProvider;
    use crate::secret::{InMemorySecretStore, SecretBackend};
    use crate::store::InMemoryStore;
    use crate::stream::Playback;
    use crate::torrent::{FixtureTorrentEngine, InfoHash, ServeHints, ServeRequest};

    const SERIES: &str = "https://series.example.org/manifest.json";
    const SERIES_ID: &str = "org.example.series";
    const META_URL: &str = "https://series.example.org/meta/series/tt0903747.json";
    const SERIES_META: &str = include_str!("../tests/fixtures/cinemeta-meta-series.json");

    const TMDB_KEY: &str = "0123456789abcdef0123456789abcdef";
    const TMDB_TV_1396: &str = concat!(
        "https://api.themoviedb.org/3/tv/1396?append_to_response=images,",
        "season/0,season/1,season/2,season/3,season/4,season/5,season/6,season/7,",
        "season/8,season/9,season/10,season/11,season/12,season/13,season/14,season/15,",
        "season/16,season/17,season/18",
        "&include_image_language=en,null",
        "&api_key=0123456789abcdef0123456789abcdef",
    );
    const TMDB_TV_DETAILS_APPENDED: &str =
        include_str!("../tests/fixtures/tmdb-tv-details-appended.json");

    fn action(body: serde_json::Value) -> Action {
        let envelope = serde_json::json!({
            "version": crate::ACTION_VERSION,
            "action": body,
        });
        Action::parse(&envelope.to_string()).expect("a test Action parses")
    }

    fn manifest(id: &str, resources: &str) -> String {
        format!(
            r#"{{"id":"{id}","name":"{id}","version":"1.0.0",
                 "resources":[{resources}],"types":["movie","series"],"catalogs":[]}}"#
        )
    }

    fn direct_candidate(name: &str, url: &str, binge_group: Option<&str>) -> Stream {
        Stream {
            name: Some(name.to_owned()),
            description: None,
            playback: Playback::Direct {
                url: url.to_owned(),
            },
            filename: None,
            binge_group: binge_group.map(str::to_owned),
            video_size: None,
        }
    }

    fn torrent_candidate(name: &str, info_hash: &str, binge_group: Option<&str>) -> Stream {
        Stream {
            name: Some(name.to_owned()),
            description: None,
            playback: Playback::Torrent {
                info_hash: InfoHash::parse(info_hash).expect("a valid infoHash"),
                file_idx: None,
                sources: Vec::new(),
            },
            filename: None,
            binge_group: binge_group.map(str::to_owned),
            video_size: None,
        }
    }

    fn host_with(
        fetcher: FixtureFetcher,
        provider: Arc<FixtureProvider>,
        player: Arc<FixturePlayer>,
        previewer: Arc<FixturePreviewer>,
    ) -> Host {
        Host::new(
            Arc::new(InMemoryStore::new()),
            Arc::new(fetcher),
            Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
            provider,
            player,
            Arc::new(FixtureClock::new()),
        )
        .expect("a Host over a store starts")
        .with_previewer(previewer)
    }

    #[test]
    fn neighbour_video_returns_full_video_for_an_addon_listed_series() {
        let fetcher = FixtureFetcher::new()
            .serving(SERIES, manifest(SERIES_ID, r#""meta","stream""#))
            .serving(META_URL, SERIES_META);
        let mut host = host_with(
            fetcher,
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixturePreviewer::new()),
        );
        host.dispatch(action(serde_json::json!({
            "type": "add_addon",
            "url": SERIES,
        })))
        .expect("configuring the Addon works");

        let s1e1 = VideoRef::parse("series", "tt0903747:1:1").unwrap();
        let next = host
            .view()
            .neighbour_video(EpisodeStep::Next, &s1e1)
            .expect("S1E1 has a next Video in the Addon's meta");
        assert_eq!(
            next,
            Video {
                id: "tt0903747:1:2".to_owned(),
                name: Some("Cat's in the Bag...".to_owned()),
                season: Some(1),
                episode: Some(2),
                thumbnail: Some("https://episodes.metahub.space/tt0903747/1/2/w780.jpg".to_owned()),
                air_date: Some("2008-01-28".to_owned()),
                description: Some(
                    "Walt and Jesse attempt to tie up loose ends. The desperate situation gets more complicated with the flip of a coin. Walt's wife, Skyler, becomes suspicious of Walt's strange behavior."
                        .to_owned()
                ),
            }
        );

        let prev = host
            .view()
            .neighbour_video(
                EpisodeStep::Previous,
                &VideoRef::parse("series", &next.id).unwrap(),
            )
            .expect("S1E2 has a previous Video in the Addon's meta");
        assert_eq!(
            prev,
            Video {
                id: "tt0903747:1:1".to_owned(),
                name: Some("Pilot".to_owned()),
                season: Some(1),
                episode: Some(1),
                thumbnail: Some("https://episodes.metahub.space/tt0903747/1/1/w780.jpg".to_owned()),
                air_date: Some("2008-01-21".to_owned()),
                description: Some(
                    "When an unassuming high school chemistry teacher discovers he has a rare form of lung cancer, he decides to team up with a former student and create a top of the line crystal meth in a used RV, to provide for his family once he is gone."
                        .to_owned()
                ),
            }
        );

        let finale = VideoRef::parse("series", "tt0903747:1:3").unwrap();
        let s2e1 = host
            .view()
            .neighbour_video(EpisodeStep::Next, &finale)
            .expect("season finale steps into the next season");
        assert_eq!(s2e1.id, "tt0903747:2:1");
        assert_eq!(s2e1.name.as_deref(), Some("Seven Thirty-Seven"));
        assert_eq!(
            s2e1.thumbnail.as_deref(),
            Some("https://episodes.metahub.space/tt0903747/2/1/w780.jpg")
        );
        assert_eq!(s2e1.air_date.as_deref(), Some("2009-03-09"));

        let last_numbered = VideoRef::parse("series", "tt0903747:2:1").unwrap();
        assert!(
            matches!(
                host.view()
                    .neighbour_video(EpisodeStep::Next, &last_numbered),
                Err(ActionError::NoNextEpisode { .. })
            ),
            "ADR-0039: numbered seasons never step into the specials"
        );
    }

    #[test]
    fn neighbour_video_returns_full_video_for_a_tmdb_first_series() {
        let fetcher = FixtureFetcher::new().serving(TMDB_TV_1396, TMDB_TV_DETAILS_APPENDED);
        let mut host = host_with(
            fetcher,
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixturePreviewer::new()),
        );
        host.dispatch(action(serde_json::json!({
            "type": "set_tmdb_key",
            "key": TMDB_KEY,
        })))
        .expect("entering a TMDB key works");

        let s1e1 = VideoRef::parse("series", "tmdb:1396:1:1").unwrap();
        let next = host
            .view()
            .neighbour_video(EpisodeStep::Next, &s1e1)
            .expect("S1E1 has a next Video in TMDB's list");
        assert_eq!(
            next,
            Video {
                id: "tmdb:1396:1:2".to_owned(),
                name: Some("Cat's in the Bag...".to_owned()),
                season: Some(1),
                episode: Some(2),
                thumbnail: Some(format!("{}/still-1396-1-2.jpg", tmdb::STILL_ROOT)),
                air_date: Some("2008-01-27".to_owned()),
                description: Some("The aftermath of the first cook.".to_owned()),
            }
        );

        let prev = host
            .view()
            .neighbour_video(
                EpisodeStep::Previous,
                &VideoRef::parse("series", &next.id).unwrap(),
            )
            .expect("S1E2 has a previous Video in TMDB's list");
        assert_eq!(
            prev,
            Video {
                id: "tmdb:1396:1:1".to_owned(),
                name: Some("Pilot".to_owned()),
                season: Some(1),
                episode: Some(1),
                thumbnail: Some(format!("{}/still-1396-1-1.jpg", tmdb::STILL_ROOT)),
                air_date: Some("2008-01-20".to_owned()),
                description: Some("A chemistry teacher gets a diagnosis.".to_owned()),
            }
        );

        let finale = VideoRef::parse("series", "tmdb:1396:1:3").unwrap();
        let s2e1 = host
            .view()
            .neighbour_video(EpisodeStep::Next, &finale)
            .expect("TMDB season finale steps into season 2");
        assert_eq!(s2e1.id, "tmdb:1396:2:1");
        assert_eq!(s2e1.name.as_deref(), Some("Seven Thirty-Seven"));
        assert_eq!(
            s2e1.thumbnail.as_deref(),
            Some(format!("{}/still-1396-2-1.jpg", tmdb::STILL_ROOT).as_str())
        );
        assert_eq!(s2e1.air_date.as_deref(), Some("2009-03-08"));

        let last_numbered = VideoRef::parse("series", "tmdb:1396:2:1").unwrap();
        assert!(
            matches!(
                host.view()
                    .neighbour_video(EpisodeStep::Next, &last_numbered),
                Err(ActionError::NoNextEpisode { .. })
            ),
            "ADR-0039: TMDB numbered seasons never step into the specials"
        );
    }

    #[test]
    fn tmdb_neighbour_video_asks_tmdb_at_end_of_stale_cache_and_keeps_cached_end_on_failure() {
        let stale_cached = CachedTitle {
            title: Title {
                addon: None,
                id: "tmdb:1396".to_owned(),
                key: TitleKey::Tmdb { id: 1396 },
                r#type: "series".to_owned(),
                name: "Breaking Bad".to_owned(),
                poster: None,
                background: None,
                logo: None,
                description: None,
                release_info: None,
                runtime: None,
                imdb_rating: None,
                genres: Vec::new(),
                videos: vec![Video {
                    id: "tmdb:1396:1:1".to_owned(),
                    name: Some("Pilot".to_owned()),
                    season: Some(1),
                    episode: Some(1),
                    thumbnail: None,
                    air_date: None,
                    description: None,
                }],
                ratings: Vec::new(),
                certification: None,
                tagline: None,
                cast: Vec::new(),
                directors: Vec::new(),
                writers: Vec::new(),
            },
            read_at: 0,
            source: crate::TitleSource::Tmdb,
            status: None,
            next_episode: None,
        };

        // 1. At the end of the cached list, TMDB answers with a new episode.
        let store = Arc::new(InMemoryStore::new().holding_titles(vec![stale_cached.clone()]));
        let fetcher =
            Arc::new(FixtureFetcher::new().serving(TMDB_TV_1396, TMDB_TV_DETAILS_APPENDED));
        let mut host = Host::new(
            store,
            fetcher.clone(),
            Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixtureClock::new()),
        )
        .expect("host starts");
        host.dispatch(action(serde_json::json!({
            "type": "set_tmdb_key",
            "key": TMDB_KEY,
        })))
        .expect("key sets");
        let s1e1 = VideoRef::parse("series", "tmdb:1396:1:1").unwrap();
        let next = host
            .view()
            .neighbour_video(EpisodeStep::Next, &s1e1)
            .expect("asks TMDB at end of stale cache and finds S1E2");
        assert_eq!(next.id, "tmdb:1396:1:2");
        assert!(fetcher.asked().contains(&TMDB_TV_1396.to_owned()));

        // 2. At the end of the cached list, TMDB does not answer: cached answer (`None`) stands.
        let store_down = Arc::new(InMemoryStore::new().holding_titles(vec![stale_cached]));
        let fetcher_down = Arc::new(
            FixtureFetcher::new().failing(TMDB_TV_1396, crate::FetchError::Status { status: 503 }),
        );
        let mut host_down = Host::new(
            store_down,
            fetcher_down.clone(),
            Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring)),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixtureClock::new()),
        )
        .expect("host starts");
        host_down
            .dispatch(action(serde_json::json!({
                "type": "set_tmdb_key",
                "key": TMDB_KEY,
            })))
            .expect("key sets");
        assert!(
            matches!(
                host_down.view().neighbour_video(EpisodeStep::Next, &s1e1),
                Err(ActionError::NoNextEpisode { .. })
            ),
            "when TMDB cannot answer, the cached end stands"
        );
        assert!(fetcher_down.asked().contains(&TMDB_TV_1396.to_owned()));
    }

    #[test]
    fn stream_by_continuity_prefers_same_binge_group_else_first_playable() {
        let grouped_first = "https://stream.example.org/grouped-other.mkv";
        let same_group = "https://stream.example.org/same-group.mkv";
        let ungrouped = "https://stream.example.org/ungrouped.mkv";
        let torrent_hash = "61065ea115b7cc3e8db9fb5ab1f6f327f08bd1c9";

        let fetcher =
            FixtureFetcher::new().serving(SERIES, manifest(SERIES_ID, r#""meta","stream""#));
        let provider = Arc::new(FixtureProvider::new().offering(
            SERIES_ID,
            vec![
                torrent_candidate("torrent", torrent_hash, Some("gone-group")),
                direct_candidate("720p", grouped_first, Some("other-group")),
                direct_candidate("1080p", same_group, Some("the-release")),
                direct_candidate("fallback", ungrouped, None),
            ],
        ));
        let mut host = host_with(
            fetcher,
            provider,
            Arc::new(FixturePlayer::new()),
            Arc::new(FixturePreviewer::new()),
        );
        host.dispatch(action(serde_json::json!({
            "type": "add_addon",
            "url": SERIES,
        })))
        .expect("configuring the Addon works");

        let addon = AddonId::parse(SERIES_ID).unwrap();
        let target = VideoRef::parse("series", "tt0903747:1:2").unwrap();

        let matched = host
            .view()
            .stream_by_continuity(&addon, Some("the-release"), &target)
            .expect("matching bingeGroup is picked");
        assert_eq!(matched.url().unwrap().as_str(), same_group);

        let fallback = host
            .view()
            .stream_by_continuity(&addon, Some("gone-group"), &target)
            .expect("a gone bingeGroup falls back to the first playable candidate");
        assert_eq!(
            fallback.info_hash(),
            Some(&InfoHash::parse(torrent_hash).unwrap()),
            "a torrent is playable, so the Addon's first candidate is the fallback"
        );

        let no_group = host
            .view()
            .stream_by_continuity(&addon, None, &target)
            .expect("missing bingeGroup takes the Addon's first playable candidate");
        assert_eq!(no_group.info_hash(), fallback.info_hash());

        let unknown_addon = AddonId::parse("org.example.missing").unwrap();
        let continued = host
            .view()
            .stream_by_continuity(&unknown_addon, Some("the-release"), &target)
            .expect("an Addon that is gone is not continued from: the first enabled one plays");
        assert_eq!(
            continued.info_hash(),
            fallback.info_hash(),
            "the first enabled Addon's first playable candidate is not binge-group matched"
        );
    }

    #[test]
    fn open_stream_opens_the_player_arms_preview_and_resolves_play() {
        let player = Arc::new(FixturePlayer::new());
        let previewer = Arc::new(FixturePreviewer::new());
        let mut host = host_with(
            FixtureFetcher::new(),
            Arc::new(FixtureProvider::new()),
            player.clone(),
            previewer.clone(),
        );

        let video = VideoRef::parse("series", "tt0903747:1:2").unwrap();
        let addon = AddonId::parse(SERIES_ID).unwrap();
        let stream = direct_candidate(
            "1080p",
            "https://stream.example.org/v/tt0903747-1-2.mkv",
            Some("the-release"),
        );
        let chosen = ChosenStream::parse(video, addon.clone(), &stream).unwrap();
        let title = TitleStub::parse(&crate::progress::TitleCard {
            addon: Some(addon),
            id: "tt0903747".to_owned(),
            r#type: "series".to_owned(),
            name: "Breaking Bad".to_owned(),
            poster: None,
            background: None,
            logo: None,
        })
        .unwrap();

        let change = host
            .open_stream(
                Box::new(chosen.clone()),
                chosen.url().unwrap().clone(),
                None,
                Some(title.clone()),
                Some(42.5),
            )
            .expect("open_stream succeeds when the Player opens");

        assert_eq!(
            player.openings(),
            vec![(
                "https://stream.example.org/v/tt0903747-1-2.mkv".to_owned(),
                Some(42.5)
            )]
        );
        assert_eq!(
            previewer.armed().as_deref(),
            Some("https://stream.example.org/v/tt0903747-1-2.mkv")
        );
        assert!(matches!(
            change,
            Change::Play {
                chosen: played,
                title: Some(played_title),
                start: Some(s),
                switched: false,
            } if *played == chosen && *played_title == title && (s - 42.5).abs() < f64::EPSILON
        ));
    }

    fn torrent_request() -> ServeRequest {
        ServeRequest {
            info_hash: InfoHash::parse(&"a".repeat(40)).unwrap(),
            file_idx: None,
            sources: Vec::new(),
            hints: ServeHints::default(),
        }
    }

    #[test]
    fn a_host_that_is_never_given_a_torrent_engine_refuses_a_torrent_with_a_sentence() {
        let host = host_with(
            FixtureFetcher::new(),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixturePreviewer::new()),
        );

        let refused = host.torrent_engine.serve(&torrent_request());

        assert_eq!(
            refused.expect_err("refused").to_string(),
            "The torrent engine is not part of this build."
        );
    }

    #[test]
    fn a_host_carries_the_torrent_engine_it_is_given() {
        let engine = Arc::new(FixtureTorrentEngine::new());
        let host = host_with(
            FixtureFetcher::new(),
            Arc::new(FixtureProvider::new()),
            Arc::new(FixturePlayer::new()),
            Arc::new(FixturePreviewer::new()),
        )
        .with_torrent_engine(engine.clone());

        host.torrent_engine
            .serve(&torrent_request())
            .expect("the fixture serves");

        assert_eq!(engine.serves(), vec![torrent_request()]);
    }

    #[test]
    fn open_stream_leaves_preview_unarmed_when_player_refuses() {
        let player = Arc::new(FixturePlayer::new().refusing(PlaybackError::Open {
            detail: "no mpv".to_owned(),
        }));
        let previewer = Arc::new(FixturePreviewer::new());
        let mut host = host_with(
            FixtureFetcher::new(),
            Arc::new(FixtureProvider::new()),
            player,
            previewer.clone(),
        );

        let video = VideoRef::parse("movie", "tt0133093").unwrap();
        let addon = AddonId::parse(SERIES_ID).unwrap();
        let stream = direct_candidate("1080p", "https://stream.example.org/v/movie.mkv", None);
        let chosen = ChosenStream::parse(video, addon, &stream).unwrap();

        let url = chosen.url().unwrap().clone();
        let refused = host.open_stream(Box::new(chosen), url, None, None, None);
        assert!(matches!(refused, Err(ActionError::Playback { .. })));
        assert_eq!(previewer.armed(), None);
    }
}
