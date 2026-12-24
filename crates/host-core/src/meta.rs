//! A meta response, in the Host's own words: **one Title, and its Videos**.
//!
//! Opening a Title is the other half of browsing (ADR-0005): a catalog row draws
//! cards from `MetaPreview`s, and opening one asks the Addon that supplied it for
//! the whole item — the poster, the year, the description and the runtime, and,
//! for a series, its seasons and episodes. Each episode is a [`Video`]: the unit
//! Watch progress is recorded against, carrying the id its Addon indexes it by
//! (`tt0903747:1:1`), so everything after this can act on one specific Video.
//!
//! ## Sparse is not broken
//!
//! A meta response is read *leniently*. The identity is the client's, not the
//! Addon's: the client asked to open a Title it already has a card for, so the id
//! and the type are known before the Addon answers, and the answer is about *that*
//! Title however it was phrased. Every field it does not send is a field the Title
//! does not have — an Addon that answers with a handful, or with no `meta` at all,
//! which is what the SDK's handler says when it knows nothing about the item, still
//! leaves a Title that opens rather than an error where a card used to be. The
//! window falls back to the card it already holds.
//!
//! What *is* refused is what could not be a meta response: a body that is not a
//! JSON object, and a `meta` that is there but is not an object. A `videos` list
//! is refused rather than read as empty when it is not a list, or when it is
//! longer than the Host will hold: an empty list of Videos is a film, and reading
//! a lie as a film would hide a series' episodes. A `genres` list that is not one
//! is ignored instead, because genres decorate a Title while its Videos are what a
//! Title *is* — the same leniency a catalog item's genres already get.
//!
//! Only the fields this Host acts on are read, and art is now among them: a
//! Title's `background` and `logo` and a Video's `thumbnail` are carried so the
//! Title screen and a series' episode rows can be drawn (ADR-0011's #62
//! amendment) — the same widening Home's hero got from a catalog item. Where a
//! key is held, ADR-0020 gives TMDB's record the last word on this art as well
//! (#76). A meta response carries far more — Cinemeta's `cast`, `director`,
//! `trailers`, `links`, `slug`, `popularities`, `imdb_id`, and a Video's
//! `rating` and `tvdb_id` — and all of it is ignored rather than
//! refused, because reading a field nothing acts on is a promise this Host would
//! not be keeping (ADR-0009). It arrives when a ticket that acts on it does. A
//! Video's air date is one of those: the protocol's `released` and Cinemeta's
//! `firstAired` are read because a Title screen marks an announced episode with
//! it (#269). Its synopsis (`overview`, falling back to `description`) is
//! another, drawn beside the still on Marquee's Title surface (ADR-0044 §6).
//!
//! A metadata Addon can say more, and four of those facts are read: `tagline`,
//! and from `app_extras` the critics' `ratings`, the certification, and the
//! `cast`, `directors` and `writers` with each person's `tmdbId` (a rating's
//! `url` and a `tvdbId` are ignored). The top-level `cast` above and the plain
//! `director` and `writer` texts are other fields and stay ignored.

use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::addon::{AddonId, MAX_STRING_LEN};
use crate::request::TitleRef;
use crate::tmdb::{is_imdb_id, SeriesStatus, TmdbId};

/// The most of a meta body the Host will read.
///
/// A Title is one item's metadata; addon answers in the wild are tens of
/// kilobytes, and a series' full episode list is the largest of them. An Addon
/// answering with megabytes is misbehaving or lying.
pub const MAX_META_BYTES: usize = 4 * 1024 * 1024;

/// The most Videos one Title may list.
///
/// Its own bound, not a manifest's [`MAX_ITEMS`](crate::MAX_ITEMS): a daily or
/// long-running series passes that one. [`MAX_META_BYTES`] is the real guard.
pub(crate) const MAX_VIDEOS: usize = 8192;

/// The most people of a cast a Title keeps.
const MAX_CAST: usize = 20;
/// The most directors, and the most writers.
const MAX_CREW: usize = 10;

/// A film or series, as its Addon describes it — the identity and the metadata a
/// Title screen is drawn from, and the Videos it can be watched as.
///
/// The [`addon`](Self::addon) that answered travels with it, because that is what
/// later tickets ask for Streams of one of its Videos, and because a Title here is
/// always one Addon's answer to one client (ADR-0005), never shared state. It is
/// absent for a **Discovered Title** — one TMDB named before any Addon did, which
/// may be unknown to every configured Addon (ADR-0020).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Title {
    /// The Addon that answered, or `None` for a Discovered Title. Never where its
    /// manifest lives.
    pub addon: Option<AddonId>,
    /// The id the client opened, which is the id its Addon indexes it by —
    /// `tt0903747`, `tmdb:603`.
    pub id: String,
    /// What the Title is keyed by: TMDB's, where one of its records met it,
    /// and the supplying Addon's where one did not — the unchanged key of a
    /// Title nothing mapped (CONTEXT.md, *Title*).
    pub key: TitleKey,
    #[serde(rename = "type")]
    pub r#type: String,
    /// The Title's name. The id stands in when the Addon named it nothing, so a
    /// Title always has something to be called.
    pub name: String,
    pub poster: Option<String>,
    /// The backdrop's address, where it has one — the Addon's, or TMDB's where
    /// a key is held: the art a Title screen is drawn from, where the poster
    /// beside it is portrait (#62, ADR-0020).
    pub background: Option<String>,
    /// The logo's address, where it has one — the Addon's, or TMDB's where a key
    /// is held: a wordmark a Title screen overlays on the backdrop, where a
    /// client draws one (#62, ADR-0020).
    pub logo: Option<String>,
    pub description: Option<String>,
    /// The year, or a series' years: `1999`, `2008–2013`, `2020-`.
    pub release_info: Option<String>,
    /// How long it runs, as the Addon spells it: `136 min`, `1h 49min`.
    pub runtime: Option<String>,
    pub imdb_rating: Option<String>,
    pub genres: Vec<String>,
    /// The Title's Videos, in the order their source gave them: empty for a
    /// film, and a season's episodes plus any specials for a series. The Title
    /// answer reorders them with [`ordered_videos`] before it is published
    /// (ADR-0039).
    pub videos: Vec<Video>,
    /// Scores from the sources the Host knows, in the Addon's order, one per
    /// source. `#[serde(default)]` here and below keeps earlier cached Titles
    /// readable.
    #[serde(default)]
    pub ratings: Vec<Rating>,
    /// The age certification, the local one where the Addon gave it.
    #[serde(default)]
    pub certification: Option<String>,
    #[serde(default)]
    pub tagline: Option<String>,
    /// The first [`MAX_CAST`] people the Addon named.
    #[serde(default)]
    pub cast: Vec<Person>,
    /// The first [`MAX_CREW`] directors the Addon named.
    #[serde(default)]
    pub directors: Vec<Person>,
    /// The first [`MAX_CREW`] writers; one who also directed is in both lists.
    #[serde(default)]
    pub writers: Vec<Person>,
}

/// One source's score of a Title, on that source's own scale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rating {
    pub source: RatingSource,
    pub value: Score,
    pub scale: Score,
}

/// Who gave a score. A source that is not here is one the Host does not show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RatingSource {
    Imdb,
    Tomatoes,
    TomatoesAudience,
    Metacritic,
    Letterboxd,
    Rogerebert,
    Trakt,
    Tmdb,
    Mal,
}

/// A score to two decimal places, held as hundredths so that a [`Title`] stays
/// comparable. It reads and writes as a plain JSON number: `4.2`, not `420`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "f64")]
pub struct Score(u32);

impl Score {
    /// Far above any source's scale.
    const MAX: f64 = 1_000_000.0;

    /// `None` for what is not a score: negative, not finite, or absurdly large.
    pub fn new(number: f64) -> Option<Self> {
        (0.0..=Self::MAX)
            .contains(&number)
            .then(|| Self((number * 100.0).round() as u32))
    }
}

impl TryFrom<f64> for Score {
    type Error = &'static str;

    fn try_from(number: f64) -> Result<Self, Self::Error> {
        Self::new(number).ok_or("not a score")
    }
}

impl Serialize for Score {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 % 100 == 0 {
            serializer.serialize_u32(self.0 / 100)
        } else {
            serializer.serialize_f64(f64::from(self.0) / 100.0)
        }
    }
}

/// One person of a Title's cast or crew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub name: String,
    /// Who they play; never set for a director or a writer.
    pub character: Option<String>,
    /// Their picture's address.
    pub photo: Option<String>,
    /// TMDB's number for them, where the Addon gave it.
    pub tmdb_id: Option<u32>,
}

/// What a Title is keyed by: the identity the Host and its stores speak the
/// Title with, whoever described it.
///
/// The mapping is upwards and one-way: a Title keyed by its Addon until TMDB's
/// own record names it, and then keyed by that record's id. Which key a Title
/// carries is not the credential's business and is never a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TitleKey {
    /// Keyed by its TMDB id — the number TMDB addresses the record by.
    Tmdb { id: u32 },
    /// Keyed by the Addon that supplied it: the Addon and the id it indexes
    /// the Title by, the pair everything it later answers about is asked
    /// with.
    Addon { addon: AddonId, id: String },
}

/// One playable unit of a Title: the film itself, or a single episode.
///
/// The [`id`](Self::id) is what Watch progress is recorded against and what a
/// Stream is later asked for by, so an item whose Addon gave it no id is not a
/// Video and is dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    /// The id the Addon indexes this Video by: `tt0903747:1:1`.
    pub id: String,
    /// The episode's name, where the Addon gave one.
    pub name: Option<String>,
    /// The season, where the Addon numbered one. `0` is a series' specials.
    pub season: Option<u32>,
    /// The number within the season.
    pub episode: Option<u32>,
    /// The episode's still, where the Addon gave one: the 16:9 art a series'
    /// episode row is drawn from (#62).
    pub thumbnail: Option<String>,
    /// The day the episode aired, as `YYYY-MM-DD`, where the Addon gave one —
    /// an announced episode's date is in the future, and a client marks it
    /// "Airs <date>" while leaving it playable (#269).
    pub air_date: Option<String>,
    /// The episode's synopsis, where the Addon or TMDB gave one (ADR-0044 §6).
    /// `#[serde(default)]` keeps existing cached `titles` rows valid without a
    /// cache wipe or migration.
    #[serde(default)]
    pub description: Option<String>,
}

impl Video {
    /// A Video named by its id alone: the id it is keyed by, and the season and
    /// episode the protocol indexes at the end of it, where both are numbers.
    ///
    /// What a Continue watching entry is drawn from when no Addon answered about
    /// the Video — the entry is keyed by the id Watch progress was recorded
    /// against.
    /// The episode's name is deliberately absent: it is not in the id, and the
    /// Host does not invent one.
    pub fn keyed(id: &str) -> Self {
        let (season, episode) = episode_numbers(id);

        Self {
            id: id.to_owned(),
            name: None,
            season,
            episode,
            thumbnail: None,
            air_date: None,
            description: None,
        }
    }
}

/// A series' Videos in the order the Host lists and steps through them
/// (ADR-0039 §1): the numbered seasons ascending, each season's Videos by
/// episode number, then the specials (season 0) in their own order.
///
/// The order is one function because three readers must agree with it: the
/// Title answer publishes it, `next_episode` and `previous_episode` step
/// through it, and Continue watching's Up next reads it (#268, #274). Videos
/// the source placed in no season stand after the numbered seasons and before
/// the specials, in their own order, so that the Specials are last without a
/// client sorting anything. A Video in a numbered season the source did not
/// number stands after that season's numbered Videos; a special is not sorted
/// by episode because the specials are one run whose own order is the truth.
pub fn ordered_videos(videos: &[Video]) -> Vec<Video> {
    ordered_refs(videos).into_iter().cloned().collect()
}

/// The Video after `id` in [`ordered_videos`], where both stand in the same
/// part of that order — the numbered seasons, the unnumbered Videos, or the
/// specials. A step never crosses between the numbered seasons and the
/// specials (ADR-0039 §2).
pub fn next_video<'a>(videos: &'a [Video], id: &str) -> Option<&'a Video> {
    adjacent_video(videos, id, Ward::Later)
}

/// The mirror of [`next_video`]: the Video before `id`, inside the same part
/// of the order.
pub fn previous_video<'a>(videos: &'a [Video], id: &str) -> Option<&'a Video> {
    adjacent_video(videos, id, Ward::Earlier)
}

/// The part of a series' order a Video stands in. The numbered seasons are one
/// part — a season's finale and the next season's first episode stand together
/// — while the specials and the unnumbered Videos stand apart from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Numbered,
    Unnumbered,
    Specials,
}

fn part_of(video: &Video) -> Part {
    match video.season {
        Some(0) => Part::Specials,
        Some(_) => Part::Numbered,
        None => Part::Unnumbered,
    }
}

/// Which way a step goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ward {
    Later,
    Earlier,
}

/// A series' Videos in the Host's order, borrowed: the shape [`ordered_videos`]
/// clones and the neighbours read.
///
/// The key is `(part, season, episode)`: the numbered seasons sort by season and
/// then by the episode number within it, while the unnumbered Videos and the
/// specials all share one key so their source order stands — the specials are a
/// run of their own, not a season to sort (ADR-0039 §1). A numbered Video the
/// source did not number sorts after the numbered ones in its season.
fn ordered_refs(videos: &[Video]) -> Vec<&Video> {
    let mut ordered: Vec<&Video> = videos.iter().collect();
    ordered.sort_by_key(|video| match video.season {
        Some(0) => (2, 0, 0),
        Some(season) => (0, season, video.episode.unwrap_or(u32::MAX)),
        None => (1, 0, 0),
    });
    ordered
}

fn adjacent_video<'a>(videos: &'a [Video], id: &str, ward: Ward) -> Option<&'a Video> {
    let ordered = ordered_refs(videos);
    let index = ordered.iter().position(|video| video.id == id)?;
    let here = ordered[index];
    let beside = match ward {
        Ward::Later => ordered.get(index + 1),
        Ward::Earlier => index.checked_sub(1).and_then(|before| ordered.get(before)),
    }?;

    (part_of(here) == part_of(beside)).then_some(*beside)
}

/// One title's id, and the season and episode of it a Video id indexes, where
/// that id is an episode of it.
///
/// The protocol indexes an episode as `{title}:{season}:{episode}`, specials as
/// season zero, and a title's own id is whatever stands before those last two
/// parts: an Addon keyed by a namespaced id (`kitsu:12345`) indexes its episodes
/// as `kitsu:12345:1:1`, so the shape is "two numeric parts at the end" rather
/// than "exactly three parts". This is the one reading of that shape — the
/// Continue watching card and the Host's next-episode rule both go through it —
/// so the two cannot disagree about what an episode is. A Video whose id does
/// not end that way — a film's — is not an episode, and the answer is `None`.
pub fn episode_of(id: &str) -> Option<(&str, u32, u32)> {
    let mut parts = id.rsplitn(3, ':');
    let episode = parts.next()?.parse::<u32>().ok()?;
    let season = parts.next()?.parse::<u32>().ok()?;
    // What is left is the title, however many `:` of its own it carries.
    let title = parts.next()?;

    (!title.is_empty()).then_some((title, season, episode))
}

/// The season and episode numbers an id ends in, where its last two
/// `:`-separated parts are both numbers.
pub fn episode_numbers(id: &str) -> (Option<u32>, Option<u32>) {
    match episode_of(id) {
        Some((_, season, episode)) => (Some(season), Some(episode)),
        None => (None, None),
    }
}

/// Why a meta response was not read, in the Host's own vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MetaError {
    #[error("that is not a meta response: {detail}")]
    NotJson { detail: String },
    #[error("{field} should be {expected}")]
    WrongType {
        field: String,
        expected: &'static str,
    },
    #[error("{field} is longer than this Host will hold ({limit})")]
    TooLarge { field: String, limit: usize },
}

impl Title {
    /// Read a meta response into a Title.
    ///
    /// Pure: no I/O, no state, and a refusal is just a value. `addon` is the
    /// Addon that was asked and `asked` is the identity the client opened; both
    /// are known before the Addon answered, and the identity is the client's own
    /// however the answer phrases it.
    pub fn parse(body: &str, addon: AddonId, asked: &TitleRef) -> Result<Self, MetaError> {
        Self::from_meta(meta_object(body)?.as_ref(), addon, asked)
    }

    fn from_meta(
        meta: Option<&Map<String, Value>>,
        addon: AddonId,
        asked: &TitleRef,
    ) -> Result<Self, MetaError> {
        let extras = meta
            .and_then(|meta| meta.get("app_extras"))
            .and_then(Value::as_object);

        Ok(Self {
            // The identity belongs to the client, never to the body: the Title
            // *is* the item that was asked about, and an Addon cannot rename it.
            // A fresh answer is keyed by the Addon that gave it, until TMDB's
            // own records say otherwise — which is a decision above the parse.
            addon: Some(addon.clone()),
            id: asked.id.clone(),
            key: TitleKey::Addon {
                addon,
                id: asked.id.clone(),
            },
            r#type: asked.r#type.clone(),
            name: meta
                .and_then(|meta| field(meta, "name"))
                .unwrap_or_else(|| asked.id.clone()),
            poster: meta.and_then(|meta| field(meta, "poster")),
            background: meta.and_then(|meta| field(meta, "background")),
            logo: meta
                .and_then(|meta| field(meta, "logo"))
                .map(crate::tmdb::drawn_logo),
            description: meta.and_then(|meta| field(meta, "description")),
            release_info: meta.and_then(|meta| field(meta, "releaseInfo")),
            runtime: meta.and_then(|meta| field(meta, "runtime")),
            imdb_rating: meta.and_then(|meta| field(meta, "imdbRating")),
            genres: match meta.and_then(|meta| meta.get("genres")) {
                None | Some(Value::Null) => Vec::new(),
                Some(value) => genres(value),
            },
            videos: match meta.and_then(|meta| meta.get("videos")) {
                None | Some(Value::Null) => Vec::new(),
                Some(value) => videos(value)?,
            },
            ratings: extras.map(ratings).unwrap_or_default(),
            certification: extras.and_then(|extras| {
                trimmed_field(extras, "certificationLocal")
                    .or_else(|| trimmed_field(extras, "certification"))
            }),
            tagline: meta.and_then(|meta| trimmed_field(meta, "tagline")),
            cast: extras.map(cast).unwrap_or_default(),
            directors: extras
                .map(|extras| crew(extras, "directors"))
                .unwrap_or_default(),
            writers: extras
                .map(|extras| crew(extras, "writers"))
                .unwrap_or_default(),
        })
    }
}

/// The `meta` object of a response, or `None` where the Addon knows nothing
/// about the Title — which is an answer, not a failure.
fn meta_object(body: &str) -> Result<Option<Map<String, Value>>, MetaError> {
    if body.len() > MAX_META_BYTES {
        return Err(MetaError::TooLarge {
            field: "the meta response".to_owned(),
            limit: MAX_META_BYTES,
        });
    }

    let value: Value = serde_json::from_str(body).map_err(|error| MetaError::NotJson {
        detail: error.to_string(),
    })?;
    let Value::Object(mut object) = value else {
        return Err(MetaError::NotJson {
            detail: "a meta response is a JSON object".to_owned(),
        });
    };

    match object.remove("meta") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(meta)) => Ok(Some(meta)),
        Some(_) => Err(MetaError::WrongType {
            field: "meta".to_owned(),
            expected: "an object",
        }),
    }
}

/// What a Metadata source's `meta` says: the Title, and what the Host needs to
/// move it onto TMDB's identity (ADR-0054).
pub(crate) struct SourceRecord {
    pub(crate) title: Title,
    pub(crate) tmdb_id: Option<TmdbId>,
    pub(crate) imdb_id: Option<String>,
    pub(crate) status: Option<SeriesStatus>,
}

/// Read a Metadata source's answer, or `None` where it names no Title.
pub(crate) fn source_record(
    body: &str,
    addon: AddonId,
    asked: &TitleRef,
) -> Result<Option<SourceRecord>, MetaError> {
    let Some(meta) = meta_object(body)?.filter(|meta| field(meta, "name").is_some()) else {
        return Ok(None);
    };
    let tmdb_id = ["moviedb_id", "_tmdbId"]
        .iter()
        .find_map(|name| match meta.get(*name)? {
            Value::String(raw) => TmdbId::parse(raw),
            _ => number(&meta, name).and_then(TmdbId::from_number),
        });

    Ok(Some(SourceRecord {
        title: Title::from_meta(Some(&meta), addon, asked)?,
        tmdb_id,
        imdb_id: field(&meta, "imdb_id").filter(|imdb| is_imdb_id(imdb)),
        status: field(&meta, "status").and_then(|status| SeriesStatus::parse(&status)),
    }))
}

/// The scores that can be read, in the Addon's order. The first score of a
/// source stands, so the list can never outgrow the sources the Host knows.
fn ratings(extras: &Map<String, Value>) -> Vec<Rating> {
    let mut ratings: Vec<Rating> = Vec::new();
    let items = extras.get("ratings").and_then(Value::as_array);
    for rating in items.into_iter().flatten().filter_map(rating) {
        if !ratings.iter().any(|kept| kept.source == rating.source) {
            ratings.push(rating);
        }
    }
    ratings
}

/// One score, or nothing when its source is unknown or its value does not lie
/// on its scale.
fn rating(value: &Value) -> Option<Rating> {
    let object = value.as_object()?;
    let source = RatingSource::deserialize(object.get("source")?).ok()?;
    let value = object.get("value")?.as_f64()?;
    let scale = object.get("scale")?.as_f64()?;
    if !(scale > 0.0 && value <= scale) {
        return None;
    }

    Some(Rating {
        source,
        value: Score::new(value)?,
        scale: Score::new(scale)?,
    })
}

/// The first [`MAX_CAST`] entries that name somebody.
fn cast(extras: &Map<String, Value>) -> Vec<Person> {
    people(extras, "cast").take(MAX_CAST).collect()
}

/// The directors or the writers. An Addon repeats the name as their
/// `character`, which says nothing, so it is not carried.
fn crew(extras: &Map<String, Value>, list: &str) -> Vec<Person> {
    people(extras, list)
        .map(|person| Person {
            character: None,
            ..person
        })
        .take(MAX_CREW)
        .collect()
}

/// The entries of one list of people that name somebody.
fn people<'a>(extras: &'a Map<String, Value>, list: &str) -> impl Iterator<Item = Person> + 'a {
    let items = extras.get(list).and_then(Value::as_array);
    items.into_iter().flatten().filter_map(|value| {
        let person = value.as_object()?;
        Some(Person {
            name: trimmed_field(person, "name")?,
            character: trimmed_field(person, "character"),
            photo: field(person, "photo"),
            tmdb_id: number(person, "tmdbId").filter(|id| *id > 0),
        })
    })
}

/// The seasons' Videos, in the Addon's order.
///
/// A `videos` that is not a list is refused: an empty list of Videos is a film,
/// and reading a lie as a film would hide a series' episodes. A single record
/// that cannot be read is dropped rather than blanking the list around it,
/// because a Video with no id is one episode nobody can play — and a series of
/// twenty is not all-or-nothing.
fn videos(value: &Value) -> Result<Vec<Video>, MetaError> {
    let items = value.as_array().ok_or_else(|| MetaError::WrongType {
        field: "meta.videos".to_owned(),
        expected: "an array",
    })?;
    if items.len() > MAX_VIDEOS {
        return Err(MetaError::TooLarge {
            field: "meta.videos".to_owned(),
            limit: MAX_VIDEOS,
        });
    }

    Ok(items.iter().filter_map(video).collect())
}

/// One Video, or nothing when it cannot be read as one.
///
/// An item that is not an object, or that carries no id, is not a Video: the id
/// is what Watch progress and Streams are keyed by, so a record without one is
/// one nobody can act on.
fn video(value: &Value) -> Option<Video> {
    let object = value.as_object()?;

    Some(Video {
        id: string(object.get("id")?)?,
        // `name` is what Cinemeta calls an episode's title and `title` is what
        // the SDK's own type calls it.
        name: field(object, "name").or_else(|| field(object, "title")),
        season: number(object, "season"),
        // The protocol spells an episode's number two ways and real Addons send
        // both: Cinemeta's `episode` and the SDK's own `number`. `episode` is
        // read first because it is the one that names what the number is.
        episode: number(object, "episode").or_else(|| number(object, "number")),
        thumbnail: field(object, "thumbnail"),
        // The protocol spells an episode's release `released`, and Cinemeta
        // repeats it as `firstAired`; both are an ISO 8601 instant, and the
        // Video carries the calendar day.
        air_date: air_date(object, "released").or_else(|| air_date(object, "firstAired")),
        // Stremio Addons spell an episode's synopsis as `overview` or
        // `description` (ADR-0044 §6); prefer `overview` and fall back to
        // `description`, trimming empty or whitespace-only values to `None`.
        description: trimmed_field(object, "overview")
            .or_else(|| trimmed_field(object, "description")),
    })
}

/// An episode's air date, as the calendar day it names.
///
/// An Addon spells the date as an ISO 8601 instant (`2008-01-21T05:00:00.000Z`)
/// and the day is what a Video carries. An absent field, `null`, an empty
/// string and a value of the wrong shape are all "no date".
fn air_date(object: &Map<String, Value>, name: &str) -> Option<String> {
    calendar_day(object.get(name)?.as_str()?)
}

/// The calendar day an ISO 8601 date or instant names, as `YYYY-MM-DD`.
///
/// A TMDB episode gives `2008-01-20` and an Addon may give
/// `2008-01-21T05:00:00.000Z`; both carry the day in their first ten bytes. An
/// empty string, an instant with no date shape and a month or day out of range
/// are all "no date".
pub(crate) fn calendar_day(text: &str) -> Option<String> {
    let date = text.get(..10)?;
    let bytes = date.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    if !shaped {
        return None;
    }
    let month: u32 = date.get(5..7)?.parse().ok()?;
    let day: u32 = date.get(8..10)?.parse().ok()?;

    ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| date.to_owned())
}

/// An item's genres, where the Addon spelled them as a list of strings.
///
/// A genre list that is not a list of strings is ignored rather than failing the
/// Title around it: genres are decoration, and a Title that cannot say what it is
/// about is still a Title — the same leniency a catalog item's genres get. Like a
/// catalog item's, it is bounded by the body rather than by a count of its own.
fn genres(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| items.iter().filter_map(string).collect())
        .unwrap_or_default()
}

/// One named field of a meta object, read as a string.
fn field(object: &Map<String, Value>, name: &str) -> Option<String> {
    string(object.get(name)?)
}

/// One named field of a meta object, trimmed of outer whitespace and dropped
/// when empty or longer than the Host will hold.
fn trimmed_field(object: &Map<String, Value>, name: &str) -> Option<String> {
    let text = object.get(name)?.as_str()?.trim();
    if text.is_empty() || text.len() > MAX_STRING_LEN {
        return None;
    }
    Some(text.to_owned())
}

/// One named field of a meta object, read as a number.
fn number(object: &Map<String, Value>, name: &str) -> Option<u32> {
    object
        .get(name)
        .and_then(Value::as_u64)
        .and_then(|number| u32::try_from(number).ok())
}

/// A non-empty string of a length the Host will hold, or nothing.
///
/// A field of the wrong type is the same as a field the Addon did not send: this
/// is the leniency the module's preamble describes, applied to every field but the
/// ones whose shape is a fact about the Addon.
fn string(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    if text.is_empty() || text.len() > MAX_STRING_LEN {
        return None;
    }
    Some(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVIE: &str = include_str!("../tests/fixtures/cinemeta-meta-movie.json");
    const SERIES: &str = include_str!("../tests/fixtures/cinemeta-meta-series.json");
    const SPARSE: &str = include_str!("../tests/fixtures/sparse-meta.json");
    const HOSTILE: &str = include_str!("../tests/fixtures/hostile-meta.json");

    fn addon() -> AddonId {
        AddonId::parse("com.linvo.cinemeta").expect("an Addon id")
    }

    fn asked(r#type: &str, id: &str) -> TitleRef {
        TitleRef::parse(r#type, id).expect("a Title a request could name")
    }

    fn parsed(body: &str, asked: &TitleRef) -> Title {
        Title::parse(body, addon(), asked)
            .unwrap_or_else(|error| panic!("{body} should parse: {error}"))
    }

    fn refused(body: &str, asked: &TitleRef) -> MetaError {
        match Title::parse(body, addon(), asked) {
            Ok(title) => panic!("{body} should be refused, but parsed as {title:?}"),
            Err(error) => error,
        }
    }

    #[test]
    fn a_recorded_film_is_read_into_its_metadata_and_no_videos() {
        let title = parsed(MOVIE, &asked("movie", "tt0133093"));

        assert_eq!(
            title.addon.as_ref().map(AddonId::as_str),
            Some("com.linvo.cinemeta")
        );
        assert_eq!(title.id, "tt0133093");
        assert_eq!(title.r#type, "movie");
        assert_eq!(title.name, "The Matrix");
        assert!(title
            .poster
            .as_deref()
            .is_some_and(|poster| poster.starts_with("https://")));
        assert_eq!(
            title.background.as_deref(),
            Some("https://images.metahub.space/background/medium/tt0133093/img"),
            "the backdrop is read: Home's hero and the Title hero are drawn from it"
        );
        assert_eq!(
            title.logo.as_deref(),
            Some("https://images.metahub.space/logo/medium/tt0133093/img"),
            "the wordmark is read: a Title screen draws it over the backdrop"
        );
        assert_eq!(title.release_info.as_deref(), Some("1999"));
        assert_eq!(title.runtime.as_deref(), Some("136 min"));
        assert_eq!(title.imdb_rating.as_deref(), Some("8.7"));
        assert_eq!(title.genres, vec!["Action", "Sci-Fi"]);
        assert!(title
            .description
            .as_deref()
            .is_some_and(|description| description.contains("hacker")));
        assert_eq!(
            title.background.as_deref(),
            Some("https://images.metahub.space/background/medium/tt0133093/img"),
            "the backdrop a Title screen is drawn from"
        );
        assert_eq!(
            title.logo.as_deref(),
            Some("https://images.metahub.space/logo/medium/tt0133093/img"),
            "the wordmark a Title screen overlays on it"
        );
        assert!(
            title.videos.is_empty(),
            "a film has no Videos: {:?}",
            title.videos
        );
    }

    #[test]
    fn a_recorded_series_is_read_into_its_videos_in_the_addons_own_order() {
        let title = parsed(SERIES, &asked("series", "tt0903747"));

        assert_eq!(title.name, "Breaking Bad");
        assert_eq!(title.release_info.as_deref(), Some("2008–2013"));
        assert_eq!(title.runtime.as_deref(), Some("49 min"));
        assert_eq!(
            title
                .videos
                .iter()
                .map(|video| (video.season, video.episode))
                .collect::<Vec<_>>(),
            vec![
                (Some(0), Some(1)),
                (Some(1), Some(1)),
                (Some(1), Some(2)),
                (Some(1), Some(3)),
                (Some(2), Some(1)),
            ],
            "the Addon's order is the order, specials included"
        );

        let pilot = &title.videos[1];
        assert_eq!(pilot.id, "tt0903747:1:1");
        assert_eq!(pilot.name.as_deref(), Some("Pilot"));
        assert_eq!(
            pilot.thumbnail.as_deref(),
            Some("https://episodes.metahub.space/tt0903747/1/1/w780.jpg"),
            "Cinemeta sends every episode its own 16:9 still"
        );
        assert!(
            title.videos.iter().all(|video| video.thumbnail.is_some()),
            "the specials carry one too: {:?}",
            title
                .videos
                .iter()
                .map(|video| video.thumbnail.as_deref())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn every_video_carries_the_id_its_addon_indexes_it_by() {
        // The id is what Watch progress is recorded against and what a Stream is
        // asked for by, so it is the one field a Video exists to carry.
        let title = parsed(SERIES, &asked("series", "tt0903747"));
        let ids: Vec<&str> = title.videos.iter().map(|video| video.id.as_str()).collect();

        assert_eq!(
            ids,
            vec![
                "tt0903747:0:1",
                "tt0903747:1:1",
                "tt0903747:1:2",
                "tt0903747:1:3",
                "tt0903747:2:1",
            ]
        );
        assert_eq!(
            ids.iter().collect::<std::collections::HashSet<_>>().len(),
            ids.len(),
            "no two Videos share an id, which is how a client tells them apart"
        );
    }

    #[test]
    fn a_sparse_answer_is_a_title_with_what_it_has_rather_than_a_failure() {
        // An Addon is allowed to answer with the least a meta response can be.
        let title = parsed(SPARSE, &asked("movie", "tt0133093"));

        assert_eq!(title.id, "tt0133093");
        assert_eq!(title.r#type, "movie");
        assert_eq!(title.name, "The Matrix");
        assert_eq!(title.poster, None);
        assert_eq!(title.background, None, "no art to draw, and no failure");
        assert_eq!(title.logo, None);
        assert_eq!(title.description, None);
        assert_eq!(title.release_info, None);
        assert_eq!(title.runtime, None);
        assert_eq!(title.imdb_rating, None);
        assert!(title.genres.is_empty());
        assert!(title.videos.is_empty());
    }

    #[test]
    fn an_addon_that_knows_nothing_about_a_title_still_leaves_one_open() {
        // The SDK's own handler answers `{"meta": null}` when it has nothing.
        // That is an answer, not a failure: the identity the client opened it by
        // is what is left, and the window has the card it clicked as a fallback.
        for body in [r#"{"meta":null}"#, "{}"] {
            let title = parsed(body, &asked("series", "tt0903747"));

            assert_eq!(title.id, "tt0903747", "in {body}");
            assert_eq!(title.r#type, "series", "in {body}");
            assert_eq!(title.name, "tt0903747", "in {body}");
            assert_eq!(title.poster, None);
            assert!(title.videos.is_empty());
        }
    }

    #[test]
    fn a_title_is_the_item_the_client_asked_about_however_the_addon_answers() {
        // The identity is the client's: an Addon answering about some other item,
        // or omitting the id and the type, does not get to rename the Title the
        // client opened.
        for body in [
            r#"{"meta":{"id":"tt10838180","type":"series","name":"Something Else"}}"#,
            r#"{"meta":{"name":"One"}}"#,
        ] {
            let title = parsed(body, &asked("series", "tt0903747"));

            assert_eq!(title.id, "tt0903747", "in {body}");
            assert_eq!(title.r#type, "series", "in {body}");
        }
    }

    #[test]
    fn a_bit_of_an_answer_is_read_for_the_bits_it_has() {
        let title = parsed(
            r#"{"meta":{"id":"tt1","type":"movie","name":"One","genres":"Action","runtime":7}}"#,
            &asked("movie", "tt1"),
        );

        assert_eq!(title.name, "One");
        assert_eq!(
            title.genres,
            Vec::<String>::new(),
            "a field of the wrong shape is a field the Addon did not send"
        );
        assert_eq!(title.runtime, None);
    }

    #[test]
    fn a_video_that_cannot_be_read_is_dropped_rather_than_blanking_the_series() {
        let title = parsed(
            r#"{"meta":{"id":"tt1","type":"series","name":"One","videos":[
                {"id":"tt1:1:1","name":"Pilot","season":1,"episode":1},
                {"name":"no id, so nobody can play it","season":1,"episode":2},
                "not a video at all",
                {"id":"tt1:1:3","name":"Three","season":1,"number":3}
            ]}}"#,
            &asked("series", "tt1"),
        );

        assert_eq!(
            title
                .videos
                .iter()
                .map(|video| video.id.as_str())
                .collect::<Vec<_>>(),
            vec!["tt1:1:1", "tt1:1:3"],
            "the two Videos that read survive the two that do not"
        );
        assert_eq!(
            title.videos[1].episode,
            Some(3),
            "an episode numbered the SDK's way is read the same as one numbered Cinemeta's"
        );
    }

    #[test]
    fn a_video_carries_the_air_date_the_addon_gives_and_none_where_it_gives_none() {
        // Cinemeta sends the date twice — the protocol's `released` and its own
        // `firstAired` — and the SDK's type spells it `released`. Both are an
        // ISO 8601 instant; a Video carries the calendar day.
        let title = parsed(
            r#"{"meta":{"id":"tt1","type":"series","name":"One","videos":[
                {"id":"tt1:1:1","released":"2026-11-12T05:00:00.000Z"},
                {"id":"tt1:1:2","firstAired":"2026-11-19T05:00:00.000Z"},
                {"id":"tt1:1:3","released":"","firstAired":null},
                {"id":"tt1:1:4","released":null,"firstAired":""},
                {"id":"tt1:1:5","released":"not a date"},
                {"id":"tt1:1:6"}
            ]}}"#,
            &asked("series", "tt1"),
        );

        assert_eq!(title.videos[0].air_date.as_deref(), Some("2026-11-12"));
        assert_eq!(
            title.videos[1].air_date.as_deref(),
            Some("2026-11-19"),
            "Cinemeta's own spelling is the same date"
        );
        assert_eq!(title.videos[2].air_date, None, "an empty string is no date");
        assert_eq!(title.videos[3].air_date, None, "null is no date");
        assert_eq!(
            title.videos[4].air_date, None,
            "a date of the wrong shape is none"
        );
        assert_eq!(title.videos[5].air_date, None, "an absent field is no date");
    }

    #[test]
    fn a_video_is_named_by_either_name_the_protocol_spells_a_title_by() {
        // Cinemeta calls an episode's title `name`; the SDK's own type calls it
        // `title`.
        let title = parsed(
            r#"{"meta":{"id":"tt1","type":"series","name":"One","videos":[
                {"id":"tt1:1:1","title":"Pilot"}
            ]}}"#,
            &asked("series", "tt1"),
        );

        assert_eq!(title.videos[0].name.as_deref(), Some("Pilot"));
    }

    #[test]
    fn a_video_carries_its_description_from_overview_falling_back_to_description() {
        // Stremio Addons spell episode synopses as `overview` or `description`
        // (ADR-0044 §6). `overview` wins when non-empty; empty or
        // whitespace-only values fall back or normalize to `None`.
        let too_long = "a".repeat(MAX_STRING_LEN + 1);
        let title = parsed(
            &serde_json::json!({
                "meta": {
                    "id": "tt1",
                    "type": "series",
                    "name": "One",
                    "videos": [
                        { "id": "tt1:1:1", "overview": "  From overview.  ", "description": "From description." },
                        { "id": "tt1:1:2", "description": "  From description only. \n" },
                        { "id": "tt1:1:3", "overview": "   \t\n ", "description": "Fallback after blank overview." },
                        { "id": "tt1:1:4", "overview": "", "description": "   " },
                        { "id": "tt1:1:5", "overview": null, "description": null },
                        { "id": "tt1:1:6", "overview": 42, "description": "Fallback after wrong type." },
                        { "id": "tt1:1:7", "overview": too_long, "description": "Fallback after overlong." },
                        { "id": "tt1:1:8" }
                    ]
                }
            })
            .to_string(),
            &asked("series", "tt1"),
        );

        assert_eq!(
            title.videos[0].description.as_deref(),
            Some("From overview."),
            "overview takes precedence and outer whitespace is trimmed"
        );
        assert_eq!(
            title.videos[1].description.as_deref(),
            Some("From description only."),
            "description is used when overview is absent"
        );
        assert_eq!(
            title.videos[2].description.as_deref(),
            Some("Fallback after blank overview."),
            "whitespace-only overview falls back to description"
        );
        assert_eq!(
            title.videos[3].description, None,
            "empty and whitespace-only values normalize to None"
        );
        assert_eq!(title.videos[4].description, None);
        assert_eq!(
            title.videos[5].description.as_deref(),
            Some("Fallback after wrong type.")
        );
        assert_eq!(
            title.videos[6].description.as_deref(),
            Some("Fallback after overlong.")
        );
        assert_eq!(title.videos[7].description, None);
    }

    #[test]
    fn a_cached_video_without_description_deserializes_with_none() {
        // Existing cached `titles` rows in SQLite predating ADR-0044 §6 omit
        // `description` and must stay readable without a cache wipe.
        let cached: Video = serde_json::from_str(
            r#"{"id":"tt0903747:1:1","name":"Pilot","season":1,"episode":1,"thumbnail":null,"airDate":"2008-01-21"}"#,
        )
        .expect("a cached Video without description deserializes cleanly");

        assert_eq!(cached.id, "tt0903747:1:1");
        assert_eq!(cached.description, None);
    }

    #[test]
    fn a_video_id_is_read_as_an_episode_of_the_title_before_its_numbers() {
        assert_eq!(episode_of("tt0903747:1:2"), Some(("tt0903747", 1, 2)));
        assert_eq!(
            episode_of("kitsu:12345:1:1"),
            Some(("kitsu:12345", 1, 1)),
            "a title's own id is not always one part, so the numbers read from the right"
        );
        assert_eq!(
            episode_of("tt0903747:0:1"),
            Some(("tt0903747", 0, 1)),
            "specials"
        );

        for film in ["tt0133093", "tt0903747:1", ":1:1", ""] {
            assert_eq!(
                episode_of(film),
                None,
                "{film:?} does not end in two numbers, so it is not an episode"
            );
        }
    }

    #[test]
    fn fields_this_host_has_no_use_for_are_ignored_rather_than_refused() {
        // Cinemeta's meta carries `cast`, `director`, `trailers`, `links`,
        // `slug`, `popularities`, `imdb_id`, `moviedb_id` and a Video's
        // `rating` and `tvdb_id` beside the fields the Host reads,
        // and a Title that knows more than the Host does still opens.
        let title = parsed(SERIES, &asked("series", "tt0903747"));

        assert_eq!(title.imdb_rating.as_deref(), Some("9.5"));
        assert_eq!(title.genres, vec!["Crime", "Drama", "Thriller"]);
        assert!(
            title.videos[1]
                .description
                .as_deref()
                .is_some_and(|description| description.contains("chemistry teacher")),
            "the recorded series' episode descriptions are now read"
        );
    }

    #[test]
    fn art_of_a_shape_the_host_will_not_hold_is_art_the_addon_did_not_send() {
        // The same leniency every field gets: a backdrop or a still that is not
        // a string the Host will hold is absent rather than a refusal of the
        // whole answer.
        let title = parsed(
            r#"{"meta":{"id":"tt1","type":"series","name":"One",
                "background":7,"logo":"","videos":[{"id":"tt1:1:1","thumbnail":false}]}}"#,
            &asked("series", "tt1"),
        );

        assert_eq!(title.background, None);
        assert_eq!(title.logo, None, "an empty wordmark is no wordmark");
        assert_eq!(title.videos[0].thumbnail, None);

        let too_long = "https://example.org/".to_owned() + &"a".repeat(MAX_STRING_LEN);
        let title = parsed(
            &format!(
                r#"{{"meta":{{"id":"tt1","type":"movie","name":"One","background":"{too_long}"}}}}"#
            ),
            &asked("movie", "tt1"),
        );
        assert_eq!(
            title.background, None,
            "a backdrop too long to hold is no backdrop"
        );
    }

    #[test]
    fn a_body_that_is_not_a_meta_response_is_refused() {
        for body in [
            "",
            "not json at all",
            "<html>hello</html>",
            "[]",
            "\"a meta response\"",
            "5",
            "null",
        ] {
            assert!(
                matches!(
                    refused(body, &asked("movie", "tt1")),
                    MetaError::NotJson { .. }
                ),
                "{body:?} is not a meta response"
            );
        }
    }

    #[test]
    fn a_meta_that_is_not_an_object_is_refused_rather_than_read_as_no_title() {
        assert_eq!(
            refused(HOSTILE, &asked("movie", "tt1")),
            MetaError::WrongType {
                field: "meta".to_owned(),
                expected: "an object",
            },
            "an answer that is not about an item is a fact about the Addon"
        );
    }

    #[test]
    fn a_videos_list_that_is_not_a_list_is_refused_rather_than_read_as_a_film() {
        // Reading a lie as "no Videos" would turn a series into a film and hide
        // every episode; an answer that cannot be read is better than a wrong one.
        assert_eq!(
            refused(
                r#"{"meta":{"id":"tt1","type":"series","name":"One","videos":"every episode"}}"#,
                &asked("series", "tt1")
            ),
            MetaError::WrongType {
                field: "meta.videos".to_owned(),
                expected: "an array",
            }
        );
    }

    #[test]
    fn a_long_running_series_opens_with_every_one_of_its_videos() {
        let videos: Vec<_> = (1..=1242)
            .map(|episode| {
                serde_json::json!({ "id": format!("tt1:1:{episode}"), "season": 1, "episode": episode })
            })
            .collect();
        let body = serde_json::json!({
            "meta": { "id": "tt1", "type": "series", "name": "One", "videos": videos },
        })
        .to_string();

        assert_eq!(parsed(&body, &asked("series", "tt1")).videos.len(), 1242);
    }

    #[test]
    fn a_videos_list_longer_than_the_host_holds_is_refused() {
        let too_many = serde_json::json!({
            "meta": {
                "id": "tt1",
                "type": "series",
                "name": "One",
                "videos": vec![
                    serde_json::json!({ "id": "tt1:1:1", "season": 1, "episode": 1 });
                    MAX_VIDEOS + 1
                ],
            },
        })
        .to_string();

        assert_eq!(
            refused(&too_many, &asked("series", "tt1")),
            MetaError::TooLarge {
                field: "meta.videos".to_owned(),
                limit: MAX_VIDEOS,
            }
        );
    }

    #[test]
    fn a_body_longer_than_the_host_holds_is_refused_before_it_is_parsed() {
        let body = format!("{} {{", " ".repeat(MAX_META_BYTES));

        assert_eq!(
            refused(&body, &asked("movie", "tt1")),
            MetaError::TooLarge {
                field: "the meta response".to_owned(),
                limit: MAX_META_BYTES,
            }
        );
    }

    #[test]
    fn the_order_puts_the_numbered_seasons_ascending_and_the_specials_last() {
        let videos = vec![
            video_at("tt1:0:1", Some(0), Some(1)),
            video_at("tt1:2:1", Some(2), Some(1)),
            video_at("tt1:1:2", Some(1), Some(2)),
            video_at("tt1:1:1", Some(1), Some(1)),
            video_at("tt1:0:2", Some(0), Some(2)),
        ];

        assert_eq!(
            ordered_videos(&videos)
                .iter()
                .map(|video| video.id.as_str())
                .collect::<Vec<_>>(),
            vec!["tt1:1:1", "tt1:1:2", "tt1:2:1", "tt1:0:1", "tt1:0:2"],
            "numbered seasons ascending, their episodes by number, then the specials (ADR-0039 §1)"
        );
    }

    #[test]
    fn a_seasons_episodes_are_ordered_by_number_and_the_specials_keep_their_own_order() {
        // ADR-0039 §1: "then by episode within each season" for the numbered
        // seasons; the specials are "in their own order" — one run whose source
        // order is the truth, not a season to re-sort.
        let videos = vec![
            video_at("tt1:2:2", Some(2), Some(2)),
            video_at("tt1:1:3", Some(1), Some(3)),
            video_at("tt1:2:1", Some(2), Some(1)),
            video_at("tt1:1:1", Some(1), Some(1)),
            video_at("tt1:1:2", Some(1), Some(2)),
            video_at("tt1:0:2", Some(0), Some(2)),
            video_at("tt1:0:1", Some(0), Some(1)),
        ];

        assert_eq!(
            ordered_videos(&videos)
                .iter()
                .map(|video| video.id.as_str())
                .collect::<Vec<_>>(),
            vec!["tt1:1:1", "tt1:1:2", "tt1:1:3", "tt1:2:1", "tt1:2:2", "tt1:0:2", "tt1:0:1",],
            "E2 before E1 from the source is put right; the specials stay as they came"
        );
    }

    #[test]
    fn a_step_walks_the_numbered_run_and_never_crosses_into_the_specials() {
        let videos = vec![
            video_at("tt1:0:1", Some(0), Some(1)),
            video_at("tt1:2:1", Some(2), Some(1)),
            video_at("tt1:1:1", Some(1), Some(1)),
            video_at("tt1:0:2", Some(0), Some(2)),
        ];

        assert_eq!(
            next_video(&videos, "tt1:1:1").map(|video| video.id.as_str()),
            Some("tt1:2:1"),
            "the numbered seasons are one run"
        );
        assert_eq!(
            next_video(&videos, "tt1:2:1"),
            None,
            "the last numbered episode does not fall into the specials"
        );
        assert_eq!(
            previous_video(&videos, "tt1:1:1"),
            None,
            "the first numbered episode does not step back into the specials"
        );
        assert_eq!(
            next_video(&videos, "tt1:0:1").map(|video| video.id.as_str()),
            Some("tt1:0:2"),
            "inside the specials, next is the next special"
        );
        assert_eq!(next_video(&videos, "tt1:0:2"), None);
        assert_eq!(previous_video(&videos, "tt1:0:1"), None);
        assert_eq!(
            previous_video(&videos, "tt1:0:2").map(|video| video.id.as_str()),
            Some("tt1:0:1")
        );
    }

    fn video_at(id: &str, season: Option<u32>, episode: Option<u32>) -> Video {
        Video {
            id: id.to_owned(),
            name: None,
            season,
            episode,
            thumbnail: None,
            air_date: None,
            description: None,
        }
    }

    #[test]
    fn ratings_of_known_sources_are_read_in_the_addons_order() {
        let title = with_meta(serde_json::json!({ "app_extras": { "ratings": [
            { "source": "tomatoes", "value": 83, "scale": 100, "url": "https://example.org/x" },
            { "source": "imdb", "value": 8.7, "scale": 10 },
            { "source": "tomatoesAudience", "value": 0, "scale": 100 },
            { "source": "metacritic", "value": 100, "scale": 100 },
            { "source": "letterboxd", "value": 4.2, "scale": 5 },
            { "source": "rogerebert", "value": 1.5, "scale": 4 },
            { "source": "trakt", "value": 77, "scale": 100 },
            { "source": "tmdb", "value": 7.9, "scale": 10 },
            { "source": "mal", "value": 8.12, "scale": 10 }
        ] } }));

        assert_eq!(
            title.ratings,
            vec![
                rating(RatingSource::Tomatoes, 83.0, 100.0),
                rating(RatingSource::Imdb, 8.7, 10.0),
                rating(RatingSource::TomatoesAudience, 0.0, 100.0),
                rating(RatingSource::Metacritic, 100.0, 100.0),
                rating(RatingSource::Letterboxd, 4.2, 5.0),
                rating(RatingSource::Rogerebert, 1.5, 4.0),
                rating(RatingSource::Trakt, 77.0, 100.0),
                rating(RatingSource::Tmdb, 7.9, 10.0),
                rating(RatingSource::Mal, 8.12, 10.0),
            ]
        );
    }

    #[test]
    fn a_rating_the_host_cannot_hold_is_dropped_alone() {
        let title = with_meta(serde_json::json!({ "app_extras": { "ratings": [
            { "source": "someoneElse", "value": 5, "scale": 10 },
            { "source": "imdb", "value": "8.7", "scale": 10 },
            { "source": "imdb", "value": 11, "scale": 10 },
            { "source": "imdb", "value": -1, "scale": 10 },
            { "source": "imdb", "value": 5 },
            { "source": "imdb", "value": 0, "scale": 0 },
            { "source": "imdb", "value": 5, "scale": 1e30 },
            { "value": 5, "scale": 10 },
            "not a rating",
            { "source": "trakt", "value": 70, "scale": 100 },
            { "source": "trakt", "value": 10, "scale": 100 }
        ] } }));

        assert_eq!(
            title.ratings,
            vec![rating(RatingSource::Trakt, 70.0, 100.0)],
            "the one that reads survives, once per source"
        );
    }

    #[test]
    fn the_local_certification_is_preferred_and_the_other_stands_in() {
        let certified =
            |extras: Value| with_meta(serde_json::json!({ "app_extras": extras })).certification;

        assert_eq!(
            certified(serde_json::json!({ "certification": "R", "certificationLocal": "12" })),
            Some("12".to_owned())
        );
        for local in [
            serde_json::json!(null),
            serde_json::json!(" "),
            serde_json::json!(12),
        ] {
            assert_eq!(
                certified(serde_json::json!({ "certification": "R", "certificationLocal": local })),
                Some("R".to_owned()),
                "{local} is no local certification"
            );
        }
        assert_eq!(
            certified(serde_json::json!({ "certification": false })),
            None
        );
        assert_eq!(
            certified(serde_json::json!({ "certification": "a".repeat(MAX_STRING_LEN + 1) })),
            None
        );
    }

    #[test]
    fn a_tagline_is_read_where_it_is_text_the_host_will_hold() {
        let tagline = |value: Value| with_meta(serde_json::json!({ "tagline": value })).tagline;

        assert_eq!(
            tagline(serde_json::json!("A line.")),
            Some("A line.".to_owned())
        );
        for value in [
            serde_json::json!(7),
            serde_json::json!("  "),
            serde_json::json!("a".repeat(MAX_STRING_LEN + 1)),
        ] {
            assert_eq!(tagline(value), None);
        }
    }

    #[test]
    fn a_cast_is_the_first_named_people() {
        let mut people = vec![
            serde_json::json!({ "name": "A", "character": "B", "photo": "https://example.org/a", "tmdbId": 1 }),
            serde_json::json!({ "character": "no name" }),
            serde_json::json!({ "name": "" }),
            serde_json::json!("not a person"),
            serde_json::json!({ "name": "C", "character": null, "photo": 4, "tvdbId": 9 }),
        ];
        people.extend((0..30).map(|n| serde_json::json!({ "name": format!("P{n}") })));
        let title = with_meta(serde_json::json!({ "app_extras": { "cast": people } }));

        assert_eq!(title.cast.len(), 20);
        assert_eq!(
            title.cast[0],
            Person {
                name: "A".to_owned(),
                character: Some("B".to_owned()),
                photo: Some("https://example.org/a".to_owned()),
                tmdb_id: Some(1),
            }
        );
        assert_eq!(
            title.cast[1],
            Person {
                name: "C".to_owned(),
                character: None,
                photo: None,
                tmdb_id: None,
            }
        );
    }

    #[test]
    fn a_tmdb_id_is_a_positive_whole_number_or_nothing() {
        let id = |value: Value| {
            with_meta(serde_json::json!({ "app_extras": { "cast": [
                { "name": "A", "tmdbId": value }
            ] } }))
            .cast[0]
                .tmdb_id
        };

        assert_eq!(id(serde_json::json!(42)), Some(42));
        for value in [
            serde_json::json!(0),
            serde_json::json!(-1),
            serde_json::json!(1.5),
            serde_json::json!("42"),
            serde_json::json!(u64::from(u32::MAX) + 1),
        ] {
            assert_eq!(id(value.clone()), None, "{value}");
        }
    }

    #[test]
    fn directors_and_writers_are_the_first_named_people_without_a_character() {
        let both = serde_json::json!({
            "name": "A", "character": "A", "photo": "https://example.org/a", "tmdbId": 7
        });
        let mut directors = vec![both.clone(), serde_json::json!({ "character": "no name" })];
        directors.extend((0..20).map(|n| serde_json::json!({ "name": format!("D{n}") })));
        let title = with_meta(serde_json::json!({ "app_extras": {
            "directors": directors,
            "writers": [both]
        } }));
        let person = Person {
            name: "A".to_owned(),
            character: None,
            photo: Some("https://example.org/a".to_owned()),
            tmdb_id: Some(7),
        };

        assert_eq!(title.directors.len(), 10);
        assert_eq!(title.directors[0], person);
        assert_eq!(title.writers, vec![person], "one who does both is in both");
    }

    #[test]
    fn directors_and_writers_that_are_not_lists_are_empty_and_nothing_stands_in() {
        for extras in [
            serde_json::json!({}),
            serde_json::json!({ "directors": null, "writers": null }),
            serde_json::json!({ "directors": "A", "writers": {} }),
        ] {
            let title = with_meta(serde_json::json!({
                "director": ["A"], "writer": "B", "app_extras": extras
            }));

            assert!(title.directors.is_empty(), "in {extras}");
            assert!(title.writers.is_empty(), "in {extras}");
        }
    }

    #[test]
    fn facts_that_are_absent_or_of_the_wrong_shape_are_facts_the_title_lacks() {
        for extras in [
            serde_json::json!(null),
            serde_json::json!("extras"),
            serde_json::json!({}),
            serde_json::json!({ "ratings": {}, "cast": "everyone" }),
        ] {
            let title = with_meta(serde_json::json!({ "app_extras": extras }));

            assert!(title.ratings.is_empty(), "in {extras}");
            assert!(title.cast.is_empty(), "in {extras}");
            assert_eq!(title.certification, None, "in {extras}");
            assert_eq!(title.tagline, None, "in {extras}");
        }
    }

    #[test]
    fn a_title_survives_the_json_it_is_cached_as() {
        let title = with_meta(serde_json::json!({ "tagline": "A line.", "app_extras": {
            "certification": "R",
            "cast": [{ "name": "A", "tmdbId": 1 }],
            "directors": [{ "name": "B" }],
            "writers": [{ "name": "C" }],
            "ratings": [
                { "source": "letterboxd", "value": 4.2, "scale": 5 },
                { "source": "tomatoes", "value": 83, "scale": 100 }
            ]
        } }));
        let written = serde_json::to_string(&title).expect("a Title serializes");

        assert!(
            written.contains(r#"{"source":"letterboxd","value":4.2,"scale":5}"#),
            "a score is written as the number it is: {written}"
        );
        assert!(written.contains(r#""value":83,"scale":100"#), "{written}");
        assert_eq!(
            serde_json::from_str::<Title>(&written).expect("it reads back"),
            title
        );
    }

    #[test]
    fn a_title_cached_without_the_facts_still_reads() {
        let cached: Title = serde_json::from_str(
            r#"{"addon":null,"id":"tmdb:1","key":{"kind":"tmdb","id":1},"type":"movie",
                "name":"One","poster":null,"background":null,"logo":null,"description":null,
                "releaseInfo":null,"runtime":null,"imdbRating":null,"genres":[],"videos":[]}"#,
        )
        .expect("an earlier Host's Title deserializes");

        assert!(cached.ratings.is_empty());
        assert!(cached.cast.is_empty());
        assert!(cached.directors.is_empty());
        assert!(cached.writers.is_empty());
        assert_eq!(cached.certification, None);
        assert_eq!(cached.tagline, None);
    }

    fn with_meta(meta: Value) -> Title {
        parsed(
            &serde_json::json!({ "meta": meta }).to_string(),
            &asked("movie", "tt1"),
        )
    }

    fn rating(source: RatingSource, value: f64, scale: f64) -> Rating {
        Rating {
            source,
            value: Score::new(value).expect("a score"),
            scale: Score::new(scale).expect("a scale"),
        }
    }

    #[test]
    fn the_wire_shape_is_the_declared_one() {
        let title = parsed(MOVIE, &asked("movie", "tt0133093"));
        let published = serde_json::to_value(&title).expect("a Title serializes");

        assert_eq!(published["addon"], "com.linvo.cinemeta");
        assert_eq!(published["type"], "movie");
        assert_eq!(published["releaseInfo"], "1999");
        assert_eq!(published["imdbRating"], "8.7");
        assert_eq!(
            published["background"], "https://images.metahub.space/background/medium/tt0133093/img",
            "the art rides the answer to the client that opened the Title"
        );
        assert_eq!(
            published["logo"],
            "https://images.metahub.space/logo/medium/tt0133093/img"
        );
        assert_eq!(
            published["videos"],
            serde_json::json!([]),
            "the wire shape is camelCased for a JavaScript client"
        );
    }
}
