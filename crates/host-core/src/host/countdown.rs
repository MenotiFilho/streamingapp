//! The Host's side of Autoplay: arming the countdown when an episode ends,
//! playing the next one when it runs out, and what every change does to it
//! (ADR-0040).
//!
//! A child of [`super`] so it reads the Host's private state without widening
//! anything: the decisions are the pure ones in [`crate::autoplay`], and what
//! happens here is the Host's own I/O through the seams `next_episode` uses — the
//! same opening path, with the same continuity and the same commit.
//!
//! The episode list is read with no lock held, in the three steps of an opening
//! (ADR-0052): **planned** under the change lock, read, and **applied** under it
//! again, only where that read is still the one waited for.

use std::panic::{self, AssertUnwindSafe};

use crate::action::ActionError;
use crate::autoplay::{self, Outcome, Pending, UpNextEpisode};
use crate::meta::{self, Video};
use crate::playback::{Episode, PlaybackState};
use crate::request::{TitleRef, VideoRef};
use crate::snapshot::Snapshot;
use crate::state::Change;
use crate::view::HostView;

use super::{EpisodeStep, Host, PlayJob};

/// The read of the episode list the Host is waiting on.
pub(super) struct Looking {
    number: u64,
    stream: u64,
    /// The unattended count as the read was planned: the limit is judged as
    /// the episode ends, whatever is touched while the list is read.
    unattended: u32,
    /// What Snapshots go on saying until the answer, where the end has not
    /// been told yet: an end with no countdown beside it reads as nothing next.
    pub(super) before: Option<PlaybackState>,
}

/// What to read, with everything it reads frozen.
pub(crate) struct CountdownJob {
    number: u64,
    finished: VideoRef,
    view: HostView,
}

/// What the Title's list holds after the episode that ended.
pub(crate) struct FoundNext {
    number: u64,
    finished: VideoRef,
    next: Option<Video>,
}

impl CountdownJob {
    /// Read the list. Holds no lock. A read that fails, or panics, is one that
    /// found nothing.
    pub(crate) fn resolve(self) -> FoundNext {
        let next = panic::catch_unwind(AssertUnwindSafe(|| {
            self.view
                .neighbour_video(EpisodeStep::Next, &self.finished)
                .ok()
        }))
        .unwrap_or_default();
        FoundNext {
            number: self.number,
            finished: self.finished,
            next,
        }
    }
}

/// What a change does to the Autoplay countdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CountdownEffect {
    /// Nothing: the countdown, if there is one, runs on.
    Keep,
    /// It is over: replaced by a play, or stopped by the owner.
    End,
    /// Start one, if the Host is sitting on an ended episode that has a next.
    Arm,
}

impl CountdownEffect {
    /// What `change` does to the countdown: a play replaces it, a stop, a cancel
    /// and switching Autoplay off end it, and switching Autoplay on starts one
    /// where the Host is sitting on an ended episode.
    pub(super) fn of(change: &Change) -> Self {
        match change {
            Change::Play { .. }
            | Change::Stop
            | Change::SetAutoplay(false)
            | Change::CancelAutoplay => CountdownEffect::End,
            Change::SetAutoplay(true) => CountdownEffect::Arm,
            _ => CountdownEffect::Keep,
        }
    }
}

impl Host {
    /// Apply what a committed change did to the countdown.
    pub(super) fn settle_countdown(&mut self, countdown: CountdownEffect) {
        match countdown {
            CountdownEffect::Keep => {}
            CountdownEffect::End => {
                self.autoplay = None;
                self.drop_read();
                self.advancing = None;
            }
            CountdownEffect::Arm => {
                if self.autoplay.is_none() {
                    self.plan_countdown(None);
                }
            }
        }
    }

    /// Plan the read a countdown waits on, where one is owed to the episode
    /// that has just ended and none is already out. `before` is what to go on
    /// saying meanwhile, where the end is not yet told.
    ///
    /// Only an episode of a series arms one (a film's Video is not an episode)
    /// and only with Autoplay on. The list is the one `next_episode` reads, so
    /// what counts down is what the Next episode button would play (ADR-0040).
    pub(super) fn plan_countdown(&mut self, before: Option<PlaybackState>) {
        if self.looking.is_some()
            || !self.state.preferences().autoplay()
            || !self.state.playback().has_ended()
        {
            return;
        }
        let Some(chosen) = self.state.playback().chosen() else {
            return;
        };
        let finished = chosen.now_playing.video.clone();
        if meta::episode_of(&finished.id).is_none() {
            return;
        }
        self.lookups += 1;
        self.looking = Some(Looking {
            number: self.lookups,
            stream: self.stream,
            unattended: self.unattended,
            before,
        });
        self.countdown_due = Some(CountdownJob {
            number: self.lookups,
            finished,
            view: self.view(),
        });
    }

    /// Stop waiting for the list, and do not ask for one not yet asked for.
    pub(super) fn drop_read(&mut self) {
        self.looking = None;
        self.countdown_due = None;
    }

    /// The read the last change or tick left to be done, if it left one.
    pub(crate) fn take_countdown_job(&mut self) -> Option<CountdownJob> {
        self.countdown_due.take()
    }

    /// Start the countdown the list owes, where the episode that asked is still
    /// the one waiting, and answer the Snapshot that owes: the countdown, or an
    /// end that was not told yet. The countdown runs from here, where it is
    /// first shown, and only to a Video that has aired
    /// ([`autoplay::on_ended`]).
    pub(crate) fn finish_countdown(&mut self, found: FoundNext) -> Option<Snapshot> {
        let looking = self
            .looking
            .take_if(|looking| looking.number == found.number)?;
        if looking.stream != self.stream || !self.state.playback().has_ended() {
            return None;
        }
        let now = self.clock.now_millis();
        let r#type = &found.finished.r#type;
        self.autoplay = match autoplay::on_ended(found.next, now, looking.unattended) {
            Outcome::Start(video) => {
                up_next_episode(r#type, &video).map(|next| Pending::countdown(next, now))
            }
            // Nobody has touched anything for the whole run: no countdown, and
            // only a play moves on.
            Outcome::Hold(video) => up_next_episode(r#type, &video).map(Pending::unattended_limit),
            Outcome::None => None,
        };
        if self.autoplay.is_none() && looking.before.is_none() {
            return None;
        }
        self.revision += 1;
        Some(self.snapshot())
    }

    /// The countdown has run out: start finding the next episode. The
    /// countdown stays, at nothing left, until it is found (ADR-0052).
    pub(super) fn autoplay_expired(&mut self) -> (Option<Snapshot>, Option<PlayJob>) {
        match self.plan_advance() {
            Ok(job) => (None, Some(job)),
            Err(error) => {
                let pending = self.autoplay.take();
                self.autoplay = pending.map(|pending| pending.no_stream(refusal_detail(&error)));
                self.revision += 1;
                (Some(self.snapshot()), None)
            }
        }
    }
}

/// Why a step found nothing, as a sentence a client can show: the refusal's own
/// detail where it carries one, else its message.
pub(super) fn refusal_detail(error: &ActionError) -> String {
    match error {
        ActionError::NoNextEpisode { detail } | ActionError::NoPreviousEpisode { detail } => {
            detail.clone()
        }
        other => other.to_string(),
    }
}

/// The episode `video` is, as Autoplay tells every client of it: its Title is
/// the one its id carries, of the type the finished episode's Title had.
fn up_next_episode(r#type: &str, video: &Video) -> Option<UpNextEpisode> {
    let (title, season, episode) = meta::episode_of(&video.id)?;
    Some(UpNextEpisode {
        title: TitleRef::parse(r#type, title).ok()?,
        video: VideoRef::parse(r#type, &video.id).ok()?,
        episode: Episode {
            season: video.season.unwrap_or(season),
            episode: video.episode.unwrap_or(episode),
        },
        name: video.name.clone(),
        still: video.thumbnail.clone(),
    })
}
