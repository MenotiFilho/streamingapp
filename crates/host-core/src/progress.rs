//! Watch progress, and the Continue watching row built from it.
//!
//! **Watch progress** is where the Host is in a Video: the position it last
//! wrote down, how long the Stream was, whether the Video counts as watched, and
//! when it wrote that down. It is recorded from the position the Host already
//! publishes — the Player is sampled, and what it reports is folded in — and it
//! is stored, so a Host that is killed mid-Stream comes back knowing where it
//! was. Playback itself is not stored (ADR-0013): what survives is the progress,
//! not the Stream.
//!
//! **Continue watching** is what a client sees of it: one [`ContinueEntry`] per
//! Title, carrying the Video that Title played last — the card — and enough of
//! its Title to draw it without opening anything (#273). A Title is a client's
//! own business (ADR-0005), so the Host is *told* which Title a Video belongs to
//! rather than working it out from an Addon — so an entry whose Addon has since
//! been removed or switched off stays listed, drawn like any other, and is
//! played through whichever enabled Addon has a Stream for it.
//!
//! ## Finished is a moment, not a state
//!
//! A Video counts as watched when playback reaches its end *or* stops inside
//! its tail: from the last chapter where that is plausibly the credits, and
//! otherwise in the last [`FINISHED_FRACTION`] of it ([`finished`]). Credits
//! last minutes, and a film left in them is finished by any account. Autoplay is
//! another question: it counts down only once the Stream has ended.

use serde::{Deserialize, Serialize};

use crate::addon::{AddonId, MAX_STRING_LEN};
use crate::meta::{next_video, Video};
use crate::playback::Chapter;
use crate::request::{TitleRef, VideoRef};
use crate::title_cache::{CachedTitle, TitleProbe};

/// The least of a Stream's end that counts as finishing it, in seconds: a
/// Stream killed just before mpv would say it ended has been watched.
pub const FINISHED_MIN_TAIL: f64 = 30.0;

/// The most, in seconds: long credits run about ten minutes, and further out
/// than that a very long film still has story to resume.
pub const FINISHED_MAX_TAIL: f64 = 600.0;

/// The share of a Stream taken as its tail when no chapter says where the
/// credits start: about a minute of a 22-minute episode, six of a two-hour film.
pub const FINISHED_FRACTION: f64 = 0.05;

/// A last chapter is plausibly the credits only if it starts within this share
/// of the Stream's end: wide enough for a film's credits, too narrow for the
/// last act.
pub const CREDITS_WINDOW: f64 = 0.10;

/// How far playback must move before the stored position is rewritten.
///
/// The Player is sampled four times a second, and every one of those is a
/// position the Host publishes; a store write four times a second would be a
/// database ground down by its own player. Five seconds is finer than a resume
/// point needs to be and coarse enough that an unclean exit loses at most that
/// much — which is the trade #29's checklist is about.
pub const PROGRESS_EVERY: f64 = 5.0;

/// The Title a client was reading when it pressed play, as the client sends it
/// back: the raw shape, judged by [`TitleStub::parse`] before anything stores it.
///
/// A Title is the client's own (ADR-0005): the Host was not asked for it, it is
/// not in the Stream, and the Addon that supplied it is not necessarily the one
/// the Stream came from. So the client that opened it hands back the least of it
/// a card is drawn from, and the Host keeps that rather than re-asking an Addon
/// — which is also what lets Continue watching work with no network at all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TitleCard {
    /// The Addon the client opened the Title from, or `None` for a Discovered
    /// Title: one TMDB named and no Addon did, which has no Addon to judge a
    /// removal against (ADR-0020). Held as an `AddonId`, which is the type that
    /// judges it, so a card can only ever name a real one.
    pub addon: Option<AddonId>,
    /// The id the Addon indexes the Title by: `tt0903747` for its episodes too.
    pub id: String,
    /// The Title's content type: `movie`, `series`, …
    #[serde(rename = "type")]
    pub r#type: String,
    /// What the Title is called.
    pub name: String,
    /// The Title's poster, where the Addon gave one.
    pub poster: Option<String>,
    /// The Title's backdrop, where the Addon gave one. Continue watching draws
    /// 16:9 cards, and the poster beside it is portrait.
    pub background: Option<String>,
    /// The Title's wordmark, where the Addon or TMDB gave one. Continue
    /// watching Wide cards and the Opening surface draw it offline
    /// (ADR-0044 §7).
    #[serde(default)]
    pub logo: Option<String>,
}

/// The least of a Title a Continue watching card is drawn from — judged.
///
/// Valid by construction: [`TitleStub::parse`] is the only way to make one, and
/// it refuses a Title whose type and id are not ones a request could name. The
/// words are bounded the way every word that travels to a client is: a name too
/// long to hold falls back to the id, and a poster, backdrop or logo that is
/// not one is dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "TitleCard")]
pub struct TitleStub {
    addon: Option<AddonId>,
    id: String,
    #[serde(rename = "type")]
    r#type: String,
    name: String,
    poster: Option<String>,
    background: Option<String>,
    #[serde(default)]
    logo: Option<String>,
}

impl TryFrom<TitleCard> for TitleStub {
    type Error = crate::request::InvalidTitleRef;

    fn try_from(card: TitleCard) -> Result<Self, Self::Error> {
        Self::parse(&card)
    }
}

impl TitleStub {
    /// The stub for a card, or why the Title it names is not one the Host will
    /// key anything by.
    pub fn parse(card: &TitleCard) -> Result<Self, crate::request::InvalidTitleRef> {
        let title = TitleRef::parse(&card.r#type, &card.id)?;

        Ok(Self {
            addon: card.addon.clone(),
            id: title.id,
            r#type: title.r#type,
            name: held(&card.name).unwrap_or_else(|| card.id.clone()),
            poster: held(card.poster.as_deref().unwrap_or_default()),
            background: held(card.background.as_deref().unwrap_or_default()),
            logo: held(card.logo.as_deref().unwrap_or_default()),
        })
    }

    /// The Addon the Title came from — what a removed Addon is judged against —
    /// or `None` for a Discovered Title, which none supplied (ADR-0020).
    pub fn addon(&self) -> Option<&AddonId> {
        self.addon.as_ref()
    }

    /// The id the Addon indexes the Title by.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The Title's content type: `movie`, `series`, …
    pub fn r#type(&self) -> &str {
        &self.r#type
    }

    /// What the Title is called — the id, where the name could not be held.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The Title's poster, where it had one the Host will hold.
    pub fn poster(&self) -> Option<&str> {
        self.poster.as_deref()
    }

    /// The Title's backdrop, where it had one the Host will hold: the 16:9 art
    /// Continue watching draws, where the poster beside it is portrait.
    pub fn background(&self) -> Option<&str> {
        self.background.as_deref()
    }

    /// The Title's wordmark, where it had one the Host will hold: drawn on
    /// Continue watching Wide cards and on the Opening surface offline
    /// (ADR-0044 §7).
    pub fn logo(&self) -> Option<&str> {
        self.logo.as_deref()
    }
}

/// One Video's Watch progress, as the Host stores it.
///
/// Keyed by the Video — one entry per Video, and the unit the spec names for it
/// — and carrying the Title it belongs to so Continue watching can draw the
/// Title's card without opening anything. `updated_at` is not published: it is
/// what orders the card that Title shows and what #30's merge resolves two
/// writes by, not something a client reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WatchProgress {
    /// The Video this is progress in, by the type and id it is keyed by.
    pub video: VideoRef,
    /// The Title it belongs to, for the card.
    pub title: TitleStub,
    /// Where to resume, in seconds from the Stream's start.
    pub position: Option<f64>,
    /// How long the Stream is, where the Stream said — a live Stream does not.
    pub duration: Option<f64>,
    /// Whether the Video counts as watched ([`finished`]).
    pub watched: bool,
    /// The Addon whose Stream was playing this Video, where one played it.
    ///
    /// Read back by Playing Up next, which continues the release: the Addon and
    /// the `bingeGroup` are what make the Up next the same release rather than
    /// an unrelated candidate (ADR-0012, ADR-0014). `None` for an entry written
    /// before this field existed and for a position merged in from the Stremio
    /// account, neither of which saw a Stream.
    pub stream_addon: Option<AddonId>,
    /// The release the Stream was binge-grouped by, where its Addon said — the
    /// other half of the continuity Playing Up next continues.
    pub binge_group: Option<String>,
    /// Whether the owner removed the Title from Continue watching with this
    /// write (ADR-0051). Only the Title's newest entry says it, and the next
    /// play writes a newer one.
    #[serde(default)]
    pub dismissed: bool,
    /// When this was last written, in milliseconds since the Unix epoch.
    pub updated_at: i64,
}

impl WatchProgress {
    /// A Video just started at `position`: nothing is known about the new Stream
    /// yet, so the duration starts out unknown and arrives with the Player's
    /// first report, and the Video is not watched until it finishes again.
    pub fn starting(video: VideoRef, title: TitleStub, position: Option<f64>, at: i64) -> Self {
        Self {
            video,
            title,
            position,
            duration: None,
            watched: false,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at: at,
        }
    }

    /// The same entry, with the Stream it is playing chosen from `addon` and
    /// binge-grouped as `binge_group`: what Playing Up next continues from.
    #[must_use]
    pub fn streamed_by(mut self, addon: AddonId, binge_group: Option<String>) -> Self {
        self.stream_addon = Some(addon);
        self.binge_group = binge_group;
        self
    }

    /// The same entry with where playback is now, as the Host's own record has
    /// it. A duration the Host does not know yet leaves the one that was known;
    /// `watched` never goes back on its own — only a fresh start unmarks it.
    pub fn playing(
        &self,
        position: Option<f64>,
        duration: Option<f64>,
        chapters: &[Chapter],
        at: i64,
    ) -> Self {
        let position = position.or(self.position);
        let duration = duration.or(self.duration);
        let watched = self.watched
            || position
                .zip(duration)
                .is_some_and(|(at, of)| finished(at, of, chapters));

        Self {
            video: self.video.clone(),
            title: self.title.clone(),
            position,
            duration,
            watched,
            stream_addon: self.stream_addon.clone(),
            binge_group: self.binge_group.clone(),
            dismissed: self.dismissed,
            updated_at: at,
        }
    }

    /// Whether this write is worth making: the entry is new, the Video just
    /// finished, or playback has moved [`PROGRESS_EVERY`] seconds since the last
    /// write. A tick that moved a quarter of a second is not one.
    pub fn worth_writing(&self, stored: &Self) -> bool {
        if self.watched != stored.watched || self.duration != stored.duration {
            return true;
        }

        match (self.position, stored.position) {
            (Some(now), Some(then)) => (now - then).abs() >= PROGRESS_EVERY,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }

    /// The entry as every client is told it.
    pub fn resume_entry(&self) -> ResumeEntry {
        ResumeEntry {
            video: Video::keyed(&self.video.id),
            title: self.title.clone(),
            position: self.position,
            duration: self.duration,
            watched: self.watched,
            aliases: Vec::new(),
        }
    }

    /// The Title's Continue watching card, where this entry is the Video the
    /// Title played last.
    pub fn continue_entry(&self) -> ContinueEntry {
        ContinueEntry {
            video: Video::keyed(&self.video.id),
            title: self.title.clone(),
            position: self.position,
            duration: self.duration,
            watched: self.watched,
            up_next: false,
            aliases: Vec::new(),
        }
    }
}

/// Whether a Stream at `position` of `duration`, marked into `chapters`, has
/// been watched. An empty list is a Stream whose chapters nobody knows.
pub fn finished(position: f64, duration: f64, chapters: &[Chapter]) -> bool {
    // A lone chapter is the whole Stream, whatever it is called.
    let credits = match chapters {
        [_, .., last] => Some(last.time)
            .filter(|&start| start >= duration * (1.0 - CREDITS_WINDOW) && start < duration),
        _ => None,
    };
    let tail = credits.map_or(duration * FINISHED_FRACTION, |start| duration - start);

    duration > 0.0 && position + tail.clamp(FINISHED_MIN_TAIL, FINISHED_MAX_TAIL) >= duration
}

/// Whether a Title's card has left the row because there is nothing after the
/// Video played last: a caught-up series, watched by its TMDB record from now on
/// (ADR-0038 §5, #277).
///
/// A cached list that does not hold the finished Video proves nothing, so it is
/// not caught-up: the finished Video still stands as the card until the Title is
/// read (#274).
pub(crate) fn caught_up(progress: &[WatchProgress], cached: &[CachedTitle]) -> bool {
    let Some(card) = progress.iter().max_by_key(|entry| entry.updated_at) else {
        return false;
    };
    if !card.watched || card.title.r#type() != "series" {
        return false;
    }
    let Some(videos) = cached_videos(cached, card) else {
        return false;
    };

    next_video(videos, &card.video.id).is_none()
}

/// One Video with Watch progress, as every client is told it: a card's worth of
/// the Video and its Title, and where it was left.
///
/// One per Video, which is the unit Watch progress is kept in. The Continue
/// watching row is not this list: it is one card per Title, drawn by
/// [`continue_watching`] below (#273).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResumeEntry {
    /// The Video, named by the id it is keyed by and the season and episode that
    /// id carries.
    pub video: Video,
    /// The Title it belongs to, enough to draw a card without opening it.
    pub title: TitleStub,
    /// Where it was left, in seconds from the Stream's start, or `None` where
    /// playback never got far enough to say.
    pub position: Option<f64>,
    /// How long the Stream is, where it said.
    pub duration: Option<f64>,
    /// Whether the Video counts as watched ([`finished`]).
    pub watched: bool,
    /// Other whole-title ids linked to this entry's Title (for example, `tt...`
    /// for a `tmdb:<id>` entry, or `tmdb:<id>` for a legacy entry awaiting #418).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

/// One Title on Continue watching, as every client is told it: the Title's card
/// — the Video it played last, or that Video's Up next once it is finished —
/// with the Title it belongs to, and where the card's Video was left.
///
/// One per Title, never one per Video: watching six episodes of a series is six
/// Watch progress entries and one card (#273). Which Video is the card, and
/// whether the Title is on the row at all, is [`continue_watching`]'s decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContinueEntry {
    /// The card's Video — the one the Title played last, or its Up next — named
    /// as every Video is.
    pub video: Video,
    /// The Title it belongs to, enough to draw a card without opening it.
    pub title: TitleStub,
    /// Where the card's Video was left, in seconds from the Stream's start, or
    /// `None` where playback never got far enough to say.
    pub position: Option<f64>,
    /// How long the card's Video is, where it said.
    pub duration: Option<f64>,
    /// Whether the card's Video counts as watched ([`finished`]).
    pub watched: bool,
    /// Whether the card's Video is the Title's Up next rather than the Video it
    /// played last. An Up next has no progress of its own unless it was already
    /// partly watched, and it is the Video a Title opened from this card is
    /// anchored on (#274, #275).
    pub up_next: bool,
    /// Other whole-title ids linked to this entry's Title (for example, `tt...`
    /// for a `tmdb:<id>` entry, or `tmdb:<id>` for a legacy entry awaiting #418).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

/// The Continue watching row: one [`ContinueEntry`] per Title, the Title's card
/// being the Video it played last, or that Video's Up next once it is finished,
/// most recently played first.
///
/// Titles are grouped by type plus id, the way the Title stub carries them; the
/// same series reached under two keys is two Titles and therefore two cards,
/// which is accepted (ADR-0020's hazard).
///
/// `cached` is the Host's cached Titles, and their lists of Videos are what Up
/// next is worked out from — so the row is right offline and after a restart
/// (#274, ADR-0038). A finished Video whose Title is not cached stays on the row
/// marked watched; once the Title is cached the next Snapshot moves it on.
///
/// A card leaves the row when there is nothing left to continue: a finished
/// film; a series whose finished Video is the last of its numbered episodes or
/// has nothing listed after it; a finished special with no special after it.
/// Watch progress itself is always kept.
pub fn continue_watching(progress: &[WatchProgress], cached: &[CachedTitle]) -> Vec<ContinueEntry> {
    let mut cards: Vec<&WatchProgress> = Vec::new();
    for entry in progress {
        match cards.iter_mut().find(|card| same_title(card, entry)) {
            // The latest write is the Title's card. A tie keeps the entry held
            // first, and the list the Host holds is already newest first.
            Some(card) if entry.updated_at > card.updated_at => *card = entry,
            Some(_) => {}
            None => cards.push(entry),
        }
    }

    cards.sort_by_key(|card| std::cmp::Reverse(card.updated_at));

    let mut entries = Vec::new();
    for card in cards {
        if card.dismissed || is_finished_film(card) {
            continue;
        }
        // A Video still being watched is the card, whatever comes after it.
        if !card.watched {
            entries.push(card.continue_entry());
            continue;
        }

        // A finished Video moves the card on to its Up next in the Title's own
        // cached list (ADR-0039). No cached list is "not known yet", so the
        // finished Video stays; a cached list with nothing after it is a series
        // with nothing left to continue, and the card leaves the row.
        let Some(videos) = cached_videos(cached, card) else {
            entries.push(card.continue_entry());
            continue;
        };
        let Some(next) = next_video(videos, &card.video.id) else {
            continue;
        };
        entries.push(up_next_entry(card, next, progress));
    }
    for entry in &mut entries {
        fill_art(&mut entry.title, cached);
    }
    entries
}

/// A Title taken into Watch progress with no logo or backdrop draws those its
/// cached copy holds, and a logo is asked at the size drawn. Only what is
/// published: the stored entry is not rewritten (#540).
pub(crate) fn fill_art(title: &mut TitleStub, cached: &[CachedTitle]) {
    let probe = TitleProbe::from_stub(title);
    let newest = |art: fn(&crate::meta::Title) -> &Option<String>| {
        cached
            .iter()
            .filter(|held| held.names(&probe) && art(&held.title).is_some())
            .max_by_key(|held| held.read_at)
            .and_then(|held| art(&held.title).clone())
    };
    if title.logo.is_none() {
        title.logo = newest(|held| &held.logo);
    }
    if title.background.is_none() {
        title.background = newest(|held| &held.background);
    }
    title.logo = title.logo.take().map(crate::tmdb::drawn_logo);
}

/// The write that takes a Title off the row: its newest entry, rewound and
/// dismissed. `None` where the Title has no entry at all.
pub(crate) fn dismissal(
    progress: &[WatchProgress],
    title: &TitleRef,
    now: i64,
) -> Option<WatchProgress> {
    let mut entry = newest(progress, title)?.clone();
    entry.updated_at = now.max(entry.updated_at + 1);
    entry.position = None;
    entry.dismissed = true;
    Some(entry)
}

/// The write that marks a card's Video watched. It becomes the Title's newest
/// entry, so the row moves on from it as it does from any finished Video. A
/// Video never played takes the Stream of the one before it, which is what
/// Playing Up next continues.
pub(crate) fn marked_watched(
    progress: &[WatchProgress],
    title: &TitleRef,
    card: &ContinueEntry,
    now: i64,
) -> Option<WatchProgress> {
    let previous = newest(progress, title)?;
    let video = VideoRef::parse(&previous.video.r#type, &card.video.id).ok()?;
    let at = now.max(previous.updated_at + 1);
    let mut entry = progress
        .iter()
        .find(|entry| entry.video == video)
        .cloned()
        .unwrap_or_else(|| {
            let mut entry = WatchProgress::starting(video, previous.title.clone(), None, at);
            entry.stream_addon = previous.stream_addon.clone();
            entry.binge_group = previous.binge_group.clone();
            entry
        });
    entry.position = None;
    entry.watched = true;
    entry.dismissed = false;
    entry.updated_at = at;
    Some(entry)
}

/// The Title's latest write.
fn newest<'a>(progress: &'a [WatchProgress], title: &TitleRef) -> Option<&'a WatchProgress> {
    progress
        .iter()
        .filter(|entry| names(&entry.title, &title.r#type, &title.id))
        .max_by_key(|entry| entry.updated_at)
}

/// The Videos of the cached Title a card names, where the cache holds one that
/// lists the card's own Video.
///
/// The newest matching copy is the truth where the cache holds the same Title
/// under two keys. A copy that does not list the Video cannot say what follows
/// it, so it is not used and the card falls back to the finished Video as
/// watched — an answer that is never wrong, only briefly behind (#274).
fn cached_videos<'a>(cached: &'a [CachedTitle], card: &WatchProgress) -> Option<&'a [Video]> {
    let probe = TitleProbe::from_stub(&card.title);
    cached
        .iter()
        .filter(|held| held.names(&probe))
        .filter(|held| {
            held.title
                .videos
                .iter()
                .any(|video| video.id == card.video.id)
        })
        .max_by_key(|held| held.read_at)
        .map(|held| held.title.videos.as_slice())
}

/// The card a finished Video moves on to: its Up next, carrying that Video's own
/// Watch progress where it was already partly watched (#274).
fn up_next_entry(card: &WatchProgress, video: &Video, progress: &[WatchProgress]) -> ContinueEntry {
    let watched = progress
        .iter()
        .find(|entry| entry.video.id == video.id && entry.video.r#type == card.video.r#type);

    ContinueEntry {
        video: video.clone(),
        title: card.title.clone(),
        position: watched.and_then(|entry| entry.position),
        duration: watched.and_then(|entry| entry.duration),
        watched: watched.is_some_and(|entry| entry.watched),
        up_next: true,
        aliases: Vec::new(),
    }
}

/// Whether two entries name the same Title: type plus id, as the stub carries
/// the identity a row groups by.
pub(crate) fn same_title(one: &WatchProgress, other: &WatchProgress) -> bool {
    one.title.r#type() == other.title.r#type() && one.title.id() == other.title.id()
}

/// Whether a title stub names the type and id a reference names — the same
/// identity [`same_title`] groups by, for a caller holding a reference rather
/// than a second stub.
pub(crate) fn names(title: &TitleStub, r#type: &str, id: &str) -> bool {
    title.r#type() == r#type && title.id() == id
}

/// Whether this entry is a film that has been watched through: nothing is left
/// to continue, so it leaves the row while its Watch progress stays (#273).
fn is_finished_film(entry: &WatchProgress) -> bool {
    entry.watched && entry.title.r#type() == "movie"
}

/// A word a client sent, kept only where it is one the Host will hold and
/// publish: non-empty, short enough, and free of control characters.
fn held(word: &str) -> Option<String> {
    if word.is_empty() || word.len() > MAX_STRING_LEN || word.chars().any(char::is_control) {
        return None;
    }
    Some(word.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_refuses_a_stub_that_parse_refuses() {
        let stub = serde_json::from_str::<TitleStub>(
            r#"{"addon":null,"id":"","type":"movie","name":"One","poster":null,"background":null}"#,
        );
        assert!(stub.is_err());
    }
    use crate::meta::{Title, TitleKey};
    use crate::title_cache::TitleSource;

    fn addon() -> AddonId {
        AddonId::parse("com.linvo.cinemeta").expect("an Addon id")
    }

    fn video(r#type: &str, id: &str) -> VideoRef {
        VideoRef::parse(r#type, id).expect("a Video a request could name")
    }

    fn card(name: &str) -> TitleCard {
        TitleCard {
            addon: Some(addon()),
            id: "tt0903747".to_owned(),
            r#type: "series".to_owned(),
            name: name.to_owned(),
            poster: Some("https://images.example.org/bb.jpg".to_owned()),
            background: Some("https://images.example.org/bb-backdrop.jpg".to_owned()),
            logo: Some("https://images.example.org/bb-logo.png".to_owned()),
        }
    }

    fn stub() -> TitleStub {
        TitleStub::parse(&card("Breaking Bad")).expect("a card the Host will keep")
    }

    fn progress() -> WatchProgress {
        WatchProgress {
            video: video("series", "tt0903747:1:2"),
            title: stub(),
            position: Some(402.0),
            duration: Some(2820.0),
            watched: false,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at: 1_000,
        }
    }

    fn episode(id: &str, position: f64, at: i64, watched: bool) -> WatchProgress {
        WatchProgress {
            video: video("series", id),
            title: stub(),
            position: Some(position),
            duration: Some(2820.0),
            watched,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at: at,
        }
    }

    fn film(at: i64, watched: bool) -> WatchProgress {
        WatchProgress {
            video: video("movie", "tt0133093"),
            title: TitleStub::parse(&TitleCard {
                addon: Some(addon()),
                id: "tt0133093".to_owned(),
                r#type: "movie".to_owned(),
                name: "The Matrix".to_owned(),
                poster: None,
                background: None,
                logo: None,
            })
            .expect("a film the Host will keep"),
            position: Some(8_000.0),
            duration: Some(8_160.0),
            watched,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at: at,
        }
    }

    fn cards(entries: &[WatchProgress]) -> Vec<ContinueEntry> {
        continue_watching(entries, &[])
    }

    #[test]
    fn a_card_is_kept_as_the_least_of_a_title_a_card_is_drawn_from() {
        let stub = stub();

        assert_eq!(
            stub.addon().map(AddonId::as_str),
            Some("com.linvo.cinemeta")
        );
        assert_eq!(stub.id(), "tt0903747");
        assert_eq!(stub.r#type(), "series");
        assert_eq!(stub.name(), "Breaking Bad");
        assert_eq!(stub.poster(), Some("https://images.example.org/bb.jpg"));
        assert_eq!(
            stub.background(),
            Some("https://images.example.org/bb-backdrop.jpg"),
            "16:9 Continue watching art rides the card the client handed back"
        );
        assert_eq!(
            stub.logo(),
            Some("https://images.example.org/bb-logo.png"),
            "the Title's wordmark rides the card for Wide cards and Opening (ADR-0044 §7)"
        );
    }

    #[test]
    fn a_title_with_no_addon_keeps_no_addon() {
        // A Discovered Title is not any Addon's (ADR-0020).
        let stub = TitleStub::parse(&TitleCard {
            addon: None,
            id: "tmdb:1396".to_owned(),
            r#type: "series".to_owned(),
            name: "Breaking Bad".to_owned(),
            poster: None,
            background: None,
            logo: None,
        })
        .expect("a Discovered Title is one the Host will key by its own id");

        assert_eq!(stub.addon(), None);
    }

    #[test]
    fn a_card_that_names_no_title_a_request_could_name_is_refused() {
        for broken in [
            TitleCard {
                id: String::new(),
                ..card("One")
            },
            TitleCard {
                r#type: "ser ies".to_owned(),
                ..card("One")
            },
        ] {
            assert!(
                TitleStub::parse(&broken).is_err(),
                "{broken:?} names no Title the Host will key anything by"
            );
        }
    }

    #[test]
    fn a_name_or_a_poster_the_host_will_not_hold_falls_back_rather_than_fails() {
        // The id stands in for a name that cannot be held, the way a Title with
        // no name is named by its id, and a poster that is not one is no poster.
        let stub = TitleStub::parse(&TitleCard {
            name: String::new(),
            poster: Some("\u{0}".to_owned()),
            background: Some("\u{0}".to_owned()),
            logo: Some("\u{0}".to_owned()),
            ..card("One")
        })
        .expect("the Title is still one the Host will key by");

        assert_eq!(stub.name(), "tt0903747");
        assert_eq!(stub.poster(), None);
        assert_eq!(
            stub.background(),
            None,
            "a backdrop that is not one is not art Continue watching draws"
        );
        assert_eq!(
            stub.logo(),
            None,
            "a logo with control characters is dropped like poster and background"
        );

        let too_long = "https://images.example.org/".to_owned() + &"a".repeat(MAX_STRING_LEN);
        for dropped in [String::new(), too_long] {
            let stub = TitleStub::parse(&TitleCard {
                logo: Some(dropped.clone()),
                ..card("One")
            })
            .expect("the Title is still one the Host will key by");
            assert_eq!(
                stub.logo(),
                None,
                "an empty or overlong logo is dropped: len={}",
                dropped.len()
            );
        }
    }

    #[test]
    fn a_card_and_stub_without_logo_deserialize_cleanly_for_backward_compatibility() {
        let card: TitleCard = serde_json::from_str(
            r#"{"addon":"com.linvo.cinemeta","id":"tt0903747","type":"series","name":"Breaking Bad","poster":null,"background":null}"#,
        )
        .expect("a TitleCard without logo deserializes cleanly");
        assert_eq!(card.logo, None);

        let stub: TitleStub = serde_json::from_str(
            r#"{"addon":"com.linvo.cinemeta","id":"tt0903747","type":"series","name":"Breaking Bad","poster":null,"background":null}"#,
        )
        .expect("a TitleStub without logo deserializes cleanly");
        assert_eq!(stub.logo(), None);
    }

    #[test]
    fn a_video_is_named_by_the_season_and_episode_its_id_carries() {
        assert_eq!(
            Video::keyed("tt0903747:1:2"),
            Video {
                id: "tt0903747:1:2".to_owned(),
                name: None,
                season: Some(1),
                episode: Some(2),
                thumbnail: None,
                air_date: None,
                description: None,
            }
        );
        assert_eq!(
            Video::keyed("kitsu:12345:0:1"),
            Video {
                id: "kitsu:12345:0:1".to_owned(),
                name: None,
                season: Some(0),
                episode: Some(1),
                thumbnail: None,
                air_date: None,
                description: None,
            },
            "a title id is not always one part, so the numbers read from the right"
        );
        assert_eq!(
            Video::keyed("tt0133093"),
            Video {
                id: "tt0133093".to_owned(),
                name: None,
                season: None,
                episode: None,
                thumbnail: None,
                air_date: None,
                description: None,
            },
            "a film is one Video and carries no episode numbers"
        );
        assert_eq!(
            Video::keyed("tt0903747:1"),
            Video {
                id: "tt0903747:1".to_owned(),
                name: None,
                season: None,
                episode: None,
                thumbnail: None,
                air_date: None,
                description: None,
            },
            "two numbers are what an episode is; one is not one"
        );
    }

    /// A container's chapters, by where each starts.
    fn chapters(starts: &[f64]) -> Vec<Chapter> {
        starts
            .iter()
            .enumerate()
            .map(|(index, &time)| Chapter {
                index,
                title: None,
                time,
            })
            .collect()
    }

    /// Watched from `from` to the end, and not a second earlier.
    #[track_caller]
    fn watched_from(from: f64, duration: f64, marks: &[Chapter]) {
        assert!(finished(duration, duration, marks), "the end is finished");
        assert!(finished(from, duration, marks), "watched from {from}");
        assert!(
            !finished(from - 1.0, duration, marks),
            "a second before {from} is a resume point"
        );
        assert!(!finished(duration / 2.0, duration, marks), "halfway");
    }

    #[test]
    fn without_chapters_a_stream_is_watched_in_its_last_twentieth_within_bounds() {
        // Ten minutes: a twentieth is the thirty-second floor.
        watched_from(570.0, 600.0, &[]);
        // Under it, the floor holds.
        watched_from(270.0, 300.0, &[]);
        watched_from(1_254.0, 1_320.0, &[]);
        watched_from(6_840.0, 7_200.0, &[]);
        // Four hours: a twentieth is twelve minutes, and ten is the most.
        watched_from(13_800.0, 14_400.0, &[]);
    }

    #[test]
    fn a_last_chapter_that_is_plausibly_the_credits_marks_where_watching_ends() {
        watched_from(545.0, 600.0, &chapters(&[0.0, 300.0, 545.0]));
        watched_from(1_230.0, 1_320.0, &chapters(&[0.0, 90.0, 1_230.0]));
        watched_from(6_720.0, 7_200.0, &chapters(&[0.0, 3_600.0, 6_720.0]));
        // Credits that start after the last twentieth has begun are believed.
        watched_from(7_000.0, 7_200.0, &chapters(&[0.0, 7_000.0]));
        // Fifteen minutes of credits are cut to the ten-minute bound.
        watched_from(13_800.0, 14_400.0, &chapters(&[0.0, 13_500.0]));
        // A closing card shorter than the floor does not shorten it.
        watched_from(1_290.0, 1_320.0, &chapters(&[0.0, 1_310.0]));
    }

    #[test]
    fn a_chapter_that_is_not_plausibly_the_credits_is_not_read() {
        // The only chapter.
        watched_from(6_840.0, 7_200.0, &chapters(&[6_600.0]));
        // Starts before the final tenth: a scene, not the credits.
        watched_from(6_840.0, 7_200.0, &chapters(&[0.0, 6_000.0]));
        // Starts past the end: a marker the container got wrong.
        watched_from(6_840.0, 7_200.0, &chapters(&[0.0, 7_300.0]));
    }

    #[test]
    fn a_stream_with_no_stated_length_is_not_finished() {
        assert!(!finished(0.0, 0.0, &[]));
    }

    #[test]
    fn starting_an_entry_places_it_at_the_resume_point_and_unmarks_it() {
        let watched = WatchProgress {
            watched: true,
            position: Some(2820.0),
            duration: Some(2820.0),
            ..progress()
        };

        let started = WatchProgress::starting(
            watched.video.clone(),
            watched.title.clone(),
            Some(120.0),
            2_000,
        );

        assert_eq!(started.position, Some(120.0));
        assert_eq!(
            started.duration, None,
            "the new Stream's length is not known yet"
        );
        assert!(
            !started.watched,
            "a Video being rewatched is not finished yet"
        );
    }

    #[test]
    fn playing_moves_the_position_forward_and_finishes_at_the_end() {
        let entry = progress();

        let moved = entry.playing(Some(900.0), Some(2820.0), &[], 2_000);
        assert_eq!(moved.position, Some(900.0));
        assert!(!moved.watched);

        let done = entry.playing(Some(2810.0), Some(2820.0), &[], 3_000);
        assert!(done.watched);
        assert_eq!(done.updated_at, 3_000);
    }

    #[test]
    fn a_duration_the_host_does_not_know_yet_does_not_erase_the_one_it_had() {
        let entry = progress();

        let moved = entry.playing(Some(500.0), None, &[], 2_000);

        assert_eq!(moved.duration, Some(2820.0));
    }

    #[test]
    fn a_write_is_worth_it_only_when_something_moved() {
        let stored = progress();

        assert!(
            !stored
                .playing(Some(403.0), Some(2820.0), &[], 1_250)
                .worth_writing(&stored),
            "a quarter of a second is not a resume point"
        );
        assert!(
            stored
                .playing(Some(408.0), Some(2820.0), &[], 1_250)
                .worth_writing(&stored),
            "five seconds is"
        );
        assert!(
            stored
                .playing(Some(2810.0), Some(2820.0), &[], 1_250)
                .worth_writing(&stored),
            "finishing is worth a write however little the position moved"
        );
        let unknown_length = WatchProgress {
            duration: None,
            position: Some(12.0),
            ..progress()
        };
        assert!(
            unknown_length
                .playing(Some(12.0), Some(2820.0), &[], 1_250)
                .worth_writing(&unknown_length),
            "the duration arriving for the first time is worth a write"
        );
    }

    #[test]
    fn an_entry_is_published_with_its_video_and_title_only() {
        let entry = progress();

        let published_entry = entry.resume_entry();
        assert_eq!(published_entry.video.season, Some(1));
        assert_eq!(published_entry.video.episode, Some(2));
        assert_eq!(published_entry.title.name(), "Breaking Bad");

        let published = serde_json::to_value(&published_entry).expect("an entry serializes");
        assert_eq!(
            published.get("unplayable"),
            None,
            "no entry is marked: an Addon that is gone does not change how it is drawn"
        );
        assert_eq!(published["title"]["type"], "series");
        assert_eq!(
            published["title"]["background"], "https://images.example.org/bb-backdrop.jpg",
            "the backdrop is published beside the poster it falls back from"
        );
        assert_eq!(
            published["title"]["logo"], "https://images.example.org/bb-logo.png",
            "the wordmark is published beside poster and background (ADR-0044 §7)"
        );
        assert_eq!(
            published["updatedAt"],
            serde_json::Value::Null,
            "when it was written is the Host's own bookkeeping and never travels"
        );
    }

    #[test]
    fn six_episodes_of_one_series_are_one_card_led_by_the_last_played() {
        let played: Vec<WatchProgress> = (1..=6)
            .map(|n| {
                episode(
                    &format!("tt0903747:1:{n}"),
                    100.0 * f64::from(n),
                    i64::from(n) * 1_000,
                    false,
                )
            })
            .collect();

        let cards = cards(&played);

        assert_eq!(cards.len(), 1, "a series is one card, not six: {cards:?}");
        assert_eq!(cards[0].video.id, "tt0903747:1:6");
        assert_eq!(
            cards[0].position,
            Some(600.0),
            "the card carries the position of the Video played last"
        );
        assert_eq!(cards[0].duration, Some(2820.0));
    }

    #[test]
    fn rewatching_an_earlier_episode_makes_it_the_card() {
        // Watched 1:1, then 1:2, then went back to 1:1: the card follows what
        // was played last, not what is furthest along.
        let cards = cards(&[
            episode("tt0903747:1:1", 100.0, 1_000, false),
            episode("tt0903747:1:2", 200.0, 2_000, false),
            episode("tt0903747:1:1", 300.0, 3_000, false),
        ]);

        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].video.id, "tt0903747:1:1");
        assert_eq!(cards[0].position, Some(300.0));
    }

    #[test]
    fn two_titles_are_ordered_by_the_latest_play_of_each() {
        let cards = cards(&[
            episode("tt0903747:1:2", 100.0, 3_000, false),
            film(2_000, false),
            episode("tt0903747:1:1", 100.0, 1_000, false),
        ]);

        assert_eq!(
            cards
                .iter()
                .map(|card| card.video.id.as_str())
                .collect::<Vec<_>>(),
            vec!["tt0903747:1:2", "tt0133093"],
            "the series was played after the film, and its old episode does not order it"
        );
    }

    #[test]
    fn a_finished_film_leaves_the_row_and_a_part_watched_one_stays() {
        assert!(
            cards(&[film(1_000, true)]).is_empty(),
            "a finished film has nothing to continue"
        );
        assert_eq!(
            cards(&[film(1_000, false)]).len(),
            1,
            "a film left part-watched is still a card"
        );
    }

    #[test]
    fn a_finished_episode_whose_title_is_not_cached_stays_as_watched() {
        let cards = cards(&[episode("tt0903747:1:1", 2_820.0, 1_000, true)]);

        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].video.id, "tt0903747:1:1");
        assert!(
            cards[0].watched,
            "with no cached list there is no Up next, so the finished Video stays"
        );
        assert!(!cards[0].up_next);
    }

    #[test]
    fn titles_are_grouped_by_type_and_id_together() {
        let same_id_as_a_film = WatchProgress {
            video: video("movie", "tt0903747"),
            title: TitleStub::parse(&TitleCard {
                addon: Some(addon()),
                id: "tt0903747".to_owned(),
                r#type: "movie".to_owned(),
                name: "A film that shares an id".to_owned(),
                poster: None,
                background: None,
                logo: None,
            })
            .expect("a film the Host will keep"),
            ..episode("tt0903747:1:1", 100.0, 1_000, false)
        };

        let cards = cards(&[
            episode("tt0903747:1:2", 100.0, 2_000, false),
            same_id_as_a_film,
        ]);

        assert_eq!(
            cards.len(),
            2,
            "the same id under two types is two Titles: {cards:?}"
        );
    }

    /// A cached copy of the series the fixture's episodes belong to: opened
    /// through its Addon, met by TMDB (so keyed by TMDB's id, with TMDB's Videos).
    fn cached_under_tmdb(title_id: &str) -> CachedTitle {
        let mut title = Title::parse(
            r#"{"meta":{"id":"tt0903747","type":"series","name":"Breaking Bad","videos":[
                {"id":"tmdb:1396:1:1","season":1,"episode":1},
                {"id":"tmdb:1396:1:2","season":1,"episode":2}
            ]}}"#,
            addon(),
            &TitleRef::parse("series", title_id).expect("a Title"),
        )
        .expect("a Title parses");
        title.key = TitleKey::Tmdb { id: 1396 };

        CachedTitle {
            title,
            read_at: 0,
            source: TitleSource::Both,
            status: None,
            next_episode: None,
        }
    }

    #[test]
    fn a_caught_up_series_is_the_one_with_nothing_after_its_card() {
        let cached = cached_under_tmdb("tt0903747");
        let card = |video: &str| WatchProgress {
            title: TitleStub::parse(&TitleCard {
                addon: None,
                id: "tmdb:1396".to_owned(),
                r#type: "series".to_owned(),
                name: "Breaking Bad".to_owned(),
                poster: None,
                background: None,
                logo: None,
            })
            .expect("a Discovered Title is one the Host will key"),
            ..episode(video, 2_820.0, 1_000, true)
        };

        assert!(
            caught_up(&[card("tmdb:1396:1:2")], std::slice::from_ref(&cached)),
            "the last Video the cached list holds is caught up"
        );
        assert!(
            !caught_up(&[card("tmdb:1396:1:1")], &[cached]),
            "a Video with one after it is not caught up"
        );
        assert!(
            !caught_up(&[card("tmdb:1396:1:2")], &[]),
            "no cached list proves nothing, so the finished Video is still the card"
        );
    }

    #[test]
    fn up_next_is_found_where_the_card_and_the_cached_copy_spell_the_title_differently() {
        // A card played from a Discover search names `tmdb:1396`; the cache met
        // the same series through its Addon and holds it keyed by TMDB's id.
        // Both spellings are the one Title, and its Videos are the list Up next
        // reads (#271).
        let cached = cached_under_tmdb("tt0903747");
        let card = WatchProgress {
            title: TitleStub::parse(&TitleCard {
                addon: None,
                id: "tmdb:1396".to_owned(),
                r#type: "series".to_owned(),
                name: "Breaking Bad".to_owned(),
                poster: None,
                background: None,
                logo: Some("https://images.example.org/bb-logo.png".to_owned()),
            })
            .expect("a Discovered Title is one the Host will key"),
            ..episode("tmdb:1396:1:1", 2_820.0, 1_000, true)
        };

        let cards = continue_watching(&[card], &[cached]);

        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].video.id, "tmdb:1396:1:2");
        assert!(cards[0].up_next);
        assert_eq!(
            cards[0].title.logo(),
            Some("https://images.example.org/bb-logo.png"),
            "an Up next ContinueEntry preserves the Title's wordmark logo"
        );
    }

    #[test]
    fn a_cached_copy_that_does_not_list_the_finished_video_answers_no_up_next() {
        // The copy cannot say what follows a Video it does not hold, so the card
        // stays the finished Video as watched rather than guessing (#274).
        let cached = cached_under_tmdb("tt0903747");
        let cards = continue_watching(&[episode("tt0903747:1:9", 2_820.0, 1_000, true)], &[cached]);

        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].video.id, "tt0903747:1:9");
        assert!(cards[0].watched);
        assert!(!cards[0].up_next);
    }

    #[test]
    fn a_card_with_no_logo_or_backdrop_takes_those_of_its_cached_title() {
        let mut cached = cached_under_tmdb("tt0903747");
        cached.title.logo = Some("https://images.example.org/held.png".to_owned());
        cached.title.background = Some("https://images.example.org/held.jpg".to_owned());
        let card = WatchProgress {
            title: TitleStub::parse(&TitleCard {
                addon: None,
                id: "tmdb:1396".to_owned(),
                r#type: "series".to_owned(),
                name: "A Series".to_owned(),
                poster: None,
                background: None,
                logo: None,
            })
            .expect("a Discovered Title is one the Host will key"),
            ..episode("tmdb:1396:1:1", 120.0, 1_000, false)
        };

        let cards = continue_watching(std::slice::from_ref(&card), &[cached]);

        assert_eq!(
            cards[0].title.logo(),
            Some("https://images.example.org/held.png")
        );
        assert_eq!(
            cards[0].title.background(),
            Some("https://images.example.org/held.jpg")
        );
        assert_eq!(card.title.logo(), None, "the stored entry is not rewritten");
        assert_eq!(card.title.background(), None);
    }
}
