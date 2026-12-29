//! The Host's side of [`crate::away`]: what keeps a TV's profile open while its
//! app is away, and what closes it.

use super::Host;
use crate::away::{gone, Moment, SinceBoot};
use crate::playback::PlaybackState;
use crate::profile::{ProfileId, ProfileRecord};

/// The moment kept is rewritten this far behind, at most: it is flash memory.
const KEEP_EVERY_MS: i64 = 60_000;

/// The TV app off screen.
#[derive(Debug, Clone, Copy)]
pub(super) struct Away {
    /// When it was left, or a client last acted, or something was last on.
    quiet: Option<Moment>,
    /// The changes of whose data is in front, as they stood on leaving.
    moves: u64,
}

impl Away {
    /// From here on, or from `quiet`. `None` for a computer.
    pub(super) fn since(reading: SinceBoot, quiet: Option<Moment>, moves: u64) -> Option<Self> {
        (reading != SinceBoot::Unused).then_some(Self { quiet, moves })
    }
}

impl Host {
    /// The TV app's screen is gone.
    pub fn left_screen(&mut self) {
        let reading = self.clock.since_boot();
        self.away = Away::since(reading, reading.moment(), self.shared.moves());
        if self.away.is_some() && self.may_ask_again() {
            self.keep_left(reading.moment());
        }
    }

    /// The TV app's screen is back, told before anything of it is drawn.
    /// Answers whether whose data is in front changed while it was gone, so
    /// that nothing drawn before is shown again.
    pub fn on_screen(&mut self) -> bool {
        self.judge_away();
        let Some(away) = self.away.take() else {
            return false;
        };
        // None kept while on screen: a Host that dies there asks again.
        if self.profiles.left_at.is_some() {
            self.keep_left(None);
        }
        away.moves != self.shared.moves()
    }

    /// A paired client asked something: judged first, so that one asking too
    /// late finds the profile closed.
    pub fn client_acted(&mut self) {
        self.judge_away();
        let now = self.clock.since_boot().moment();
        if let Some(away) = &mut self.away {
            away.quiet = now;
        }
    }

    /// Close the profile where its app has been away too long, and any paused
    /// Stream with it, saved. A Stream playing is never stopped.
    pub(crate) fn judge_away(&mut self) {
        let Some(away) = self.away else {
            return;
        };
        let now = self.clock.since_boot().moment();
        let mut quiet = away.quiet;
        if self.state.playback().state() == PlaybackState::Playing {
            quiet = now;
        } else if self.may_ask_again() && gone(quiet, now) {
            match self.close() {
                Ok(()) => {
                    self.revision += 1;
                    self.owe_snapshot();
                }
                Err(error) => {
                    tracing::warn!(kind = error.kind(), "the profile left was not closed")
                }
            }
        } else if self.coming() {
            quiet = now;
        }
        self.away = Some(Away { quiet, ..away });
        if let Some(quiet) = quiet.filter(|_| self.may_ask_again()) {
            let kept = self.profiles.left_at.is_some_and(|held| {
                held.boot == quiet.boot && (quiet.millis - held.millis).abs() < KEEP_EVERY_MS
            });
            if !kept {
                self.keep_left(Some(quiet));
            }
        }
    }

    /// Whether a Stream is on its way. It holds the profile while it comes, and
    /// one found stale on a return does not.
    fn coming(&self) -> bool {
        self.state.playback().state() == PlaybackState::Opening
            || self.play_pending()
            || self.advancing.is_some()
            || self.looking.is_some()
            || self.recovering
    }

    /// Whether there is a profile open that another could be asked for.
    fn may_ask_again(&self) -> bool {
        self.profiles.list.len() >= 2
            && self
                .profiles
                .open
                .is_some_and(|open| open != ProfileId::local())
    }

    fn keep_left(&mut self, left_at: Option<Moment>) {
        let next = ProfileRecord {
            left_at,
            ..self.profiles.clone()
        };
        match self.store.write_profiles(&next) {
            Ok(()) => self.profiles = next,
            Err(error) => tracing::warn!(%error, "when the app was left could not be kept"),
        }
    }
}
