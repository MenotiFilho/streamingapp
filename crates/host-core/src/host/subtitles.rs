//! The Addon subtitles fallback, in the three steps of an opening (ADR-0052):
//! the tick **plans** it under the change lock, the Addons are asked with no
//! lock held, and the answer is **applied** under the lock again, only to the
//! Stream that asked (ADR-0014).

use super::Host;
use crate::playback::{Observation, Telling};
use crate::preferences::Language;
use crate::request::{VideoRef, SUBTITLES};
use crate::subtitles::{Admission, Subtitle, MAX_FALLBACK_SUBTITLES};
use crate::view::HostView;

/// What to ask the Addons, with everything it reads frozen.
pub(crate) struct SubtitlesJob {
    stream: u64,
    opens: u64,
    video: VideoRef,
    /// The languages the file lacks, or nothing where the Host follows the file.
    wanted: Option<Vec<Language>>,
    view: HostView,
}

/// What the Addons offered that the Player is to be given.
pub(crate) struct FoundSubtitles {
    stream: u64,
    opens: u64,
    /// Whether the Host will choose among them by language.
    chooses: bool,
    subtitles: Vec<Subtitle>,
}

impl SubtitlesJob {
    /// Ask every configured Addon that answers a `subtitles` request for the
    /// Video, one after the other. Holds no lock. One Addon failing is one
    /// Addon with nothing (ADR-0010's rule, applied here).
    ///
    /// - With Subtitle languages, only subtitles in the languages the file lacks
    ///   are kept, at most three of each, in Addon order (ADR-0041).
    /// - Following the file, what comes back is capped, across every Addon, at
    ///   [`MAX_FALLBACK_SUBTITLES`], whatever its language.
    pub(crate) fn resolve(self) -> FoundSubtitles {
        let chooses = self.wanted.is_some();
        let mut admission = self.wanted.map(Admission::for_languages);
        let mut subtitles = Vec::new();
        for asked in self.view.asks_for(SUBTITLES, &self.video) {
            let Some(requested) = asked.requested else {
                continue;
            };
            let full = match &admission {
                Some(admission) => admission.is_full(),
                None => subtitles.len() >= MAX_FALLBACK_SUBTITLES,
            };
            if full {
                break;
            }
            // The Host does not invent a subtitle for an answer it cannot read.
            let offered = self
                .view
                .provider()
                .subtitles(&asked.addon, &requested)
                .unwrap_or_default();
            match &mut admission {
                Some(admission) => {
                    subtitles.extend(offered.into_iter().filter(|one| admission.admit(one)));
                }
                None => {
                    let room = MAX_FALLBACK_SUBTITLES - subtitles.len();
                    subtitles.extend(offered.into_iter().take(room));
                }
            }
        }
        FoundSubtitles {
            stream: self.stream,
            opens: self.opens,
            chooses,
            subtitles,
        }
    }
}

impl Host {
    /// Note the attempt, so no later tick asks again while this one is out, and
    /// freeze what the asking reads.
    pub(super) fn plan_subtitles(&mut self, observation: &Observation) {
        self.state.record_subtitles_attempt();
        let Some(chosen) = self.state.playback().chosen() else {
            return;
        };
        let tracks = observation.tracks.as_deref().unwrap_or_default();
        let job = SubtitlesJob {
            stream: self.stream,
            opens: self.opens,
            video: chosen.now_playing.video.clone(),
            wanted: (!self.follows_the_file()).then(|| self.missing_subtitle_languages(tracks)),
            view: self.view(),
        };
        self.subtitles_due = Some(job);
    }

    /// The asking the last tick left to be done, if it left one.
    pub(crate) fn take_subtitles_job(&mut self) -> Option<SubtitlesJob> {
        self.subtitles_due.take()
    }

    /// Give the Player what was found, where the Stream that asked is still the
    /// one open: a stop, another play or a reopen means it is not, and a reopened
    /// Stream asks for itself.
    ///
    /// Nothing is selected on adding: the Host selects by id, from the Player's
    /// next report. Nothing is published either.
    pub(crate) fn finish_subtitles(&mut self, found: FoundSubtitles) {
        let playback = self.state.playback();
        if found.stream != self.stream
            || found.opens != self.opens
            || self.released
            || self.recovering
            || !(playback.is_live() || playback.has_ended())
        {
            return;
        }
        let mut loaded = 0;
        for subtitle in found.subtitles {
            // A refusal is the Player's to make; it is just not waited for.
            let told = self.player.tell(Telling::AddSubtitle {
                url: subtitle.url,
                title: subtitle.id,
                language: subtitle.language,
            });
            loaded += usize::from(told.is_ok());
        }
        // Following the file the Host chooses none of them, so awaits none.
        let awaited = if found.chooses { loaded } else { 0 };
        self.state.record_addon_tracks_added(awaited);
    }
}
