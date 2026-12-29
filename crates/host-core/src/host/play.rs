//! Opening a Stream in three steps (ADR-0052): **plan** under the change lock,
//! **resolve** with no lock (Addons, TMDB, the Torrent engine), and **apply**
//! under the lock again, where the Player is told to open only if the request
//! still stands. The Player is never touched outside the lock.
//!
//! Lock order: the Host, then the torrent claims, then the engine. Resolving
//! never takes the Host's lock.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use super::account::Reach;
use super::addon_sync::{AddonJob, ManifestJob};
use super::code_sign_in::CodeJob;
use super::library_write::{self, Wish};
use super::password_sign_in::PasswordJob;
use super::profiles::{ChooseJob, ListJob};
use super::{episode_title, playable, EpisodeStep, Host};
use crate::action::{ActionError, ValidatedAction};
use crate::addon::AddonId;
use crate::meta::Video;
use crate::playback::{
    ChapterStep, ChosenStream, Control, NowPlaying, PlaybackState, PlayerControl, Source,
    StreamUrl, Telling, TrackKind, Unplayable,
};
use crate::progress::{ContinueEntry, TitleStub, WatchProgress};
use crate::request::{ResourceRequest, TitleRef, VideoRef, META, STREAM};
use crate::response::Response;
use crate::snapshot::Snapshot;
use crate::state::Change;
use crate::tmdb;
use crate::torrent::{InfoHash, TorrentEngine, TorrentPhase, TorrentStatus};
use crate::view::HostView;

const CLAIMS_POISONED: &str = "nothing panics while holding the torrent claims";

/// The torrents a resolve is being made for, so that nothing lets one go from
/// under it: the engine knows a torrent by its infoHash alone.
#[derive(Clone, Default)]
pub(super) struct Claims(Arc<Mutex<HashMap<InfoHash, Claim>>>);

#[derive(Default)]
struct Claim {
    resolving: usize,
    /// The Host asked to let this torrent go while it was claimed.
    let_go_owed: bool,
}

impl Claims {
    fn claim(&self, info_hash: &InfoHash) {
        let mut claims = self.0.lock().expect(CLAIMS_POISONED);
        claims.entry(info_hash.clone()).or_default().resolving += 1;
    }

    /// The Host lets a torrent go, unless a resolve holds it: the last one to
    /// finish decides.
    pub(super) fn let_go(&self, engine: &dyn TorrentEngine, info_hash: &InfoHash) {
        let mut claims = self.0.lock().expect(CLAIMS_POISONED);
        match claims.get_mut(info_hash) {
            Some(claim) => claim.let_go_owed = true,
            None => engine.let_go(info_hash),
        }
    }

    /// A resolve is about to open its torrent: whatever let-go was owed is off.
    fn keep(&self, info_hash: &InfoHash) {
        let mut claims = self.0.lock().expect(CLAIMS_POISONED);
        let Some(claim) = claims.get_mut(info_hash) else {
            return;
        };
        claim.resolving -= 1;
        claim.let_go_owed = false;
        if claim.resolving == 0 {
            claims.remove(info_hash);
        }
    }

    /// One resolve is done with a torrent it will not open. Where it was the
    /// last, and `unwanted` or a let-go is owed, and the Host does not hold it,
    /// the engine lets go.
    fn release(
        &self,
        engine: &dyn TorrentEngine,
        info_hash: &InfoHash,
        held: Option<&InfoHash>,
        unwanted: bool,
    ) {
        let mut claims = self.0.lock().expect(CLAIMS_POISONED);
        let Some(claim) = claims.get_mut(info_hash) else {
            return;
        };
        claim.resolving -= 1;
        claim.let_go_owed |= unwanted;
        if claim.resolving > 0 {
            return;
        }
        let owed = claim.let_go_owed;
        claims.remove(info_hash);
        if owed && held != Some(info_hash) {
            engine.let_go(info_hash);
        }
    }
}

/// What an Action came to under the lock.
pub(crate) enum Planned {
    Done(Response),
    Resolve(Box<PlayJob>),
    /// A code to ask Stremio for (ADR-0059).
    Code(Box<CodeJob>),
    /// A save or removal, whose account calls run with the lock released.
    Library(Box<library_write::LibraryJob>),
    /// The account's Addons to read before answering (ADR-0060 §2).
    AddonPreview(Box<AddonJob>),
    /// A manifest to fetch before the Addon is added (ADR-0022).
    AddAddon(Box<ManifestJob>),
    /// A password to take to Stremio (ADR-0022).
    SignIn(Box<PasswordJob>),
    /// The profile list to read before the chooser is shown (ADR-0063 §2).
    Profiles(Box<ListJob>),
    /// A profile to enter, its PIN with it.
    Choose(Box<ChooseJob>),
}

/// Ask what a [`Planned`] change still needs from the network and fold in the
/// answer. The one body behind [`Host::apply`] and the door: every ask is made
/// between two reaches, so the door never holds the Host's lock across it
/// (ADR-0022, ADR-0052).
pub(crate) fn carry_out(mut host: impl Reach, planned: Planned) -> Result<Response, ActionError> {
    match planned {
        Planned::Done(response) => Ok(response),
        Planned::Resolve(job) => {
            let resolved = job.resolve();
            host.reach(|host| host.finish(resolved))
        }
        Planned::Code(job) => {
            let created = job.create();
            host.reach(|host| host.finish_code(created))
        }
        Planned::Library(job) => library_write::run(host, *job),
        Planned::AddonPreview(job) => {
            let read = job.read();
            Ok(host.reach(|host| host.finish_addon_preview(read)))
        }
        Planned::AddAddon(job) => {
            let fetched = job.fetch();
            host.reach(|host| host.finish_add_addon(fetched))
        }
        Planned::Profiles(job) => {
            let read = job.read();
            Ok(host.reach(|host| host.finish_profiles_opened(read)))
        }
        Planned::Choose(job) => {
            let choice = job.resolve();
            host.reach(|host| host.finish_choice(choice))
        }
        Planned::SignIn(job) => {
            let answered = job.login();
            host.reach(|host| host.finish_password_sign_in(answered))
        }
    }
}

/// A planned opening, with everything it reads frozen: run it with no lock held.
pub(crate) struct PlayJob {
    ticket: u64,
    purpose: Purpose,
    find: Find,
    view: HostView,
    engine: Arc<dyn TorrentEngine>,
    claims: Claims,
    asked: Arc<AtomicU64>,
}

/// Which Stream the job is after.
enum Find {
    /// Already known: the client named it, or it is the one being reopened.
    Chosen(Box<ChosenStream>),
    /// A resume: the first candidate of any Addon.
    First(VideoRef),
    UpNext(Box<(ContinueEntry, WatchProgress)>),
    Step(EpisodeStep, Box<NowPlaying>),
}

/// Why the job was asked, and so what still has to hold when it is applied.
enum Purpose {
    /// A client's play: the newest one wins.
    Play(Then),
    /// A control on a torrent let go for being idle.
    Reopen {
        action: Box<ValidatedAction>,
        stream: u64,
        pauses: u64,
    },
    /// Autoplay's countdown ran out.
    Advance { advance: u64, stream: u64 },
    /// The Torrent engine exited under the Stream.
    Recover { stream: u64 },
}

/// What a client's play does with the Stream it finds.
enum Then {
    Play {
        title: Option<TitleStub>,
    },
    Switch {
        video: VideoRef,
    },
    Resume {
        title: TitleStub,
        start: Option<f64>,
        /// Whether that Video was the one loaded when Resume was pressed.
        loaded: bool,
    },
}

/// A Stream found and served, not yet opened.
struct Served {
    chosen: Box<ChosenStream>,
    url: StreamUrl,
    info_hash: Option<InfoHash>,
}

pub(crate) struct Resolved {
    ticket: u64,
    purpose: Purpose,
    /// `None` where the job was superseded before it had anything to show.
    outcome: Option<Result<Served, ActionError>>,
}

impl PlayJob {
    /// Ask the Addons and the Torrent engine. Holds no lock.
    pub(crate) fn resolve(self) -> Resolved {
        let PlayJob {
            ticket,
            purpose,
            find,
            view,
            engine,
            claims,
            asked,
        } = self;
        // A reopen is not cancelled by a later request but by the Stream going.
        let supersedable = matches!(purpose, Purpose::Play(_) | Purpose::Advance { .. });
        let superseded = || supersedable && asked.load(Ordering::SeqCst) != ticket;

        let outcome = (|| {
            let chosen = match find {
                Find::Chosen(chosen) => chosen,
                Find::First(video) => {
                    Box::new(view.first_playable(&video, &superseded).ok_or_else(|| {
                        ActionError::Unplayable(Unplayable {
                            detail: format!(
                                "no configured Addon offers a Stream this Host can play for {video}"
                            ),
                        })
                    })?)
                }
                Find::UpNext(found) => Box::new(view.up_next_stream(&found.0, &found.1)?),
                Find::Step(step, playing) => Box::new(view.adjacent_episode(step, &playing)?),
            };
            if superseded() {
                return Ok(None);
            }
            let (url, info_hash) = match &chosen.source {
                Source::Url(url) => (url.clone(), None),
                Source::Torrent(torrent) => {
                    let request = torrent.serve_request(&chosen.now_playing);
                    claims.claim(&torrent.info_hash);
                    match engine.serve(&request) {
                        Ok(url) => (url, Some(torrent.info_hash.clone())),
                        Err(error) => {
                            claims.release(&*engine, &torrent.info_hash, None, false);
                            return Err(ActionError::Playback {
                                detail: error.sentence,
                            });
                        }
                    }
                }
            };
            Ok(Some(Served {
                chosen,
                url,
                info_hash,
            }))
        })();

        Resolved {
            ticket,
            purpose,
            outcome: outcome.transpose(),
        }
    }
}

impl Host {
    /// Take the Action under the lock: apply it at once, or hand back the
    /// resolving it needs.
    pub(crate) fn plan(&mut self, validated: ValidatedAction) -> Result<Planned, ActionError> {
        if self.closed() && validated.needs_profile() {
            return Err(ActionError::NoProfileOpen);
        }
        // A client doing anything but warming a Title is somebody being there:
        // the unattended count starts again, whatever becomes of the Action.
        if crate::autoplay::attends(&validated) {
            self.unattended = 0;
        }
        // Before the chapter list is consulted: a released torrent's chapter is
        // reopened without the Player being told of it.
        if matches!(
            validated,
            ValidatedAction::NextChapter
                | ValidatedAction::PreviousChapter
                | ValidatedAction::SetChapter { .. }
        ) {
            self.honoured(PlayerControl::Chapters)?;
        }
        let (find, then) = match validated {
            ValidatedAction::PlayStream { chosen, title } => {
                (Find::Chosen(chosen), Then::Play { title: Some(title) })
            }
            ValidatedAction::SwitchStream { replacement } => {
                self.switching()?;
                let video = self.current_video(Control::SwitchStream)?;
                let chosen = replacement.into_chosen(video.clone());
                (Find::Chosen(Box::new(chosen)), Then::Switch { video })
            }
            ValidatedAction::Resume { video } => {
                // The client names only the Video: where it was is the Host's
                // own Watch progress.
                let entry = self.state.watch_for(&video).cloned().ok_or_else(|| {
                    ActionError::NoProgress {
                        video: video.clone(),
                    }
                })?;
                let loaded = self.is_loaded(&video);
                (
                    Find::First(video),
                    Then::Resume {
                        title: entry.title,
                        start: entry.position,
                        loaded,
                    },
                )
            }
            ValidatedAction::PlayUpNext { title } => {
                let (entry, previous) = self.up_next(&title)?;
                let title = Some(entry.title.clone());
                (
                    Find::UpNext(Box::new((entry, previous))),
                    Then::Play { title },
                )
            }
            ValidatedAction::StartStremioCode => {
                return Ok(Planned::Code(Box::new(self.plan_code()?)))
            }
            ValidatedAction::AddAddon(url) => {
                return Ok(Planned::AddAddon(Box::new(self.plan_add_addon(url)?)))
            }
            ValidatedAction::ProfilesOpened => return Ok(self.plan_profiles_opened()),
            ValidatedAction::ChooseProfile { profile, pin } => {
                return self.plan_choice(profile, pin)
            }
            ValidatedAction::SignInStremio(login) => {
                return Ok(Planned::SignIn(Box::new(
                    self.plan_password_sign_in(login)?,
                )))
            }
            ValidatedAction::SaveToLibrary(stub) => {
                let job = self.plan_library(Wish::Save(stub))?;
                return Ok(Planned::Library(Box::new(job)));
            }
            ValidatedAction::RemoveFromLibrary(title) => {
                let job = self.plan_library(Wish::Remove(title))?;
                return Ok(Planned::Library(Box::new(job)));
            }
            ValidatedAction::SetAddonSync(true, profile) => {
                return Ok(Planned::AddonPreview(Box::new(
                    self.plan_addon_sync_on(profile)?,
                )))
            }
            ValidatedAction::NextEpisode => self.plan_step(EpisodeStep::Next)?,
            ValidatedAction::PreviousEpisode => self.plan_step(EpisodeStep::Previous)?,
            other if self.released && self.reopens(&other)? => {
                return Ok(Planned::Resolve(Box::new(self.plan_reopen(other)?)));
            }
            other => return self.apply_now(other).map(Planned::Done),
        };

        let ticket = self.asked.fetch_add(1, Ordering::SeqCst) + 1;
        self.standing = Some(ticket);
        Ok(Planned::Resolve(Box::new(self.job(
            ticket,
            Purpose::Play(then),
            find,
        ))))
    }

    fn job(&self, ticket: u64, purpose: Purpose, find: Find) -> PlayJob {
        PlayJob {
            ticket,
            purpose,
            find,
            view: self.view(),
            engine: self.torrent_engine.clone(),
            claims: self.claims.clone(),
            asked: self.asked.clone(),
        }
    }

    /// A change that opens nothing that has to be found first.
    fn apply_now(&mut self, validated: ValidatedAction) -> Result<Response, ActionError> {
        if matches!(validated, ValidatedAction::SignOutStremio) {
            return self.sign_out();
        }
        let (change, answer) = match self.change(validated)? {
            super::Resolved::Change(change) => (change, None),
            // The one Action that both changes state and answers the client that
            // asked: pairing, where the token goes to the device and the device
            // joining the list goes to every client (#31).
            super::Resolved::Changed { change, answer } => (change, Some(answer)),
            // A fire-and-forget hint queued its read-ahead and owes nobody a
            // Snapshot or an Answer (ADR-0038 §3, #278).
            super::Resolved::Silent => return Ok(Response::silent()),
        };
        self.commit(change, answer)
    }

    fn current_video(&self, control: Control) -> Result<VideoRef, ActionError> {
        self.state
            .playback()
            .chosen()
            .map(|chosen| chosen.now_playing.video.clone())
            .ok_or(ActionError::NothingPlaying { control })
    }

    fn plan_step(&self, step: EpisodeStep) -> Result<(Find, Then), ActionError> {
        self.stepping(step.control())?;
        let Some(playing) = self.state.playback().chosen() else {
            return Err(ActionError::NothingPlaying {
                control: step.control(),
            });
        };
        Ok((
            Find::Step(step, Box::new(playing.now_playing.clone())),
            Then::Play {
                title: self.playing_title(),
            },
        ))
    }

    /// Whether this control, on a released torrent, serves it again — refused
    /// here where the control would be refused anyway.
    fn reopens(&self, action: &ValidatedAction) -> Result<bool, ActionError> {
        let chapter = |step| -> Result<bool, ActionError> {
            self.playing(Control::Chapter)?;
            Ok(self.state.playback().chapter_start(step).is_some())
        };
        Ok(match action {
            ValidatedAction::SetPaused { paused: false } => true,
            ValidatedAction::Seek { .. } => {
                self.playing(Control::Seek)?;
                true
            }
            ValidatedAction::SetAudioTrack { track } => {
                self.playing(Control::AudioTrack)?;
                self.known_track(Control::AudioTrack, TrackKind::Audio, *track)?;
                true
            }
            ValidatedAction::SetSubtitleTrack { track } => {
                self.playing(Control::SubtitleTrack)?;
                if let Some(id) = track {
                    self.known_track(Control::SubtitleTrack, TrackKind::Subtitle, *id)?;
                }
                true
            }
            ValidatedAction::NextChapter => chapter(ChapterStep::Next)?,
            ValidatedAction::PreviousChapter => chapter(ChapterStep::Previous)?,
            ValidatedAction::SetChapter { index } => {
                if *index >= self.state.playback().chapters().len() {
                    self.playing(Control::Chapter)?;
                    return Err(ActionError::UnknownChapter { index: *index });
                }
                chapter(ChapterStep::At { index: *index })?
            }
            _ => false,
        })
    }

    fn plan_reopen(&mut self, action: ValidatedAction) -> Result<PlayJob, ActionError> {
        // Released is only ever set on a Stream; this is a refusal rather than a
        // panic all the same.
        let Some(chosen) = self.state.playback().chosen().cloned() else {
            return Err(ActionError::NothingPlaying {
                control: Control::Pause,
            });
        };
        let purpose = Purpose::Reopen {
            action: Box::new(action),
            stream: self.stream,
            pauses: self.pauses,
        };
        Ok(self.job(0, purpose, Find::Chosen(Box::new(chosen))))
    }

    /// Cancel whatever is being resolved for a client or for Autoplay.
    pub(super) fn cancel_plays(&mut self) {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.standing = None;
        self.advancing = None;
    }

    pub(super) fn play_pending(&self) -> bool {
        self.standing.is_some()
    }

    /// Apply what a job found, if the request it came from still stands. A job
    /// that lost answers quietly, and the torrent it served is let go.
    pub(crate) fn finish(&mut self, resolved: Resolved) -> Result<Response, ActionError> {
        let Resolved {
            ticket,
            purpose,
            outcome,
        } = resolved;
        let newest = self.asked.load(Ordering::SeqCst) == ticket;
        match purpose {
            Purpose::Play(then) => {
                if self.standing == Some(ticket) {
                    self.standing = None;
                }
                match outcome {
                    Some(Ok(served)) if newest => self.finish_play(then, served),
                    Some(Err(error)) if newest => Err(error),
                    lost => Ok(self.discard(lost)),
                }
            }
            Purpose::Reopen {
                action,
                stream,
                pauses,
            } => {
                if stream != self.stream {
                    return Ok(self.discard(outcome));
                }
                if !self.released {
                    // Another control served it again first: this one is now an
                    // ordinary control on an open Stream.
                    self.discard(outcome);
                    return self.apply_now(*action);
                }
                match outcome {
                    Some(Ok(served)) => self.finish_reopen(*action, pauses, served),
                    Some(Err(error)) => Err(error),
                    None => Ok(Response::silent()),
                }
            }
            Purpose::Advance { advance, stream } => {
                let stands = newest
                    && stream == self.stream
                    && self.advancing == Some(advance)
                    && self.autoplay.is_some();
                if self.advancing == Some(advance) {
                    self.advancing = None;
                }
                match outcome {
                    Some(outcome) if stands => Ok(self.finish_advance(outcome)),
                    lost => Ok(self.discard(lost)),
                }
            }
            Purpose::Recover { stream } => {
                let stands = stream == self.stream && self.recovering && !self.released;
                match outcome {
                    Some(outcome) if stands => Ok(self.finish_recovery(outcome)),
                    lost => Ok(self.discard(lost)),
                }
            }
        }
    }

    fn discard(&mut self, outcome: Option<Result<Served, ActionError>>) -> Response {
        if let Some(Ok(Served {
            info_hash: Some(info_hash),
            ..
        })) = outcome
        {
            tracing::debug!("a torrent served for a play that lost is released");
            self.claims.release(
                &*self.torrent_engine,
                &info_hash,
                self.held_torrent.as_ref(),
                true,
            );
        }
        Response::silent()
    }

    pub(super) fn is_loaded(&self, video: &VideoRef) -> bool {
        self.state
            .playback()
            .chosen()
            .is_some_and(|chosen| chosen.now_playing.video == *video)
    }

    fn finish_play(&mut self, then: Then, served: Served) -> Result<Response, ActionError> {
        let change = match then {
            Then::Play { title } => self.open_served(served, title, None)?,
            Then::Resume {
                title,
                start,
                loaded,
            } => {
                // What plays may be this very Video, and have moved on since.
                // Any other starts where it was pressed: a pull may have moved
                // its entry while the Stream was being found (#554).
                let video = &served.chosen.now_playing.video;
                let start = self
                    .state
                    .watch_for(video)
                    .filter(|_| loaded || self.is_loaded(video))
                    .map_or(start, |entry| entry.position);
                self.open_served(served, Some(title), start)?
            }
            // Replace the Stream playing now — or the one whose open failed —
            // at the current Playback position, preserving the Title's Hand pick
            // and playing even if paused (ADR-0044 §3). A failed open has no
            // position of its own, so the Watch progress kept through it says
            // where to start.
            Then::Switch { video } => {
                if self.switching().is_err()
                    || self.current_video(Control::SwitchStream).ok().as_ref() != Some(&video)
                {
                    return Ok(self.discard(Some(Ok(served))));
                }
                let title = self.playing_title();
                let start = self.state.playback().position().or_else(|| {
                    self.state
                        .watch_for(&video)
                        .and_then(|entry| entry.position)
                });
                self.open_served(served, title, start)?.into_switch()
            }
        };
        self.stream += 1;
        self.commit(change, None)
    }

    /// Open a served Stream in the Player, arm the Seek preview for its URL, and
    /// return the [`Change::Play`] every client is told.
    ///
    /// Every path that opens a Stream comes through here, so opening, preview
    /// arming and play-replacement side effects live in one place.
    fn open_served(
        &mut self,
        served: Served,
        title: Option<TitleStub>,
        start: Option<f64>,
    ) -> Result<Change, ActionError> {
        let Served {
            chosen,
            url,
            info_hash,
        } = served;
        if let Some(info_hash) = &info_hash {
            self.claims.keep(info_hash);
        }
        self.open_stream(chosen, url, info_hash, title, start)
    }

    fn finish_reopen(
        &mut self,
        action: ValidatedAction,
        pauses: u64,
        served: Served,
    ) -> Result<Response, ActionError> {
        let held = self.state.playback();
        let position = held.position();
        let mut pick = None;
        let start = match &action {
            // A finished Stream has no position left to hold, and reopening at
            // its end would end it again at once, so it starts over (ADR-0042 §3).
            ValidatedAction::SetPaused { .. } if held.has_ended() => None,
            // The reopen is the seek: the Player is opened where the seek lands.
            ValidatedAction::Seek { target } => {
                Some(target.landing(position.unwrap_or(0.0), held.duration()))
            }
            ValidatedAction::NextChapter => held.chapter_start(ChapterStep::Next),
            ValidatedAction::PreviousChapter => held.chapter_start(ChapterStep::Previous),
            ValidatedAction::SetChapter { index } => {
                held.chapter_start(ChapterStep::At { index: *index })
            }
            ValidatedAction::SetAudioTrack { track } => {
                pick = Some((Change::SetAudioTrack(*track), Telling::AudioTrack(*track)));
                position
            }
            ValidatedAction::SetSubtitleTrack { track } => {
                pick = Some((
                    Change::SetSubtitleTrack(*track),
                    Telling::SubtitleTrack(*track),
                ));
                position
            }
            _ => position,
        };
        let title = self.playing_title();
        let reopened = self.open_served(served, title, start)?;
        // The pick is recorded on the Stream as the owner saw it, with the
        // Track's language known, before the reopen's fresh session replaces it:
        // the Host chooses a reopened Stream's Tracks again from its first
        // report, and a Hand pick that lost its language would be chosen over
        // (ADR-0041).
        let telling = match pick {
            Some((pick, telling)) => {
                self.commit(pick, None)?;
                Some(telling)
            }
            None => None,
        };
        // A pause pressed while the engine was answering holds. A refusal costs
        // nothing the next report would not correct.
        if self.pauses != pauses {
            let _ = self.told(Telling::Pause(true));
        }
        // The Player is already opening; a refusal here costs nothing, because
        // the Host's choice from the reopened Stream's own Tracks follows.
        if let Some(telling) = telling {
            let _ = self.told(telling);
        }
        self.commit(reopened, None)
    }

    /// The countdown ran out: start resolving the next episode, as
    /// `next_episode` would. It takes no number of its own, so it never beats a
    /// client's play.
    pub(super) fn plan_advance(&mut self) -> Result<PlayJob, ActionError> {
        let (find, _) = self.plan_step(EpisodeStep::Next)?;
        self.advances += 1;
        self.advancing = Some(self.advances);
        let purpose = Purpose::Advance {
            advance: self.advances,
            stream: self.stream,
        };
        Ok(self.job(self.asked.load(Ordering::SeqCst), purpose, find))
    }

    fn finish_advance(&mut self, outcome: Result<Served, ActionError>) -> Response {
        let pending = self.autoplay.take();
        let opened = outcome.and_then(|served| {
            let title = self.playing_title();
            let change = self.open_served(served, title, None)?;
            self.stream += 1;
            self.commit(change, None)
        });
        match opened {
            Ok(response) => {
                // The Host played this one and no client asked for it: it is
                // one more episode nobody has touched.
                self.unattended += 1;
                return response;
            }
            // Continuity found nothing: the Host says so and holds the ended
            // state, and the clients offer the Streams picker.
            Err(error) => {
                self.autoplay = pending
                    .map(|pending| pending.no_stream(super::countdown::refusal_detail(&error)));
            }
        }
        self.revision += 1;
        Response::changed(vec![self.snapshot()], None)
    }

    /// What the Torrent engine's exit means for the Stream open, if it is a
    /// torrent that is: the engine is restarted once, and a second exit during
    /// the same Stream ends it (ADR-0042 §5). The restart is a reopen at the
    /// position the Host holds; until it is applied the Player, which still
    /// holds the dead URL, is not read.
    ///
    /// An exit while nothing is held is not this Stream's business: the next
    /// serve starts the engine as on first use. A Stream that `Ended` holds its
    /// torrent but is not being read, so it is not restarted either.
    pub(super) fn recover_from_engine_exit(&mut self) -> (Option<Snapshot>, Option<PlayJob>) {
        let open = matches!(
            self.state.playback().state(),
            PlaybackState::Opening | PlaybackState::Playing | PlaybackState::Paused
        );
        if self.held_torrent.is_none() || self.released || !open {
            return (None, None);
        }
        if self.engine_restarted {
            tracing::warn!("the torrent engine exited a second time during this Stream");
            let snapshot = self.end_with_failure(super::ENGINE_STOPPED_TWICE.to_owned());
            return (Some(snapshot), None);
        }
        let Some(chosen) = self.state.playback().chosen().cloned() else {
            return (None, None);
        };

        tracing::warn!("the torrent engine exited; restarting it once and reopening the Stream");
        let preferences = self.state.preferences();
        self.tell_torrent_limits(preferences.stream_buffer(), preferences.torrent_cache());
        self.engine_restarted = true;
        self.recovering = true;
        self.give_up.clear();
        let purpose = Purpose::Recover {
            stream: self.stream,
        };
        let job = self.job(0, purpose, Find::Chosen(Box::new(chosen)));
        self.say_finding();
        self.revision += 1;
        (Some(self.snapshot()), Some(job))
    }

    /// The engine has not said anything yet: every client is told it is finding
    /// the torrent.
    fn say_finding(&mut self) {
        let finding = TorrentStatus {
            phase: TorrentPhase::Finding,
            peers: 0,
            rate: 0,
        };
        if self.state.set_torrent_status(finding) {
            self.torrent_status_at = Some(self.clock.now_millis());
        }
    }

    fn finish_recovery(&mut self, outcome: Result<Served, ActionError>) -> Response {
        let paused = self.state.playback().state() == PlaybackState::Paused;
        let position = self.state.playback().position();
        let title = self.playing_title();
        let reopened = outcome
            .and_then(|served| self.open_served(served, title, position))
            .and_then(|change| self.commit(change, None));
        if let Err(error) = reopened {
            let sentence = match error {
                ActionError::Playback { detail } => detail,
                other => other.to_string(),
            };
            let snapshot = self.end_with_failure(sentence);
            return Response::changed(vec![snapshot], None);
        }
        // The count is the Stream's, and reopening it is not a new Stream.
        self.engine_restarted = true;
        if paused {
            // The pause property outlives a load: the Player holds the picture on
            // its first frame, as the owner left it.
            let _ = self.player.tell(Telling::Pause(true));
        }
        self.say_finding();
        self.revision += 1;
        Response::changed(vec![self.snapshot()], None)
    }
}

/// The read-only finding of a Stream, on a view and outside the change lock.
impl HostView {
    /// The first candidate this Host can play for a Video, asked of every
    /// configured Addon that answers for it, in the configured order — the rule
    /// `FindStreams` asks every Addon by, folded to the one a Host that is
    /// opening a Stream itself needs (a resume, ADR-0015). The Addon that
    /// supplied the Title is not asked for by name: it may have been removed or
    /// switched off since, and a Video's id is the same wherever it is asked. A
    /// TMDB-keyed Video reaches each Addon in that Addon's spelling
    /// (ADR-0020). `superseded` stops the asking once nobody wants the answer.
    pub(super) fn first_playable(
        &self,
        video: &VideoRef,
        superseded: &dyn Fn() -> bool,
    ) -> Option<ChosenStream> {
        for asked in self.asks_for(STREAM, video) {
            let Some(requested) = asked.requested else {
                continue;
            };
            if superseded() {
                break;
            }
            // An Addon that cannot answer is one Addon with nothing, and the
            // next is still asked (ADR-0010's rule for a search).
            let Ok(streams) = self.provider().streams(&asked.addon, &requested) else {
                continue;
            };
            if let Some(candidate) = streams
                .iter()
                .find_map(|stream| playable(video, asked.addon.id(), stream))
            {
                return Some(candidate);
            }
        }

        None
    }

    /// The Stream to play for an Up next: the Addon that streamed the Video
    /// before it, and the same `bingeGroup` where that Addon still offers one,
    /// and otherwise that Addon's first playable candidate (ADR-0012,
    /// ADR-0014). Where continuity has nothing, the refusal is the one the
    /// client opens the Streams picker for (#276).
    fn up_next_stream(
        &self,
        entry: &ContinueEntry,
        previous: &WatchProgress,
    ) -> Result<ChosenStream, ActionError> {
        let refused = |detail: String| ActionError::NoUpNextStream { detail };
        let video = VideoRef::parse(entry.title.r#type(), &entry.video.id)
            .map_err(|error| refused(error.to_string()))?;
        let Some(stream_addon) = previous.stream_addon.as_ref() else {
            return Err(refused(format!(
                "the Host does not know which Addon streamed {}/{}",
                previous.video.r#type, previous.video.id
            )));
        };

        self.stream_by_continuity(stream_addon, previous.binge_group.as_deref(), &video)
            .map_err(refused)
    }

    /// The Stream one step from `playing` in the direction `step` names, or why
    /// the Host will not open one.
    fn adjacent_episode(
        &self,
        step: EpisodeStep,
        playing: &NowPlaying,
    ) -> Result<ChosenStream, ActionError> {
        let refused = |detail: String| step.refusal(detail);

        let neighbour = self.neighbour_video(step, &playing.video)?;
        let video = VideoRef::parse(&playing.video.r#type, &neighbour.id)
            .map_err(|error| refused(error.to_string()))?;

        // The neighbour is played from the Addon already playing, so that the
        // release continues: another Addon's candidates would be a different set
        // of releases, which is not "the episode beside what is playing".
        self.stream_by_continuity(&playing.addon, playing.binge_group.as_deref(), &video)
            .map_err(refused)
    }

    /// The neighbouring `Video` standing beside `from` in the direction `step`
    /// names, keeping its name, still (`thumbnail`), and `air_date` — or why
    /// the Host finds none.
    ///
    /// `from` must be an episode of a series — a reading of the id's own
    /// shape, never of the Title's `type`. Where the Video is an Addon's, the
    /// Host asks the Addons that answer `meta` for its Title, in the order they
    /// were configured, for the list that still holds `from`, and the Video
    /// standing beside it in the Host's series order is returned; where the
    /// Video is TMDB's — a TMDB-first series' episode — the list is TMDB's own,
    /// the one the client is looking at, whose numbering the Addons may not
    /// share (ADR-0020's known hazard). That order is numbered seasons
    /// ascending, episodes within each season, then the specials, and no step
    /// crosses between the numbered seasons and the specials (ADR-0039).
    pub(super) fn neighbour_video(
        &self,
        step: EpisodeStep,
        from: &VideoRef,
    ) -> Result<Video, ActionError> {
        let refused = |detail: String| step.refusal(detail);

        match tmdb::video_id(&from.r#type, &from.id) {
            Some(video) => self
                .tmdb_neighbour_video(step, video)
                .ok_or_else(|| refused(format!("TMDB lists no episode {} {}", step.side(), from))),
            None => {
                let title_id = episode_title(step, from)?;
                let asked = TitleRef::parse(&from.r#type, &title_id)
                    .map_err(|error| refused(error.to_string()))?;

                // The Title's Videos come from the first Addon that answers `meta` for
                // it and still lists the Video playing, and *that* list decides what
                // stands beside it — whether or not anything does. Two Addons can
                // number a series differently (ADR-0020), so only the list that
                // contains the Video playing is known to put the right one next to it.
                let requested_meta = ResourceRequest::new(META, &from.r#type, &title_id);
                let mut neighbour = None;
                for addon in self.addons().iter().filter(|addon| addon.is_enabled()) {
                    if !addon.manifest().answers(&requested_meta) {
                        continue;
                    }
                    let Ok(title) = self.fetch_title(addon, &asked, &requested_meta) else {
                        continue;
                    };
                    // Only the list that still holds the Video playing is known
                    // to put the right one beside it; a list that does not hold
                    // it has nothing to say about it.
                    if !title.videos.iter().any(|video| video.id == from.id) {
                        continue;
                    }
                    neighbour = step.neighbour(&title.videos, &from.id).cloned();
                    break;
                }

                neighbour.ok_or_else(|| {
                    refused(format!(
                        "no Addon lists an episode {} {}",
                        step.side(),
                        from
                    ))
                })
            }
        }
    }

    /// The Video standing beside what is playing in TMDB's own episodes, in the
    /// direction `step` names — or nothing where TMDB lists none, the Video is
    /// a film, this Host cannot read the list, or the step would cross into the
    /// specials (ADR-0020, ADR-0039 §2).
    pub(super) fn tmdb_neighbour_video(
        &self,
        step: EpisodeStep,
        video: tmdb::TmdbVideo,
    ) -> Option<Video> {
        let at = video.at?;
        let id = tmdb::video_spelling(video.id, Some(at));
        // Read the Title cache before TMDB so Autoplay and episode steps work
        // from the kept copy, even offline or during a TMDB outage (ADR-0048).
        // At the end of a cached list (which may be stale), ask TMDB instead of
        // assuming there is no next episode; if TMDB does not answer, the
        // cached answer (`None`) stands.
        let cached = self.kept_tmdb_title(video.id, video.kind);
        if let Some(ref cached) = cached {
            if let Some(neighbour) = step.neighbour(&cached.title.videos, &id) {
                return Some(neighbour.clone());
            }
        }

        let read = self.read_discovered(video.id, video.kind, None).ok()?;

        step.neighbour(&read.title.videos, &id).cloned()
    }

    /// A playable Stream for `video` by continuity from `stream_addon` and
    /// `binge_group`: that Addon's candidate with the same `bingeGroup` where
    /// one was named, else that Addon's first playable candidate (ADR-0012,
    /// ADR-0014).
    ///
    /// A different Addon is not a substitute for one that is still enabled:
    /// continuing a release is continuity rather than a second ranking.
    pub(super) fn stream_by_continuity(
        &self,
        stream_addon: &AddonId,
        binge_group: Option<&str>,
        video: &VideoRef,
    ) -> Result<ChosenStream, String> {
        // An Addon that was removed or switched off since it streamed the
        // previous Video cannot be continued from, and is not a reason to stop:
        // the first enabled Addon with a Stream for the Video plays it.
        let Some(addon) = self
            .addons()
            .iter()
            .find(|addon| addon.id() == stream_addon && addon.is_enabled())
        else {
            return self
                .first_playable(video, &|| false)
                .ok_or_else(|| format!("no enabled Addon offers a Stream for {video}"));
        };
        let requested = self
            .ask_of(addon, STREAM, video)
            .ok_or_else(|| format!("{stream_addon} has nothing for {video}"))?;
        let streams = self
            .provider()
            .streams(addon, &requested)
            .map_err(|error| error.to_string())?;

        let same_release = binge_group
            .and_then(|group| {
                streams
                    .iter()
                    .find(|stream| stream.binge_group.as_deref() == Some(group))
            })
            .and_then(|stream| playable(video, stream_addon, stream));

        same_release
            .or_else(|| {
                streams
                    .iter()
                    .find_map(|stream| playable(video, stream_addon, stream))
            })
            .ok_or_else(|| format!("no candidate for {video} is one this Host can play"))
    }
}
