//! The one door, and the lock scope that makes a slow Addon a slow row rather
//! than a slow Host.
//!
//! Every client — the window and the wire — reaches the Host through one Action
//! surface (ADR-0002, ADR-0008). This is that surface's lock: a question clones a
//! [`crate::HostView`] under a short lock and resolves outside it, while a change
//! keeps the exclusive lock for the whole of its I/O — except opening a Stream,
//! whose finding and serving run between two short locks, the clock's asking
//! for Addon subtitles and episode lists, which does the same (ADR-0052), and
//! adding an Addon and signing in by password, whose answer is awaited between
//! two (ADR-0022). The
//! distinction is
//! [`ValidatedAction::is_question`](crate::ValidatedAction::is_question),
//! written down once in `host-core`; no client classifies (ADR-0022). The
//! read-only `live_check` run is not a client here: it composes the addon path
//! directly and never builds a `Host`.
//!
//! The Action's timing lines live here too, because this is the only place that
//! knows when an Action started and whether it was a question. They carry the
//! Action's stable kind — the spelling the wire already claimed — the Addon id
//! where the question names one, the duration and the outcome — never a payload,
//! a URL, a query or an error's detail. A fan-out adds one line per Addon ask
//! (ADR-0023); this one stays the Action's total.

use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::action::{Action, ActionError, ValidatedAction};
use crate::addon::AddonId;
use crate::background::{BackgroundQueue, RevisionSink};
use crate::device::{DeviceId, DeviceSummary, DeviceToken};
use crate::host::{account, addon_sync, library_write, Drained, Host, Planned};
use crate::log::millis;
use crate::owner_data::{DataFileError, Exported};
use crate::paired_devices::PairedDevices;
use crate::response::Response;
use crate::snapshot::{Serving, Snapshot};

/// A question slower than this is logged at `warn`: the owner is waiting on
/// somebody else's server, and the line is worth finding.
const SLOW_QUESTION: Duration = Duration::from_secs(2);

/// The sentence every lock failure carries: nothing in this Host panics while
/// holding the Host, so a poisoned mutex is a bug and not a state to recover.
const POISONED: &str = "nothing panics while holding the Host";

/// How long leaving waits for the pushes still owed to the account. An account
/// that answers takes a second or two; past this the window is long gone and the
/// process would only hold the port the next run needs. What is lost is the
/// account's copy: the position is in the store, and the Title's next pause
/// pushes it.
const EXIT_PUSH_WAIT: Duration = Duration::from_secs(15);

/// The Host behind one mutex, with the lock scope each kind of Action deserves.
///
/// A question never holds the lock across its fetch, and neither does a change:
/// what it asks an Addon, TMDB or Stremio is asked between two locks (ADR-0022,
/// ADR-0052), and account sync, which a change only queues, runs off it (#455).
/// The rest of a change is made under the lock. The
/// same door is used by the app shell's IPC bridge and the wire server's
/// `Surface` implementation, so there is one lock policy in the repository
/// rather than one per adapter.
pub struct HostDoor {
    host: Arc<Mutex<Host>>,
    /// Held across one push, so two never write the account out of order.
    pushing: Arc<Mutex<()>>,
    /// Held across one Addon sync, so two never write the account at once.
    keeping: Mutex<()>,
    /// The Host's own list, read without `host` (#458).
    paired: PairedDevices,
    /// The Host's queue, reached without `host`.
    background: Arc<Mutex<BackgroundQueue>>,
    /// What the Host's clock is opening, or reading, on its own.
    openings: Mutex<Vec<JoinHandle<()>>>,
}

impl HostDoor {
    /// Wrap a Host in the one lock every client reaches it through.
    pub fn new(host: Host) -> Self {
        Self {
            paired: host.paired_devices(),
            background: host.background_queue(),
            host: Arc::new(Mutex::new(host)),
            pushing: Arc::new(Mutex::new(())),
            keeping: Mutex::default(),
            openings: Mutex::default(),
        }
    }

    /// Take an Action: validate it, then resolve it as the question or the
    /// change its one classification says it is.
    pub fn dispatch(&self, action: Action) -> Result<Response, ActionError> {
        self.dispatch_asking(action, None)
    }

    /// The same, saying where an Answer that arrives after the Response goes.
    ///
    /// The window's bridge and the wire pass the client that asked — one window,
    /// or one device's socket — so a stale Title's background refresh can answer
    /// that client alone (ADR-0038 §2). The client is a [`RevisionSink`] and not
    /// a name `host-core` knows: the transport decides who it is.
    pub fn dispatch_asking(
        &self,
        action: Action,
        revisions: Option<Arc<dyn RevisionSink>>,
    ) -> Result<Response, ActionError> {
        let started = Instant::now();
        let claimed = action.spelling();

        let validated = match action.validate() {
            Ok(validated) => validated,
            Err(error) => {
                // A malformed Action never became a question or a change, so
                // there is no kind to carry but the spelling it claimed. The
                // refusal's own kind is safe; its detail is not logged.
                refused_log(claimed, started.elapsed(), error.kind());
                return Err(error);
            }
        };
        if validated.is_question() {
            // The Addon id is safe to name; the rest of the question is not.
            // Cloned because resolution consumes the Action and the line is
            // written after it, when the view has already answered.
            let addon = validated.question_addon().cloned();

            // The view is cloned and the lock released before the question
            // reaches the network. This is the whole decision: everything after
            // the closing brace runs without the change lock (ADR-0022).
            let view = {
                let host = self.host.lock().expect(POISONED);
                host.view()
            };

            let result = view.ask(validated, revisions.as_ref());
            question_log(
                claimed,
                addon.as_ref(),
                started.elapsed(),
                outcome(&result, "answered"),
            );
            match result {
                Ok(answered) => {
                    // A Title kept by the question can move a row every client
                    // draws — an open that read the list a card was waiting on.
                    // The Answer still goes only to the asker; the Snapshot is
                    // the row (#274, #277, ADR-0005).
                    let mut response = Response::answered(answered.answer);
                    if answered.moved {
                        response
                            .snapshots
                            .push(self.host.lock().expect(POISONED).cache_changed());
                    }
                    Ok(response)
                }
                Err(error) => Err(error),
            }
        } else {
            // A key being saved is asked of TMDB first, and that ask is a
            // question's: it is made on a cloned view with the lock released,
            // so only the keeping of the key is serialized (ADR-0022).
            if let ValidatedAction::SetTmdbKey(key) = &validated {
                let view = self.host.lock().expect(POISONED).view();
                if let Err(error) = view.check_tmdb_key(key) {
                    refused_log(claimed, started.elapsed(), error.kind());
                    return Err(error);
                }
            }
            // A change is serialized: two must not interleave into a state
            // neither client asked for, and none waits for a question, since no
            // question holds this lock. What `Planned` asks the network for is
            // asked between two locks, and only this caller waits for it
            // (ADR-0022, ADR-0052).
            let planned = self.host.lock().expect(POISONED).plan(validated);
            let result = planned.and_then(|planned| match planned {
                Planned::Done(response) => Ok(response),
                Planned::Resolve(job) => {
                    let resolved = job.resolve();
                    self.host.lock().expect(POISONED).finish(resolved)
                }
                Planned::Code(job) => {
                    let created = job.create();
                    self.host.lock().expect(POISONED).finish_code(created)
                }
                Planned::Library(job) => library_write::run(&*self.host, *job),
                Planned::AddonPreview(job) => {
                    let read = job.read();
                    Ok(self.host.lock().expect(POISONED).finish_addon_preview(read))
                }
                Planned::AddAddon(job) => {
                    let fetched = job.fetch();
                    self.host.lock().expect(POISONED).finish_add_addon(fetched)
                }
                Planned::SignIn(job) => {
                    let answered = job.login();
                    let mut host = self.host.lock().expect(POISONED);
                    host.finish_password_sign_in(answered)
                }
            });
            change_log(claimed, started.elapsed(), outcome(&result, "applied"));
            result
        }
    }

    /// Write the Data file (ADR-0055). Not an Action: only the app shell, on
    /// the Host's own machine, can ask.
    pub fn export_data(&self, with_credentials: bool) -> Result<Exported, DataFileError> {
        self.host
            .lock()
            .expect(POISONED)
            .export_data(with_credentials)
    }

    /// Take a Data file, serialized with every change.
    pub fn import_data(
        &self,
        file: &[u8],
        keep_previous: impl FnOnce(&Exported) -> std::io::Result<()>,
    ) -> Result<Snapshot, DataFileError> {
        self.host
            .lock()
            .expect(POISONED)
            .import_data(file, keep_previous)
    }

    /// Run the background queue, a bounded fan-out at a time, and answer what a
    /// client is owed.
    ///
    /// The jobs are taken and the view cloned under the lock, and then every
    /// fetch runs with it released: a refresh is not a change, and a slow
    /// source must not keep every client waiting (ADR-0022, ADR-0038 §3). The
    /// shell drains this on a worker thread; a test drains it inline. A cache
    /// write that moved Continue watching publishes one Snapshot, under the
    /// lock again — the fetch itself never held it (#277).
    pub fn drain(&self) -> Drained {
        let (candidates, jobs, view) = {
            let mut host = self.host.lock().expect(POISONED);
            host.begin_drain()
        };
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
            let mut host = self.host.lock().expect(POISONED);
            let migrated_changed = if resolved_links {
                host.commit_watch_migration()
            } else {
                false
            };
            (migrated_changed || jobs_changed).then(|| host.cache_changed())
        } else {
            None
        };
        Drained { ran, snapshot }
    }

    /// Run one Watch progress migration pass off the change lock (#418):
    /// resolves missing TMDB/ARM links with the lock released, then re-acquires
    /// the lock to merge against live Watch progress and commit atomically.
    pub fn migrate_watch(&self) -> Option<Snapshot> {
        let (candidates, view) = {
            let mut host = self.host.lock().expect(POISONED);
            host.take_watch_migration_candidates();
            let candidates = crate::watch_migrate::candidates(host.state_watch());
            (candidates, host.view())
        };
        if candidates.is_empty() {
            return None;
        }
        view.resolve_watch_links(&candidates);
        let mut host = self.host.lock().expect(POISONED);
        host.commit_watch_migration().then(|| host.cache_changed())
    }

    /// The state as it stands — what a client that has just connected, or just
    /// reconnected, is owed.
    ///
    /// Under the change lock, deliberately: a Snapshot is built from the whole
    /// state, and a half-applied change is not a state any client may see.
    pub fn snapshot(&self) -> Snapshot {
        self.host.lock().expect(POISONED).snapshot()
    }

    /// Read the Player and fold what it reports into state. Serialized with
    /// changes for the same reason they are. What the tick finds has to be
    /// opened — Autoplay's next episode, a restarted engine's Stream — is found
    /// on a thread of its own, so the clock never waits for an Addon, and a
    /// later tick publishes it (ADR-0052). Addon subtitles are asked for the
    /// same way, and so is the episode list a countdown waits on.
    ///
    /// A read of a sign-in code that is due runs the same way (ADR-0059).
    pub fn sample(&self) -> Option<Snapshot> {
        let ((snapshot, job), subtitles, countdown, poll) = {
            let mut host = self.host.lock().expect(POISONED);
            let step = host.sample_step();
            (
                step,
                host.take_subtitles_job(),
                host.take_countdown_job(),
                host.due_code_read(),
            )
        };
        if let Some(subtitles) = subtitles {
            self.on_its_own_thread(move |host| {
                let found = subtitles.resolve();
                host.lock().expect(POISONED).finish_subtitles(found);
            });
        }
        if let Some(countdown) = countdown {
            self.on_its_own_thread(move |host| {
                let found = countdown.resolve();
                let mut host = host.lock().expect(POISONED);
                if host.finish_countdown(found).is_some() {
                    host.owe_snapshot();
                }
            });
        }
        if let Some(job) = job {
            self.on_its_own_thread(move |host| {
                let resolved = job.resolve();
                let mut host = host.lock().expect(POISONED);
                if host.finish_on_the_clock(resolved).is_some() {
                    host.owe_snapshot();
                }
            });
        }
        if let Some(poll) = poll {
            self.on_its_own_thread(move |host| {
                let polled = poll.read();
                let mut host = host.lock().expect(POISONED);
                if host.finish_code_read(polled).is_some() {
                    host.owe_snapshot();
                }
            });
        }
        snapshot
    }

    fn on_its_own_thread(&self, work: impl FnOnce(&Mutex<Host>) + Send + 'static) {
        let host = self.host.clone();
        let spawned = thread::spawn(move || work(&host));
        let mut openings = self.openings.lock().expect(POISONED);
        openings.retain(|held| !held.is_finished());
        openings.push(spawned);
    }

    /// Wait for what the clock is opening, for a test.
    #[doc(hidden)]
    pub fn wait_for_background_plays(&self) {
        let openings = std::mem::take(&mut *self.openings.lock().expect(POISONED));
        for opening in openings {
            opening.join().expect("an opening does not panic");
        }
    }

    /// Run the next piece of account sync with the change lock released, and
    /// take the lock again only to merge (#455). `ran` is zero when nothing
    /// was waiting.
    pub fn sync(&self) -> Drained {
        let ran_push = {
            let _pushing = self.pushing.lock().expect(POISONED);
            let push = self.host.lock().expect(POISONED).take_push();
            push.map(|job| account::run(&*self.host, job))
        };
        let moved = ran_push.or_else(|| {
            let job = self.host.lock().expect(POISONED).take_pull();
            job.map(|job| account::run(&*self.host, job))
        });
        let moved = moved.or_else(|| {
            let _keeping = self.keeping.lock().expect(POISONED);
            let job = self.host.lock().expect(POISONED).take_addon_sync();
            job.map(|job| addon_sync::run(&*self.host, job))
        });
        match moved {
            None => Drained::nothing(),
            Some(moved) => Drained {
                ran: 1,
                snapshot: moved.then(|| self.snapshot()),
            },
        }
    }

    /// The app is in front again (#554). Not under the change lock: the shell
    /// says so on the window's own thread.
    pub fn came_back(&self) {
        self.background
            .lock()
            .expect("the background queue is not poisoned")
            .came_back();
    }

    /// Merge newer remote Watch progress from the Stremio account (#30): queue
    /// the pull and run what is waiting.
    pub fn pull_remote(&self) -> Option<Snapshot> {
        self.host.lock().expect(POISONED).queue_pull();
        let mut latest = None;
        loop {
            let synced = self.sync();
            latest = synced.snapshot.or(latest);
            if synced.ran == 0 {
                return latest;
            }
        }
    }

    /// The Host is going away: write down where the Stream got to, and finish
    /// the pushes owed to the account, waiting a bounded time for them. A pull
    /// is abandoned: it writes nothing to the account. Answers whether an
    /// account was told in time.
    pub fn shutdown(&self) -> bool {
        self.shutdown_within(EXIT_PUSH_WAIT)
    }

    /// [`HostDoor::shutdown`] with the wait named, for a test.
    pub fn shutdown_within(&self, wait: Duration) -> bool {
        if !self.host.lock().expect(POISONED).begin_shutdown() {
            return false;
        }
        let (host, pushing) = (self.host.clone(), self.pushing.clone());
        let (done, finished) = mpsc::channel();
        thread::spawn(move || {
            let _pushing = pushing.lock().expect(POISONED);
            loop {
                let Some(job) = host.lock().expect(POISONED).take_push() else {
                    break;
                };
                account::run(&*host, job);
            }
            let _ = done.send(());
        });
        let told = finished.recv_timeout(wait).is_ok();
        if !told {
            tracing::warn!("the account was not told everything before the Host left");
        }
        told
    }

    /// Tell the Host where its wire server answers, once it has bound.
    pub fn set_serving(&self, serving: Serving) {
        self.host.lock().expect(POISONED).set_serving(serving);
    }

    /// A connection was accepted as this Device: the Snapshot to publish, if
    /// the date was kept (#459).
    pub fn connected(&self, device: &DeviceId) -> Option<Snapshot> {
        self.host.lock().expect(POISONED).connected(device)
    }

    /// Show another Pairing code (#460).
    pub fn new_pairing_code(&self) -> Option<Snapshot> {
        self.host.lock().expect(POISONED).new_pairing_code()
    }

    /// The device a presented token belongs to, or nothing (#31).
    pub fn device(&self, token: &DeviceToken) -> Option<DeviceSummary> {
        self.host.lock().expect(POISONED).device(token)
    }

    /// The same, as far as the id, without waiting for the Host (#458).
    pub fn device_id(&self, token: &DeviceToken) -> Option<DeviceId> {
        self.paired.id_for(token)
    }
}

/// One `info` line per question, `warn` above [`SLOW_QUESTION`].
///
/// The helper takes only the stable kind, the safe Addon id where there is one,
/// the duration and the outcome. There is no slot for an Action, a
/// `ValidatedAction`, a URL, a query or an error, so a later caller cannot
/// accidentally widen the line (ADR-0022).
fn question_log(
    kind: &'static str,
    addon: Option<&AddonId>,
    duration: Duration,
    outcome: &'static str,
) {
    let addon = addon.map(AddonId::as_str);
    let duration_ms = millis(duration);
    if duration > SLOW_QUESTION {
        match addon {
            Some(addon) => tracing::warn!(
                action = kind,
                addon,
                duration_ms,
                outcome,
                "a question was slow"
            ),
            None => tracing::warn!(action = kind, duration_ms, outcome, "a question was slow"),
        }
    } else {
        match addon {
            Some(addon) => tracing::info!(
                action = kind,
                addon,
                duration_ms,
                outcome,
                "a question was answered"
            ),
            None => tracing::info!(
                action = kind,
                duration_ms,
                outcome,
                "a question was answered"
            ),
        }
    }
}

/// One `debug` line per change.
fn change_log(kind: &'static str, duration: Duration, outcome: &'static str) {
    tracing::debug!(
        action = kind,
        duration_ms = millis(duration),
        outcome,
        "a change was taken"
    );
}

/// One `debug` line for an Action refused before it became either kind.
fn refused_log(kind: &'static str, duration: Duration, outcome: &'static str) {
    tracing::debug!(
        action = kind,
        duration_ms = millis(duration),
        outcome,
        "an Action was refused before it was taken"
    );
}

/// The outcome a log may carry: a stable word for success or the refusal's own
/// kind. Never the error, whose detail can quote a URL or a query.
fn outcome<T>(result: &Result<T, ActionError>, success: &'static str) -> &'static str {
    match result {
        Ok(_) => success,
        Err(error) => error.kind(),
    }
}
