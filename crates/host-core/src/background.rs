//! The Host's background queue: work that runs outside the change lock, and
//! the revised Answer owed to the client whose open queued it (ADR-0038 §2).
//!
//! Opening a stale Title answers the cached copy at once and queues a refresh.
//! The shell drains the queue on a worker thread, a bounded fan-out at a time;
//! tests drain it inline. The queue takes its own lock for one push or one
//! take, and a job's fetch runs with no lock held — the same scope a question's
//! fetches have (ADR-0022, ADR-0023).
//!
//! A job is keyed by the Title the cache keys it by, so two opens of one stale
//! Title collapse into one refresh and two hints for one uncached Title collapse
//! into one read-ahead. A refresh job carries the Answer it was answered with: a
//! refresh that lands equal answers nobody, and one that differs sends a revised
//! Answer to the clients that asked, never a Snapshot (ADR-0005). A read-ahead
//! has no Answer to answer with and no askers, and fills the cache; either kind
//! of read that moves Continue watching is the drain's Snapshot to publish
//! (#274, #277, ADR-0038 §3).
//!
//! Account sync waits here too, on its own list: a push and a pull reach the
//! account, so neither runs under the change lock (#455). They are run one at a
//! time and apart from the Title jobs, so a slow account holds up no refresh.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use crate::addon::AddonId;
use crate::meta::{Title, TitleKey};
use crate::profile::ProfileId;
use crate::progress::WatchProgress;
use crate::request::TitleRef;
use crate::response::Answer;
use crate::title_cache::TitleSource;
use crate::tmdb::{Kind, TmdbId};

/// Where a revised Answer goes: the client whose open queued the refresh, and
/// nobody else.
///
/// The app shell's window emits it to its one window; the wire sends it on the
/// asking device's socket; a test records it. `host-core` never names a
/// transport, so this is the seam every adapter implements.
pub trait RevisionSink: Send + Sync + 'static {
    /// Deliver an Answer that follows the Response which opened its Title.
    fn revise(&self, answer: Answer);
}

/// A [`RevisionSink`] that keeps what it was handed, for tests.
#[derive(Debug, Default)]
pub struct FixtureRevisions {
    answers: Mutex<Vec<Answer>>,
}

impl FixtureRevisions {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every Answer the Host revised this sink with, in the order it did.
    pub fn revised(&self) -> Vec<Answer> {
        self.answers
            .lock()
            .expect("the fixture revisions are not poisoned")
            .clone()
    }
}

impl RevisionSink for FixtureRevisions {
    fn revise(&self, answer: Answer) {
        self.answers
            .lock()
            .expect("the fixture revisions are not poisoned")
            .push(answer);
    }
}

/// What one background job will read.
#[derive(Debug, Clone)]
pub(crate) enum Work {
    /// A Title opened through an Addon: ask the Addon, and TMDB where it meets
    /// — or TMDB alone once the Addon is gone and the copy is keyed by a
    /// record (ADR-0038 §2).
    Addon { addon: AddonId, asked: TitleRef },
    /// A Discovered Title: TMDB's record is the whole of it.
    Discovered { id: TmdbId, kind: Kind },
    /// A caught-up series: TMDB's record with one season appended, because the
    /// record's hint says which season is worth reading and the rest are not
    /// (ADR-0038 §5, #277). `source` is the cached copy's own source, kept
    /// because the record describes that copy rather than replacing it whole.
    CatchUp {
        id: TmdbId,
        season: u32,
        source: TitleSource,
    },
}

impl Work {
    /// Whether this reads the whole Title rather than the one season a
    /// caught-up check asked about.
    ///
    /// A stale open is the whole Title's business — its metadata as well as its
    /// Videos — and when it meets a queued caught-up check for the same Title,
    /// the full read is the one that runs (#266).
    fn whole(&self) -> bool {
        !matches!(self, Self::CatchUp { .. })
    }
}

/// One Title to read again, the copy it was answered with, and who asked.
pub(crate) struct Job {
    /// The Title as the cache keys it: what a duplicate job collapses on.
    pub(crate) key: TitleKey,
    /// The Title the client was answered with, where a client was answered with
    /// one. A refresh equal to this one is no news and answers nobody; a
    /// read-ahead queued for an uncached Title has no copy and no answer to
    /// judge against.
    pub(crate) answered: Option<Title>,
    pub(crate) work: Work,
    /// The clients whose opens queued this job, owed a revised Answer if the
    /// refresh differs. Empty for a job no client asked for (a read-ahead).
    pub(crate) askers: Vec<Arc<dyn RevisionSink>>,
}

/// One Title whose Watch progress is owed to the account.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Push {
    pub(crate) owner: Owner,
    pub(crate) r#type: String,
    pub(crate) title: String,
    /// The Title's entries as they stood when the push became owed: what the
    /// account is told. A Stream that replaces another starts a newer, blank
    /// entry before the push runs, and that is not what was left (#315).
    pub(crate) watch: Vec<WatchProgress>,
}

/// Whose a write is, named when it is asked for and not when it runs.
#[derive(Clone, PartialEq)]
pub(crate) struct Owner {
    /// The account's main `_id`, where the Host knew it.
    pub(crate) account: Option<String>,
    pub(crate) profile: ProfileId,
    /// Which signed-in key it was asked under.
    pub(crate) sign_ins: u64,
    pub(crate) sign_outs: u64,
}

// The account id is left out.
impl std::fmt::Debug for Owner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Owner")
            .field("profile", &self.profile)
            .field("sign_ins", &self.sign_ins)
            .finish_non_exhaustive()
    }
}

/// One piece of account sync.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SyncJob {
    Push(Push),
    Pull {
        epoch: u64,
    },
    /// One opened Title's items (#554).
    TitlePull {
        epoch: u64,
        title: TitleRef,
    },
}

/// The work waiting to run, oldest first. One Title is one job.
#[derive(Default)]
pub(crate) struct BackgroundQueue {
    jobs: Vec<Job>,
    pushes: VecDeque<Push>,
    pull: Option<u64>,
    /// The Titles opened since their pull was last looked at.
    title_pulls: VecDeque<TitleRef>,
    /// The app came to the front.
    returned: bool,
    /// The profile list is owed a read: at start and on return. It is the
    /// account's, so no switch drops it.
    relist: bool,
}

impl BackgroundQueue {
    /// Queue one job, collapsing it into the job already waiting for the same
    /// Title: one stale Title is one refresh however many clients open it, and
    /// one Title a person rests on is one read-ahead however many hints it
    /// sends.
    pub(crate) fn enqueue(&mut self, mut job: Job) {
        if let Some(held) = self.jobs.iter_mut().find(|held| held.key == job.key) {
            held.askers.append(&mut job.askers);
            // The copy a client was answered with is what a revision is judged
            // against. A read-ahead queued before that open has none, so the
            // later job's copy replaces the absence; an earlier answered copy
            // is never replaced by a later hint's.
            if held.answered.is_none() {
                held.answered = job.answered;
            } else if !held.work.whole() && job.work.whole() {
                // The stale open's copy is what its revision is judged against,
                // and it is the same one the queued check read. A full read
                // meeting a one-season check replaces the check's work rather
                // than collapsing into it (#266).
                held.answered = job.answered;
            }
            if job.work.whole() && !held.work.whole() {
                held.work = job.work;
            }
            return;
        }
        self.jobs.push(job);
    }

    /// Queue one push. One waits per profile and Title, the newest. A push
    /// already taken is no longer waiting, and what arrives after it queues
    /// again.
    pub(crate) fn enqueue_push(&mut self, push: Push) {
        match self.pushes.iter_mut().find(|held| {
            held.owner.profile == push.owner.profile
                && held.r#type == push.r#type
                && held.title == push.title
        }) {
            Some(held) => *held = push,
            None => self.pushes.push_back(push),
        }
    }

    pub(crate) fn enqueue_pull(&mut self, epoch: u64) {
        self.pull = Some(epoch);
    }

    /// The oldest push waiting.
    pub(crate) fn take_push(&mut self) -> Option<Push> {
        self.pushes.pop_front()
    }

    /// The pull waiting.
    pub(crate) fn take_pull(&mut self) -> Option<SyncJob> {
        self.pull.take().map(|epoch| SyncJob::Pull { epoch })
    }

    pub(crate) fn enqueue_title_pull(&mut self, title: TitleRef) {
        if !self.title_pulls.contains(&title) {
            self.title_pulls.push_back(title);
        }
    }

    pub(crate) fn take_title_pull(&mut self) -> Option<TitleRef> {
        self.title_pulls.pop_front()
    }

    pub(crate) fn came_back(&mut self) {
        self.returned = true;
        self.relist = true;
    }

    pub(crate) fn owe_relist(&mut self) {
        self.relist = true;
    }

    pub(crate) fn take_relist(&mut self) -> bool {
        std::mem::take(&mut self.relist)
    }

    pub(crate) fn take_return(&mut self) -> bool {
        std::mem::take(&mut self.returned)
    }

    pub(crate) fn owes_a_pull(&self) -> bool {
        self.pull.is_some() || self.returned || !self.title_pulls.is_empty()
    }

    /// Whose pushes are waiting.
    pub(crate) fn push_owners(&self) -> impl Iterator<Item = &Owner> {
        self.pushes.iter().map(|push| &push.owner)
    }

    /// Drop the sync queued for a key that is no longer held, keeping the
    /// pushes `stands` says still have theirs.
    pub(crate) fn clear_sync(&mut self, stands: impl Fn(&Owner) -> bool) {
        self.pushes.retain(|push| stands(&push.owner));
        self.pull = None;
        self.title_pulls.clear();
        self.returned = false;
    }

    /// Take everything waiting, so the caller can run it with no queue lock
    /// held.
    pub(crate) fn take(&mut self) -> Vec<Job> {
        std::mem::take(&mut self.jobs)
    }

    /// Take only the jobs a client is owed a revision by; the read-aheads stay.
    pub(crate) fn take_asked(&mut self) -> Vec<Job> {
        let (asked, ahead) = std::mem::take(&mut self.jobs)
            .into_iter()
            .partition(|job| !job.askers.is_empty());
        self.jobs = ahead;
        asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(key: TitleKey, asker: Arc<dyn RevisionSink>) -> Job {
        Job {
            key,
            answered: Some(Title {
                addon: None,
                id: "tmdb:1".to_owned(),
                key: TitleKey::Tmdb { id: 1 },
                r#type: "movie".to_owned(),
                name: "One".to_owned(),
                poster: None,
                background: None,
                logo: None,
                description: None,
                release_info: None,
                runtime: None,
                imdb_rating: None,
                genres: Vec::new(),
                videos: Vec::new(),
                ratings: Vec::new(),
                certification: None,
                tagline: None,
                cast: Vec::new(),
                directors: Vec::new(),
                writers: Vec::new(),
            }),
            work: Work::Discovered {
                id: TmdbId(1),
                kind: Kind::Movie,
            },
            askers: vec![asker],
        }
    }

    fn push(sign_ins: u64, title: &str) -> Push {
        push_of(ProfileId::local(), sign_ins, title)
    }

    fn push_of(profile: ProfileId, sign_ins: u64, title: &str) -> Push {
        Push {
            owner: Owner {
                account: None,
                profile,
                sign_ins,
                sign_outs: 0,
            },
            r#type: "series".to_owned(),
            title: title.to_owned(),
            watch: Vec::new(),
        }
    }

    #[test]
    fn two_waiting_pushes_for_one_title_collapse_to_the_newest() {
        let mut queue = BackgroundQueue::default();
        queue.enqueue_push(push(1, "tt1"));
        queue.enqueue_push(push(1, "tt2"));
        queue.enqueue_push(push(2, "tt1"));

        assert_eq!(queue.take_push(), Some(push(2, "tt1")));
        assert_eq!(queue.take_push(), Some(push(1, "tt2")));
        assert_eq!(queue.take_push(), None);
    }

    #[test]
    fn two_profiles_pushes_for_one_title_both_wait() {
        let other = ProfileId::parse("bbbb").expect("a profile id");
        let mut queue = BackgroundQueue::default();
        queue.enqueue_push(push(1, "tt1"));
        queue.enqueue_push(push_of(other, 1, "tt1"));

        assert_eq!(queue.take_push(), Some(push(1, "tt1")));
        assert_eq!(queue.take_push(), Some(push_of(other, 1, "tt1")));
    }

    #[test]
    fn a_push_already_taken_does_not_swallow_a_newer_one() {
        let mut queue = BackgroundQueue::default();
        queue.enqueue_push(push(1, "tt1"));
        let running = queue.take_push();
        queue.enqueue_push(push(1, "tt1"));

        assert_eq!(running, Some(push(1, "tt1")));
        assert_eq!(queue.take_push(), Some(push(1, "tt1")));
    }

    #[test]
    fn two_jobs_for_one_title_are_one_job_with_both_askers() {
        let mut queue = BackgroundQueue::default();
        queue.enqueue(job(
            TitleKey::Tmdb { id: 1 },
            Arc::new(FixtureRevisions::new()),
        ));
        queue.enqueue(job(
            TitleKey::Tmdb { id: 1 },
            Arc::new(FixtureRevisions::new()),
        ));

        let jobs = queue.take();
        assert_eq!(jobs.len(), 1, "one Title is one job");
        assert_eq!(
            jobs[0].askers.len(),
            2,
            "and both clients are owed an answer"
        );
        assert!(queue.take().is_empty(), "taking the queue empties it");
    }

    #[test]
    fn a_read_ahead_and_a_stale_open_of_one_title_are_one_job() {
        let mut queue = BackgroundQueue::default();
        let mut ahead = job(TitleKey::Tmdb { id: 1 }, Arc::new(FixtureRevisions::new()));
        ahead.answered = None;
        ahead.askers.clear();
        queue.enqueue(ahead);
        queue.enqueue(job(
            TitleKey::Tmdb { id: 1 },
            Arc::new(FixtureRevisions::new()),
        ));

        let jobs = queue.take();
        assert_eq!(jobs.len(), 1, "a hint and an open of one Title are one job");
        assert!(
            jobs[0].answered.is_some(),
            "the copy a client was answered with is what a revision is judged against"
        );
        assert_eq!(
            jobs[0].askers.len(),
            1,
            "only the client that opened it is owed an answer"
        );
    }

    #[test]
    fn a_stale_open_that_meets_a_queued_caught_up_reads_the_whole_title() {
        // A queued caught-up check asks TMDB for one season; a stale open of the
        // same Title asks for the whole Title. Collapsing them into the check
        // would refresh the season and leave the metadata as it was.
        let mut queue = BackgroundQueue::default();
        let mut check = job(TitleKey::Tmdb { id: 1 }, Arc::new(FixtureRevisions::new()));
        check.work = Work::CatchUp {
            id: TmdbId(1),
            season: 2,
            source: TitleSource::Both,
        };
        check.askers.clear();
        queue.enqueue(check);
        queue.enqueue(job(
            TitleKey::Tmdb { id: 1 },
            Arc::new(FixtureRevisions::new()),
        ));

        let jobs = queue.take();
        assert_eq!(jobs.len(), 1, "one Title is one job");
        assert!(
            matches!(jobs[0].work, Work::Discovered { .. }),
            "the open's whole read is the one that runs"
        );
        assert_eq!(jobs[0].askers.len(), 1, "and the client is owed its answer");
    }
}
