//! The merge between the Host's Watch progress and a Stremio account's library
//! (#30): a pure decision surface, with no I/O in it.
//!
//! The two sides keep the same fact in different shapes, and a merge that treats
//! them alike loses data:
//!
//! - **A position** is one per *Title* on Stremio's side — the library item
//!   carries the Video last played, how far in, and when — and one per *Video* on
//!   the Host's. Two writes to it disagree by *time*, so the newest wins.
//! - **The watched bitfield** is Stremio's record of *which episodes of a series
//!   are watched*: `{anchor video}:{anchor length}:{base64 of zlib of bits}`, the
//!   bit at an episode's place in the Title's own list of Videos. It disagrees by
//!   *union*: watching episode 5 here and episode 6 there is both watched, and a
//!   position written after must not erase either. Taking the newer of two
//!   bitfields whole would lose whichever side was older.
//!
//! [`merge`] decides one Title at a time and says what to change on each side;
//! the Host does the reading and writing around it.

use std::io::{Read, Write};

use base64::Engine as _;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::{json, Map, Value};

use crate::meta::{self, Video};
use crate::progress::{finished, TitleStub, WatchProgress};
use crate::request::VideoRef;
use crate::stremio::SyncError;
use crate::tmdb::{self, TmdbId};

/// The most of a decompressed bitfield the Host will read: thirty-two thousand
/// episodes, which is no series.
const MAX_BITS_BYTES: u64 = 4096;

/// A position this close to another is the same position: Stremio keeps
/// milliseconds and the Host seconds, and neither is the unit a resume is
/// placed to.
const SAME_POSITION: f64 = 1.0;

/// A run of bits, least significant bit first within each byte — Stremio's
/// `BitField8`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BitField {
    bytes: Vec<u8>,
}

impl BitField {
    /// Read the `base64(zlib(bytes))` form.
    pub fn decode(encoded: &str) -> Result<Self, SyncError> {
        let malformed = |detail: &str| SyncError::Malformed {
            detail: format!("a watched bitfield {detail}"),
        };
        let compressed = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|_| malformed("is not base64"))?;
        let mut bytes = Vec::new();
        ZlibDecoder::new(compressed.as_slice())
            .take(MAX_BITS_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| malformed("is not zlib"))?;
        if bytes.len() as u64 > MAX_BITS_BYTES {
            return Err(malformed("is larger than the Host will read"));
        }
        Ok(Self { bytes })
    }

    /// The `base64(zlib(bytes))` form.
    pub fn encode(&self) -> String {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        // Writing into a Vec cannot fail.
        let _ = encoder.write_all(&self.bytes);
        let compressed = encoder.finish().unwrap_or_default();
        base64::engine::general_purpose::STANDARD.encode(compressed)
    }

    /// Whether bit `index` is set. A bit past the end is unset.
    pub fn get(&self, index: usize) -> bool {
        self.bytes
            .get(index / 8)
            .is_some_and(|byte| (byte >> (index % 8)) & 1 == 1)
    }

    /// Set or clear bit `index`, growing the run to hold it.
    pub fn set(&mut self, index: usize, value: bool) {
        let byte = index / 8;
        if byte >= self.bytes.len() {
            self.bytes.resize(byte + 1, 0);
        }
        if value {
            self.bytes[byte] |= 1 << (index % 8);
        } else {
            self.bytes[byte] &= !(1 << (index % 8));
        }
    }
}

/// Stremio's record of which episodes of a Title are watched, with the anchor it
/// is aligned by.
///
/// The bit at index *i* is the *i*th Video of the Title — in the order the Addon
/// lists them *when this was written*. The Addon's list changes (an episode is
/// added in the middle), and the anchor is how a reader realigns: the last
/// watched Video, and how far into the list it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchedField {
    anchor_video: String,
    anchor_length: usize,
    bits: BitField,
}

impl WatchedField {
    /// Read `{anchor video}:{anchor length}:{bitfield}`. The anchor's id carries
    /// colons of its own, so the two fields on the right are taken first.
    pub fn parse(text: &str) -> Result<Self, SyncError> {
        let mut parts: Vec<&str> = text.split(':').collect();
        if parts.len() < 3 {
            return Err(SyncError::Malformed {
                detail: "a watched field has too few parts".to_owned(),
            });
        }
        let bits = BitField::decode(parts.pop().unwrap_or_default())?;
        let anchor_length = parts
            .pop()
            .and_then(|length| length.parse::<usize>().ok())
            .ok_or_else(|| SyncError::Malformed {
                detail: "a watched field's anchor length is not a number".to_owned(),
            })?;

        Ok(Self {
            anchor_video: parts.join(":"),
            anchor_length,
            bits,
        })
    }

    /// The field that says exactly these Videos, in this order, are watched.
    pub fn from_flags(flags: &[bool], order: &[String]) -> Self {
        let last = flags.iter().rposition(|flag| *flag).unwrap_or(0);
        // A byte for every eight Videos, set or not, as Stremio writes it.
        let mut bits = BitField {
            bytes: vec![0; flags.len().div_ceil(8)],
        };
        for (index, flag) in flags.iter().enumerate() {
            if *flag {
                bits.set(index, true);
            }
        }
        Self {
            anchor_video: order
                .get(last)
                .cloned()
                .unwrap_or_else(|| "undefined".to_owned()),
            anchor_length: last + 1,
            bits,
        }
    }

    /// Which of `order` this says are watched, realigned by the anchor.
    ///
    /// Where the anchor is at the place it was written, nothing moves; where the
    /// Addon's list has grown or shrunk before it, the whole run shifts with it;
    /// and an anchor that is gone from the list is read as written, because that
    /// is the better guess than reading nothing.
    pub fn resolve(&self, order: &[String]) -> Vec<bool> {
        let shift = match order.get(self.anchor_length.wrapping_sub(1)) {
            Some(video) if *video == self.anchor_video => 0,
            _ => order
                .iter()
                .position(|video| *video == self.anchor_video)
                .map_or(0, |at| at as isize + 1 - self.anchor_length as isize),
        };

        (0..order.len())
            .map(|index| {
                usize::try_from(index as isize - shift).is_ok_and(|from| self.bits.get(from))
            })
            .collect()
    }

    pub fn encode(&self) -> String {
        format!(
            "{}:{}:{}",
            self.anchor_video,
            self.anchor_length,
            self.bits.encode()
        )
    }
}

/// A library item as Stremio holds it.
///
/// Kept as the document it arrived as: it carries fields the Host has no use for
/// (`temp`, `removed`, `behaviorHints`, the notification flags), and writing it
/// back with only the fields the Host reads would erase them from the account.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteItem {
    raw: Value,
}

impl RemoteItem {
    /// A library item, or why this is not one: it needs an `_id` and is an
    /// object.
    pub fn parse(raw: Value) -> Result<Self, SyncError> {
        let id = raw.get("_id").and_then(Value::as_str);
        if !raw.is_object() || id.is_none_or(str::is_empty) {
            return Err(SyncError::Malformed {
                detail: "a library item has no `_id`".to_owned(),
            });
        }
        Ok(Self { raw })
    }

    /// A library item for a Title the account has never held, under `id`.
    fn created_with_id(latest: &WatchProgress, id: &str, now: i64) -> Self {
        Self::blank(&latest.title, id, now)
    }

    /// A new item for `title` under `id`, with nothing watched.
    pub(crate) fn blank(title: &TitleStub, id: &str, now: i64) -> Self {
        let stamp = iso_from_millis(now);
        Self {
            raw: json!({
                "_id": id,
                "name": title.name(),
                "type": title.r#type(),
                "poster": title.poster().unwrap_or(""),
                "posterShape": "poster",
                // Watching never saves: the item is in Continue watching and
                // not in the Library (ADR-0061 §3).
                "removed": true,
                "temp": true,
                "_ctime": stamp,
                "_mtime": stamp,
                "state": {
                    "lastWatched": null,
                    "timeWatched": 0,
                    "timeOffset": 0,
                    "overallTimeWatched": 0,
                    "timesWatched": 0,
                    "flaggedWatched": 0,
                    "duration": 0,
                    "video_id": null,
                    "watched": null,
                    "noNotif": false
                },
                "behaviorHints": {}
            }),
        }
    }

    /// The document, to be written back.
    pub fn into_value(self) -> Value {
        self.raw
    }

    pub fn id(&self) -> &str {
        self.raw
            .get("_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    /// Whether the account has removed the Title from its Library. The document
    /// stays; this is the flag that hides it from the room.
    pub fn removed(&self) -> bool {
        self.raw
            .get("removed")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    /// Whether Stremio shows it in its own Continue watching.
    pub(crate) fn in_continue_watching(&self) -> bool {
        let temporary = self.raw.get("temp").and_then(Value::as_bool) == Some(true);
        self.r#type() != Some("other")
            && (!self.removed() || temporary)
            && self.offset_seconds().is_some()
    }

    /// The name the account saved with the item, where it has one.
    pub fn name(&self) -> Option<&str> {
        self.text("name")
    }

    /// The item's content type: `movie`, `series`, …
    pub fn r#type(&self) -> Option<&str> {
        self.text("type")
    }

    /// The poster the account saved with the item, where it has one.
    pub fn poster(&self) -> Option<&str> {
        self.text("poster")
    }

    /// The shape the account recorded for the poster.
    pub fn poster_shape(&self) -> Option<&str> {
        self.text("posterShape")
    }

    /// When the item was last modified, in milliseconds since the Unix epoch.
    pub fn mtime(&self) -> Option<i64> {
        self.raw
            .get("_mtime")
            .and_then(Value::as_str)
            .and_then(millis_from_iso)
    }

    /// The Video the account last played in this Title.
    pub fn video_id(&self) -> Option<&str> {
        let state = self.raw.get("state")?;
        state
            .get("video_id")
            .or_else(|| state.get("videoId"))
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
    }

    /// How far into it, in seconds — `None` where it was left at the start.
    pub fn offset_seconds(&self) -> Option<f64> {
        self.number("timeOffset")
            .filter(|millis| *millis > 0.0)
            .map(|millis| millis / 1000.0)
    }

    /// How long that Video is, in seconds, where Stremio knows.
    pub fn duration_seconds(&self) -> Option<f64> {
        self.number("duration")
            .filter(|millis| *millis > 0.0)
            .map(|millis| millis / 1000.0)
    }

    /// How many times the account has watched this Title through. For a film
    /// that is the watched bit; for a series it is a count, and the episodes are
    /// the bitfield's.
    pub fn times_watched(&self) -> u64 {
        self.number("timesWatched").map_or(0, |count| count as u64)
    }

    /// The episodes the account says are watched, where it says.
    pub fn watched(&self) -> Option<WatchedField> {
        self.raw
            .get("state")?
            .get("watched")?
            .as_str()
            .and_then(|text| WatchedField::parse(text).ok())
    }

    fn number(&self, field: &str) -> Option<f64> {
        self.raw.get("state")?.get(field)?.as_f64()
    }

    fn text(&self, field: &str) -> Option<&str> {
        self.raw
            .get(field)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    }

    fn state(&mut self) -> &mut Map<String, Value> {
        let object = self
            .raw
            .as_object_mut()
            .expect("a library item is an object: parse() checked");
        if !object.get("state").is_some_and(Value::is_object) {
            object.insert("state".to_owned(), json!({}));
        }
        object
            .get_mut("state")
            .and_then(Value::as_object_mut)
            .expect("the state was just made an object")
    }

    /// Place the account's position at `entry`, using `video_id` as the
    /// account's spelling for the Video.
    fn place_video(&mut self, video_id: &str, entry: &WatchProgress) {
        let key = if self.raw["state"].get("videoId").is_some() {
            "videoId"
        } else {
            "video_id"
        };
        let state = self.state();
        state.insert(key.to_owned(), json!(video_id));
        state.insert(
            "timeOffset".to_owned(),
            json!(entry.position.map_or(0, seconds_to_millis)),
        );
        state.insert(
            "duration".to_owned(),
            json!(entry.duration.map_or(0, seconds_to_millis)),
        );
        state.insert(
            "lastWatched".to_owned(),
            json!(iso_from_millis(entry.updated_at)),
        );
    }

    fn rewind(&mut self) {
        self.state().insert("timeOffset".to_owned(), json!(0));
    }

    fn mark_watched(&mut self, field: &WatchedField) {
        self.state()
            .insert("watched".to_owned(), json!(field.encode()));
    }

    /// A removed item that is being watched is in Continue watching there, and
    /// stays removed.
    fn keep_as_temporary(&mut self) {
        if self.removed() {
            if let Some(object) = self.raw.as_object_mut() {
                object.insert("temp".to_owned(), json!(true));
            }
        }
    }

    /// The watched field as written, whether or not it can be read.
    fn watched_text(&self) -> Option<&str> {
        self.raw
            .get("state")?
            .get("watched")?
            .as_str()
            .filter(|text| !text.is_empty())
    }

    fn mark_watched_once(&mut self) {
        self.state().insert("timesWatched".to_owned(), json!(1));
    }

    /// Save the item to the Library, or take it off (ADR-0061 §1), stamped as
    /// a change so that other clients take it.
    pub(crate) fn set_saved(&mut self, saved: bool, now: i64) {
        if let Some(object) = self.raw.as_object_mut() {
            object.insert("removed".to_owned(), json!(!saved));
            object.insert("temp".to_owned(), json!(false));
        }
        self.touch(now);
    }

    /// Whether the owner has saved it, and not only watched it.
    pub(crate) fn is_saved(&self) -> bool {
        !self.removed() && self.raw.get("temp").and_then(Value::as_bool) != Some(true)
    }

    /// The Host's position, where it was written after the item. A write that
    /// moves `_mtime` would otherwise make the account's older position look
    /// newest, and the next pull would take it over the Host's (#552).
    pub(crate) fn carry_progress(&mut self, latest: &WatchProgress, account_id: &str) {
        if latest.updated_at <= self.mtime().unwrap_or(0) {
            return;
        }
        if latest.dismissed {
            if self.offset_seconds().is_some() {
                self.rewind();
            }
            return;
        }
        let movie = latest.title.r#type() == "movie";
        let Some(video) = to_remote_video(latest.title.id(), account_id, &latest.video.id, movie)
        else {
            return;
        };
        if self.video_id() != Some(video.as_str())
            || differs(self.offset_seconds(), latest.position)
            || differs(self.duration_seconds(), latest.duration)
        {
            self.place_video(&video, latest);
        }
    }

    /// A new item that saving creates is stamped as watched at once, as
    /// Stremio's own client does.
    pub(crate) fn watched_now_if_never(&mut self, now: i64) {
        let state = self.state();
        if state.get("lastWatched").is_none_or(Value::is_null) {
            state.insert("lastWatched".to_owned(), json!(iso_from_millis(now)));
        }
    }

    pub(crate) fn touch(&mut self, now: i64) {
        if let Some(object) = self.raw.as_object_mut() {
            object.insert("_mtime".to_owned(), json!(iso_from_millis(now)));
        }
    }
}

/// What a merge decided, for one Title.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Merged {
    /// Host entries that changed — to be written locally. A Video the account
    /// played that the Host had no entry for is among them, carried by the Title
    /// the Host already knows.
    pub local: Vec<WatchProgress>,
    /// The library item the account should hold now, or `None` where it already
    /// holds it.
    pub remote: Option<RemoteItem>,
}

/// A Title's Videos in the order Stremio indexes its watched field by
/// (`stremio-core`, `LibraryItemState::watched_bitfield`): season, then episode,
/// then release, a missing one first. So the specials lead, unlike in the order
/// the Host draws. A Video not numbered by both counts as neither.
pub(crate) fn account_order(videos: &[Video]) -> Vec<&Video> {
    let mut ordered: Vec<&Video> = videos.iter().collect();
    ordered.sort_by_key(|video| (video.season.zip(video.episode), video.air_date.as_deref()));
    ordered
}

/// Respell a Title's Videos into the Stremio account's `{imdb}:{s}:{e}` form.
///
/// Uses each Video's `(season, episode)` numbers rather than any Addon's id
/// spelling so a TMDB Title's Video order needs no source Addon. A `tmdb:`
/// Video with no season/episode numbers is dropped so `tmdb:` never enters a
/// watched bitfield or its anchor.
pub(crate) fn respell_order(account_id: &str, videos: &[Video]) -> Vec<String> {
    account_order(videos)
        .into_iter()
        .filter_map(|video| match (video.season, video.episode) {
            (Some(season), Some(episode)) => Some(format!("{account_id}:{season}:{episode}")),
            _ if !video.id.starts_with("tmdb:") => Some(video.id.clone()),
            _ => None,
        })
        .collect()
}

/// The id the account's item spells its Videos under, or `None` where writing
/// would mean guessing.
///
/// A film's is the item's own. A series shows it in its `video_id` and in the
/// anchor of its watched field, which are the Addon's Video ids and so may be
/// under another of the Title's ids than the item's `_id`. Everything shown has
/// to agree and be one of `title_ids`, the ids the Title is known by.
pub(crate) fn spelling_of(item: &RemoteItem, title_ids: &[String]) -> Option<String> {
    if item.r#type() == Some("movie") {
        return Some(item.id().to_owned());
    }
    let anchor = match item.watched_text() {
        Some(text) => Some(WatchedField::parse(text).ok()?.anchor_video),
        None => None,
    };
    let mut spelling: Option<&str> = None;
    // `undefined` is what Stremio anchors a field with nothing watched on.
    let shown = [item.video_id(), anchor.as_deref()];
    for video in shown.into_iter().flatten().filter(|id| *id != "undefined") {
        let (prefix, _, _) = meta::episode_of(video)?;
        let known = prefix == item.id() || title_ids.iter().any(|id| id == prefix);
        if !known || spelling.is_some_and(|other| other != prefix) {
            return None;
        }
        spelling = Some(prefix);
    }
    spelling.map(str::to_owned)
}

/// Convert a local Video id to the account's spelling, `account_id` being what
/// the account spells the Title's Videos under.
///
/// Returns `None` where the id cannot be spelled that way.
pub(crate) fn to_remote_video(
    local_title_id: &str,
    account_id: &str,
    local_video_id: &str,
    is_movie: bool,
) -> Option<String> {
    let tmdb_title = local_title_id
        .strip_prefix("tmdb:")
        .and_then(TmdbId::parse)
        .is_some();
    if tmdb_title || account_id != local_title_id {
        if is_movie {
            Some(account_id.to_owned())
        } else {
            meta::episode_of(local_video_id)
                .map(|(_, season, episode)| format!("{account_id}:{season}:{episode}"))
        }
    } else if local_video_id.starts_with("tmdb:") {
        None
    } else {
        Some(local_video_id.to_owned())
    }
}

/// The inverse: an account Video id in the local Title's spelling.
pub(crate) fn to_local_video(
    local_title_id: &str,
    account_id: &str,
    remote_video_id: &str,
    is_movie: bool,
) -> Option<String> {
    if let Some(tmdb_id) = local_title_id.strip_prefix("tmdb:").and_then(TmdbId::parse) {
        if is_movie {
            Some(tmdb::video_spelling(tmdb_id, None))
        } else {
            meta::episode_of(remote_video_id)
                .map(|(_, season, episode)| tmdb::video_spelling(tmdb_id, Some((season, episode))))
        }
    } else if account_id != local_title_id {
        if is_movie {
            Some(local_title_id.to_owned())
        } else {
            meta::episode_of(remote_video_id)
                .map(|(_, season, episode)| format!("{local_title_id}:{season}:{episode}"))
        }
    } else {
        Some(remote_video_id.to_owned())
    }
}

/// The `tmdb:<id>` ids an item names anywhere this Host writes one.
fn tmdb_ids_in(item: &RemoteItem) -> impl Iterator<Item = String> + '_ {
    [Some(item.id()), item.video_id(), item.watched_text()]
        .into_iter()
        .flatten()
        .filter_map(|text| {
            let number = text.strip_prefix("tmdb:")?.split(':').next()?;
            Some(format!("tmdb:{number}"))
        })
}

/// Whether a library item is safe to write to a Stremio account: it names no
/// `tmdb:` id that the item the account already `held` did not. Creating, with
/// nothing held, therefore puts none there (ADR-0061 §2).
pub(crate) fn is_account_safe(item: &RemoteItem, held: Option<&RemoteItem>) -> bool {
    tmdb_ids_in(item).all(|id| held.is_some_and(|held| tmdb_ids_in(held).any(|other| other == id)))
}

/// Merge one Title's Watch progress with the account's library item for it,
/// mapping between the Host's Title identity (e.g. `tmdb:1396`) and the one the
/// account spells its Videos under (`account_id`: see [`spelling_of`]).
///
/// An `account_id` that is not IMDb's is refused unless the item `remote` holds
/// already names it, so no `tmdb:` id is ever newly put on the account.
/// `order`, when provided, must already be in the account's spelling
/// (via [`respell_order`]).
pub fn merge_for_account(
    local: &[WatchProgress],
    remote: Option<&RemoteItem>,
    order: Option<&[String]>,
    account_id: &str,
    now: i64,
) -> Merged {
    let held = remote.is_some_and(|item| tmdb_ids_in(item).any(|id| id == account_id));
    if !tmdb::is_imdb_id(account_id) && !held {
        return Merged::default();
    }
    merge_inner(local, remote, order, Some(account_id), now)
}

/// Merge one Title's Watch progress with the account's library item for it.
///
/// - `local` is every entry the Host has in the Title; with none, there is no
///   card to draw anything from and nothing to merge.
/// - `remote` is the account's item, where it has one.
/// - `order` is the Title's Videos in the Addon's order, where the Host could
///   get it. It is what places an episode in the bitfield, so without it the
///   bitfield is left alone and only positions are merged.
/// - `now` stamps what is written to the account.
///
/// **Positions** go to whichever side wrote last. The account's position is
/// pulled into the Video it names when it is newer than the Host's entry for that
/// Video; the Host's most recent entry is pushed when it is newer than the
/// account's item. **Watched** is a union: an episode watched on either side is
/// watched on both, and no position ever clears it.
pub fn merge(
    local: &[WatchProgress],
    remote: Option<&RemoteItem>,
    order: Option<&[String]>,
    now: i64,
) -> Merged {
    merge_inner(local, remote, order, None, now)
}

fn merge_inner(
    local: &[WatchProgress],
    remote: Option<&RemoteItem>,
    order: Option<&[String]>,
    account_id: Option<&str>,
    now: i64,
) -> Merged {
    let Some(latest) = local.iter().max_by_key(|entry| entry.updated_at) else {
        return Merged::default();
    };
    let local_title_id = latest.title.id();
    let remote_title_id = account_id.unwrap_or(local_title_id);
    let movie = latest.title.r#type() == "movie";
    let map_to_local = |remote_video_id: &str| -> Option<String> {
        match account_id {
            Some(id) => to_local_video(local_title_id, id, remote_video_id, movie),
            None => Some(remote_video_id.to_owned()),
        }
    };
    let map_to_remote = |local_video_id: &str| -> Option<String> {
        match account_id {
            Some(id) => to_remote_video(local_title_id, id, local_video_id, movie),
            None => Some(local_video_id.to_owned()),
        }
    };

    let remote_time = remote.and_then(RemoteItem::mtime).unwrap_or(0);
    let mut entries = local.to_vec();
    let mut changed: Vec<usize> = Vec::new();

    // A Title removed from the row comes back only for a position the account
    // wrote after the removal (ADR-0051).
    let kept_off = latest.dismissed
        && (remote_time <= latest.updated_at
            || remote.and_then(RemoteItem::offset_seconds).is_none());

    // The account's position, pulled in where it is newer than the Host's.
    let pulled = remote.filter(|_| !kept_off);
    if let (Some(remote), Some(remote_video_id)) = (pulled, pulled.and_then(RemoteItem::video_id)) {
        if let Some(video_id) = map_to_local(remote_video_id) {
            let held = entries.iter().position(|entry| entry.video.id == video_id);
            let newer = held.is_none_or(|at| remote_time > entries[at].updated_at);
            let position = remote.offset_seconds();
            let duration = remote.duration_seconds();

            if newer {
                match held {
                    Some(at) => {
                        let entry = &mut entries[at];
                        if differs(entry.position, position)
                            || differs(entry.duration, duration)
                            || entry.dismissed
                        {
                            entry.dismissed = false;
                            entry.position = position;
                            entry.duration = duration.or(entry.duration);
                            entry.watched |= position
                                .zip(entry.duration)
                                .is_some_and(|(at, of)| finished(at, of, &[]));
                            entry.updated_at = remote_time;
                            changed.push(at);
                        }
                    }
                    None => {
                        if let Ok(video) = VideoRef::parse(&latest.video.r#type, &video_id) {
                            let mut entry = WatchProgress::starting(
                                video,
                                latest.title.clone(),
                                position,
                                remote_time,
                            );
                            entry.duration = duration;
                            entry.watched = position
                                .zip(duration)
                                .is_some_and(|(at, of)| finished(at, of, &[]));
                            entries.push(entry);
                            changed.push(entries.len() - 1);
                        }
                    }
                }
            }
        }
    }

    let latest_remote_video = map_to_remote(&latest.video.id);
    // A removal has nothing to take off an account that never held the Title.
    if remote.is_none() && (latest_remote_video.is_none() || latest.dismissed) {
        changed.sort_unstable();
        changed.dedup();
        return Merged {
            local: changed.into_iter().map(|at| entries[at].clone()).collect(),
            remote: None,
        };
    }

    let mut item = remote
        .cloned()
        .unwrap_or_else(|| RemoteItem::created_with_id(latest, remote_title_id, now));
    let mut dirty = remote.is_none();

    // The Host's most recent position, pushed where it is newer than the
    // account's (or when creating a new item on the account). Judged on the
    // entry as it was *before* the pull above: a pull is for a Video the
    // account wrote later than the Host, and a push is for one the Host wrote
    // later than the account, so they never name one Video.
    if latest.dismissed {
        // What Stremio writes for "remove from Continue watching": the position
        // goes to zero and nothing else moves (ADR-0051).
        if latest.updated_at > remote_time && item.offset_seconds().is_some() {
            item.rewind();
            dirty = true;
        }
    } else if remote.is_none() || latest.updated_at > remote_time {
        if let Some(remote_vid) = latest_remote_video.as_deref() {
            let same = item.video_id() == Some(remote_vid)
                && !differs(item.offset_seconds(), latest.position)
                && !differs(item.duration_seconds(), latest.duration);
            if !same {
                item.place_video(remote_vid, latest);
                dirty = true;
            }
        }
    }

    // What is watched: the union, in both directions.
    if movie {
        let watched = entries.iter().any(|entry| entry.watched);
        if item.times_watched() > 0 && !watched {
            if let Some(at) = entries.iter().position(|_| true) {
                entries[at].watched = true;
                changed.push(at);
            }
        } else if watched && item.times_watched() == 0 {
            item.mark_watched_once();
            dirty = true;
        }
    } else if let Some(order) = order {
        let on_account = remote
            .and_then(RemoteItem::watched)
            .map(|field| field.resolve(order))
            .unwrap_or_else(|| vec![false; order.len()]);

        for (index, remote_ep_id) in order.iter().enumerate() {
            let Some(local_ep_id) = map_to_local(remote_ep_id) else {
                continue;
            };
            let held = entries
                .iter()
                .position(|entry| entry.video.id == local_ep_id);
            if let Some(at) = held {
                if on_account[index] && !entries[at].watched {
                    entries[at].watched = true;
                    changed.push(at);
                }
            }
        }

        let union: Vec<bool> = order
            .iter()
            .enumerate()
            .map(|(index, remote_ep_id)| {
                on_account[index]
                    || map_to_local(remote_ep_id).is_some_and(|local_ep_id| {
                        entries
                            .iter()
                            .any(|entry| entry.video.id == local_ep_id && entry.watched)
                    })
            })
            .collect();
        if union != on_account {
            item.mark_watched(&WatchedField::from_flags(&union, order));
            dirty = true;
        }
    }

    changed.sort_unstable();
    changed.dedup();
    if dirty {
        item.keep_as_temporary();
        item.touch(now);
    }

    let remote_out = dirty
        .then_some(item)
        .filter(|candidate| account_id.is_none() || is_account_safe(candidate, remote));

    Merged {
        local: changed.into_iter().map(|at| entries[at].clone()).collect(),
        remote: remote_out,
    }
}

/// Whether two positions are two places — within [`SAME_POSITION`] is the same.
fn differs(one: Option<f64>, other: Option<f64>) -> bool {
    match (one, other) {
        (None, None) => false,
        (Some(one), Some(other)) => (one - other).abs() > SAME_POSITION,
        _ => true,
    }
}

fn seconds_to_millis(seconds: f64) -> i64 {
    (seconds * 1000.0).round() as i64
}

/// Milliseconds since the Unix epoch, as Stremio writes a time: ISO 8601, UTC.
pub fn iso_from_millis(millis: i64) -> String {
    let days = millis.div_euclid(86_400_000);
    let of_day = millis.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        of_day / 3_600_000,
        of_day / 60_000 % 60,
        of_day / 1000 % 60,
        of_day % 1000
    )
}

/// The inverse: an ISO 8601 UTC time as milliseconds since the Unix epoch.
///
/// Only the form Stremio writes — `2020-01-01T00:00:00.000Z`, the fraction
/// optional, `Z` or `+00:00` for the zone. Anything else is `None`: a time this
/// Host cannot place is one it will not compare against.
pub fn millis_from_iso(text: &str) -> Option<i64> {
    let text = text
        .strip_suffix('Z')
        .or_else(|| text.strip_suffix("+00:00"))?;
    let (date, time) = text.split_once('T')?;
    let mut date = date.split('-');
    let year: i64 = date.next()?.parse().ok()?;
    let month: i64 = date.next()?.parse().ok()?;
    let day: i64 = date.next()?.parse().ok()?;
    let (clock, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut clock = clock.split(':');
    let hour: i64 = clock.next()?.parse().ok()?;
    let minute: i64 = clock.next()?.parse().ok()?;
    let second: i64 = clock.next()?.parse().ok()?;
    if date.next().is_some()
        || clock.next().is_some()
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
        || !fraction.chars().all(|digit| digit.is_ascii_digit())
    {
        return None;
    }
    let millis: i64 = format!("{fraction:0<3}")[..3].parse().ok()?;

    Some(
        days_from_civil(year, month, day) * 86_400_000
            + hour * 3_600_000
            + minute * 60_000
            + second * 1000
            + millis,
    )
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addon::AddonId;
    use crate::progress::{TitleCard, TitleStub};

    const JAN_2020: i64 = 1_577_836_800_000;

    fn stub(kind: &str, id: &str) -> TitleStub {
        TitleStub::parse(&TitleCard {
            addon: Some(AddonId::parse("com.linvo.cinemeta").expect("an Addon id")),
            id: id.to_owned(),
            r#type: kind.to_owned(),
            name: "Breaking Bad".to_owned(),
            poster: None,
            background: None,
            logo: None,
        })
        .expect("a card the Host will keep")
    }

    fn episode(number: u32, position: f64, watched: bool, at: i64) -> WatchProgress {
        let id = format!("tt0903747:1:{number}");
        WatchProgress {
            video: VideoRef::parse("series", &id).expect("a Video"),
            title: stub("series", "tt0903747"),
            position: Some(position),
            duration: Some(2820.0),
            watched,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at: at,
        }
    }

    fn order() -> Vec<String> {
        (1..=6).map(|n| format!("tt0903747:1:{n}")).collect()
    }

    fn account(video: &str, offset_ms: i64, mtime: i64, watched: &[usize]) -> RemoteItem {
        let flags: Vec<bool> = (0..6).map(|i| watched.contains(&i)).collect();
        RemoteItem::parse(json!({
            "_id": "tt0903747", "name": "Breaking Bad", "type": "series",
            "removed": false, "temp": false, "_mtime": iso_from_millis(mtime),
            "behaviorHints": { "defaultVideoId": null },
            "state": {
                "video_id": video, "timeOffset": offset_ms, "duration": 2_820_000,
                "timesWatched": 3, "noNotif": true,
                "watched": WatchedField::from_flags(&flags, &order()).encode(),
            }
        }))
        .expect("a library item")
    }

    fn pushed_flags(merged: &Merged) -> Vec<bool> {
        merged
            .remote
            .as_ref()
            .and_then(RemoteItem::watched)
            .expect("a watched field was pushed")
            .resolve(&order())
    }

    #[test]
    fn a_time_is_read_and_written_the_way_stremio_writes_it() {
        assert_eq!(millis_from_iso("2020-01-01T00:00:00.000Z"), Some(JAN_2020));
        assert_eq!(millis_from_iso("2020-01-01T00:00:00Z"), Some(JAN_2020));
        assert_eq!(
            millis_from_iso("2020-01-01T00:00:00.5Z"),
            Some(JAN_2020 + 500)
        );
        assert_eq!(
            iso_from_millis(JAN_2020 + 1_234),
            "2020-01-01T00:00:01.234Z"
        );
        assert_eq!(iso_from_millis(0), "1970-01-01T00:00:00.000Z");
        let leap = 1_709_210_096_789;
        assert_eq!(millis_from_iso(&iso_from_millis(leap)), Some(leap));
        assert_eq!(millis_from_iso("yesterday"), None);
        assert_eq!(millis_from_iso("2020-13-01T00:00:00Z"), None);
    }

    #[test]
    fn a_bitfield_survives_the_round_trip_and_reads_least_significant_bit_first() {
        let mut bits = BitField::default();
        bits.set(0, true);
        bits.set(9, true);

        let back = BitField::decode(&bits.encode()).expect("what was encoded decodes");

        assert!(back.get(0) && back.get(9));
        assert!(!back.get(1) && !back.get(8) && !back.get(500));
        // Stremio's own: `tt2934286:1:5:5:eJyTZwAAAEAAIA==` is a bitfield with
        // the first five bits set.
        let field =
            WatchedField::parse("tt2934286:1:5:5:eJyTZwAAAEAAIA==").expect("a field Stremio wrote");
        assert_eq!(field.anchor_video, "tt2934286:1:5");
        assert_eq!(field.anchor_length, 5);
    }

    #[test]
    fn a_field_that_is_not_one_is_refused_rather_than_guessed_at() {
        for broken in ["", "tt1:1", "tt1:x:abc", "tt1:1:!!!", "tt1:1:aGVsbG8="] {
            assert!(WatchedField::parse(broken).is_err(), "{broken:?}");
        }
    }

    #[test]
    fn a_field_is_realigned_when_the_addons_list_moves_under_it() {
        let written: Vec<String> = ["a", "b", "c"].map(str::to_owned).to_vec();
        let field = WatchedField::from_flags(&[true, true, false], &written);
        assert_eq!(field.anchor_video, "b");
        assert_eq!(field.anchor_length, 2);

        let grown: Vec<String> = ["new", "a", "b", "c"].map(str::to_owned).to_vec();
        assert_eq!(
            field.resolve(&grown),
            vec![false, true, true, false],
            "an episode added before them moves the watched ones with it"
        );
        let gone: Vec<String> = ["x", "y"].map(str::to_owned).to_vec();
        assert_eq!(field.resolve(&gone), vec![true, true]);
    }

    #[test]
    fn a_position_the_account_wrote_later_is_pulled_in() {
        let local = [episode(2, 300.0, false, 1_000)];
        let remote = account("tt0903747:1:2", 900_000, 5_000, &[]);

        let merged = merge(&local, Some(&remote), Some(&order()), 9_000);

        assert_eq!(merged.local.len(), 1);
        assert_eq!(merged.local[0].position, Some(900.0));
        assert_eq!(merged.local[0].updated_at, 5_000);
        assert_eq!(
            merged.remote, None,
            "nothing here is newer than the account"
        );
    }

    #[test]
    fn a_position_the_host_wrote_later_is_pushed_out() {
        let local = [episode(2, 1500.0, false, 8_000)];
        let remote = account("tt0903747:1:2", 900_000, 5_000, &[]);

        let merged = merge(&local, Some(&remote), Some(&order()), 9_000);

        assert_eq!(merged.local, vec![]);
        let pushed = merged.remote.expect("the Host is newer");
        assert_eq!(pushed.offset_seconds(), Some(1500.0));
        assert_eq!(pushed.video_id(), Some("tt0903747:1:2"));
        assert_eq!(pushed.mtime(), Some(9_000));
    }

    #[test]
    fn a_tie_changes_nothing_on_either_side() {
        let local = [episode(2, 900.0, false, 5_000)];
        let remote = account("tt0903747:1:2", 900_000, 5_000, &[]);

        assert_eq!(
            merge(&local, Some(&remote), Some(&order()), 9_000),
            Merged::default()
        );
    }

    #[test]
    fn a_merge_that_has_already_happened_is_a_no_op() {
        let local = [episode(2, 900.0, false, 1_000)];
        let remote = account("tt0903747:1:2", 900_000, 5_000, &[]);

        // The account is newer, but says what the Host says: not worth a write.
        assert_eq!(
            merge(&local, Some(&remote), Some(&order()), 9_000),
            Merged::default()
        );
    }

    #[test]
    fn a_video_the_account_played_that_the_host_did_not_is_picked_up() {
        let local = [episode(2, 300.0, false, 1_000)];
        let remote = account("tt0903747:1:5", 600_000, 5_000, &[]);

        let merged = merge(&local, Some(&remote), Some(&order()), 9_000);

        let picked = merged.local.last().expect("an entry for episode 5");
        assert_eq!(picked.video.id, "tt0903747:1:5");
        assert_eq!(picked.position, Some(600.0));
        assert_eq!(
            picked.title, local[0].title,
            "drawn from the Title the Host knows"
        );
    }

    #[test]
    fn each_video_resolves_by_its_own_time_so_an_older_remote_video_still_lands() {
        // The Host has played episode 3 since; the account's position, in
        // episode 2, is older than that but newer than the Host's episode 2.
        let local = [
            episode(2, 100.0, false, 1_000),
            episode(3, 200.0, false, 8_000),
        ];
        let remote = account("tt0903747:1:2", 900_000, 5_000, &[]);

        let merged = merge(&local, Some(&remote), Some(&order()), 9_000);

        assert_eq!(merged.local.len(), 1);
        assert_eq!(merged.local[0].video.id, "tt0903747:1:2");
        assert_eq!(merged.local[0].position, Some(900.0));
        let pushed = merged.remote.expect("episode 3 is the newest write");
        assert_eq!(pushed.video_id(), Some("tt0903747:1:3"));
    }

    #[test]
    fn watched_episodes_are_the_union_of_both_sides_and_not_the_newer_one() {
        // The account has episodes 1-2; the Host finished episode 4 — and the
        // Host's write is the newer, which a newest-wins merge of the field
        // would use to throw 1-2 away.
        let local = [episode(4, 2820.0, true, 8_000)];
        let remote = account("tt0903747:1:2", 0, 5_000, &[0, 1]);

        let merged = merge(&local, Some(&remote), Some(&order()), 9_000);

        assert_eq!(
            pushed_flags(&merged),
            vec![true, true, false, true, false, false]
        );
    }

    #[test]
    fn episodes_the_account_watched_mark_the_hosts_entries_watched() {
        // The account is the newer, and has episode 3 watched.
        let local = [episode(3, 400.0, false, 1_000)];
        let remote = account("tt0903747:1:6", 0, 5_000, &[2]);

        let merged = merge(&local, Some(&remote), Some(&order()), 9_000);

        let pulled = merged
            .local
            .iter()
            .find(|entry| entry.video.id == "tt0903747:1:3")
            .expect("episode 3 was marked");
        assert!(pulled.watched);
        assert_eq!(
            pulled.position,
            Some(400.0),
            "a mark does not move a position"
        );
    }

    #[test]
    fn a_position_written_later_never_clears_the_watched_field() {
        let local = [episode(5, 120.0, false, 8_000)];
        let remote = account("tt0903747:1:4", 0, 5_000, &[0, 1, 2, 3]);

        let merged = merge(&local, Some(&remote), Some(&order()), 9_000);

        let pushed = merged.remote.expect("the Host is newer");
        assert_eq!(pushed.video_id(), Some("tt0903747:1:5"));
        assert_eq!(
            pushed.watched().expect("still there").resolve(&order()),
            vec![true, true, true, true, false, false],
            "the field was not touched by a position"
        );
    }

    #[test]
    fn what_the_account_holds_that_the_host_does_not_read_is_written_back_intact() {
        let local = [episode(2, 1500.0, false, 8_000)];
        let remote = account("tt0903747:1:2", 900_000, 5_000, &[]);

        let pushed = merge(&local, Some(&remote), Some(&order()), 9_000)
            .remote
            .expect("the Host is newer")
            .into_value();

        assert_eq!(pushed["behaviorHints"], json!({ "defaultVideoId": null }));
        assert_eq!(pushed["state"]["noNotif"], json!(true));
        assert_eq!(pushed["state"]["timesWatched"], json!(3));
        assert_eq!(pushed["removed"], json!(false));
    }

    #[test]
    fn a_title_the_account_has_never_held_is_created_there() {
        let local = [episode(2, 600.0, true, 8_000)];

        let merged = merge(&local, None, Some(&order()), 9_000);

        let created = merged.remote.expect("a new library item");
        assert_eq!(created.id(), "tt0903747");
        assert_eq!(created.video_id(), Some("tt0903747:1:2"));
        assert_eq!(created.offset_seconds(), Some(600.0));
        assert_eq!(
            created
                .watched()
                .expect("episode 2 is watched")
                .resolve(&order()),
            vec![false, true, false, false, false, false]
        );
        let value = created.into_value();
        assert_eq!(value["removed"], json!(true));
        assert_eq!(value["temp"], json!(true));
        assert_eq!(value["name"], json!("Breaking Bad"));
    }

    #[test]
    fn without_the_titles_list_only_positions_are_merged() {
        let local = [episode(4, 2820.0, true, 8_000)];
        let remote = account("tt0903747:1:2", 0, 5_000, &[0, 1]);

        let merged = merge(&local, Some(&remote), None, 9_000);

        let pushed = merged.remote.expect("the Host is newer");
        assert_eq!(
            pushed.watched().expect("untouched").resolve(&order()),
            vec![true, true, false, false, false, false],
            "no place for episode 4 in the field, so the field is left as it was"
        );
    }

    #[test]
    fn a_film_is_watched_by_a_count_not_a_field() {
        let film = |watched: bool, at: i64| WatchProgress {
            video: VideoRef::parse("movie", "tt0133093").expect("a Video"),
            title: stub("movie", "tt0133093"),
            position: Some(8000.0),
            duration: Some(8160.0),
            watched,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at: at,
        };
        let held = |times: u64| {
            RemoteItem::parse(json!({
                "_id": "tt0133093", "type": "movie", "_mtime": iso_from_millis(5_000),
                "state": { "video_id": "tt0133093", "timeOffset": 8_000_000,
                           "duration": 8_160_000, "timesWatched": times }
            }))
            .expect("a library item")
        };

        let pushed = merge(&[film(true, 1_000)], Some(&held(0)), None, 9_000);
        assert_eq!(pushed.remote.expect("marked watched").times_watched(), 1);

        let pulled = merge(&[film(false, 1_000)], Some(&held(2)), None, 9_000);
        assert!(pulled.local[0].watched);
    }

    #[test]
    fn a_film_the_account_holds_in_its_credits_is_watched_and_counted() {
        // The account has no chapters: 6 minutes left of 2 h 16 is inside the
        // last twentieth.
        let local = WatchProgress {
            position: Some(600.0),
            ..tmdb_movie(600.0, false, 1_000)
        };
        let local = WatchProgress {
            video: VideoRef::parse("movie", "tt0133093").expect("a Video"),
            title: stub("movie", "tt0133093"),
            duration: Some(8160.0),
            ..local
        };
        let remote = RemoteItem::parse(json!({
            "_id": "tt0133093", "type": "movie", "_mtime": iso_from_millis(5_000),
            "state": { "video_id": "tt0133093", "timeOffset": 7_800_000,
                       "duration": 8_160_000, "timesWatched": 0 }
        }))
        .expect("a library item");

        let merged = merge(&[local], Some(&remote), None, 9_000);

        assert!(merged.local[0].watched);
        assert_eq!(merged.remote.expect("marked watched").times_watched(), 1);
    }

    #[test]
    fn a_title_with_no_host_entries_merges_nothing() {
        let remote = account("tt0903747:1:2", 900_000, 5_000, &[0]);

        assert_eq!(
            merge(&[], Some(&remote), Some(&order()), 9_000),
            Merged::default()
        );
    }

    #[test]
    fn a_library_item_with_no_id_is_not_one() {
        assert!(RemoteItem::parse(json!({ "name": "x" })).is_err());
        assert!(RemoteItem::parse(json!("x")).is_err());
    }

    fn tmdb_stub(kind: &str, id: &str) -> TitleStub {
        TitleStub::parse(&TitleCard {
            addon: None,
            id: id.to_owned(),
            r#type: kind.to_owned(),
            name: "Breaking Bad".to_owned(),
            poster: None,
            background: None,
            logo: None,
        })
        .expect("a TMDB card")
    }

    fn tmdb_episode(
        season: u32,
        number: u32,
        position: f64,
        watched: bool,
        at: i64,
    ) -> WatchProgress {
        let id = format!("tmdb:1396:{season}:{number}");
        WatchProgress {
            video: VideoRef::parse("series", &id).expect("a TMDB Video"),
            title: tmdb_stub("series", "tmdb:1396"),
            position: Some(position),
            duration: Some(2820.0),
            watched,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at: at,
        }
    }

    fn tmdb_movie(position: f64, watched: bool, at: i64) -> WatchProgress {
        WatchProgress {
            video: VideoRef::parse("movie", "tmdb:603").expect("a TMDB film"),
            title: tmdb_stub("movie", "tmdb:603"),
            position: Some(position),
            duration: Some(8160.0),
            watched,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at: at,
        }
    }

    #[test]
    fn a_tmdb_id_is_written_only_where_the_held_item_already_names_it() {
        let item = |id: &str, video: &str| {
            RemoteItem::parse(json!({ "_id": id, "state": { "video_id": video } }))
                .expect("a library item")
        };
        let tmdb = item("tmdb:603", "tmdb:603");
        let imdb = item("tt0133093", "tt0133093");

        assert!(is_account_safe(&tmdb, Some(&tmdb)));
        assert!(!is_account_safe(&tmdb, None), "never created");
        assert!(!is_account_safe(&tmdb, Some(&imdb)));
        assert!(!is_account_safe(
            &item("tt0133093", "tmdb:603"),
            Some(&imdb)
        ));
        assert_eq!(
            merge_for_account(&[tmdb_movie(1.0, false, 1)], None, None, "tmdb:603", 2),
            Merged::default()
        );
    }

    #[test]
    fn respell_order_uses_season_and_episode_and_drops_unnumbered_tmdb_videos() {
        let videos = vec![
            video("tmdb:1396:1:1", Some(1), Some(1)),
            video("tmdb:1396:1:2", Some(1), Some(2)),
            video("tmdb:1396:unnumbered", None, None),
            video("tmdb:1396:0:1", Some(0), Some(1)),
        ];

        assert_eq!(
            respell_order("tt0903747", &videos),
            vec!["tt0903747:0:1", "tt0903747:1:1", "tt0903747:1:2"]
        );
    }

    fn video(id: &str, season: Option<u32>, episode: Option<u32>) -> Video {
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
    fn the_accounts_order_puts_unnumbered_videos_first_and_breaks_ties_by_air_date() {
        let aired = |id: &str, day: &str| Video {
            air_date: Some(day.to_owned()),
            ..video(id, Some(1), Some(1))
        };
        let videos = vec![
            aired("late", "2009-01-01"),
            aired("early", "2008-01-01"),
            video("half", Some(1), None),
        ];

        let order: Vec<&str> = account_order(&videos)
            .iter()
            .map(|video| video.id.as_str())
            .collect();

        assert_eq!(order, vec!["half", "early", "late"]);
    }

    #[test]
    fn a_field_holds_a_byte_for_every_eight_videos_as_stremios_does() {
        let order: Vec<String> = (1..=10).map(|n| format!("tt1:1:{n}")).collect();
        let flags: Vec<bool> = (0..10).map(|i| i == 1).collect();

        // stremio-core: ceil(length / 8) bytes, zlib level 6.
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::new(6));
        zlib.write_all(&[0b10, 0]).expect("writing to a Vec");
        let bytes = base64::engine::general_purpose::STANDARD
            .encode(zlib.finish().expect("writing to a Vec"));

        assert_eq!(
            WatchedField::from_flags(&flags, &order).encode(),
            format!("tt1:1:2:2:{bytes}")
        );
    }

    #[test]
    fn merge_for_account_maps_tmdb_film_both_directions_under_imdb_id() {
        let local = [tmdb_movie(300.0, false, 1_000)];
        let remote = RemoteItem::parse(json!({
            "_id": "tt0133093", "type": "movie", "_mtime": iso_from_millis(5_000),
            "state": { "video_id": "tt0133093", "timeOffset": 900_000,
                       "duration": 8_160_000, "timesWatched": 1 }
        }))
        .expect("a library item");

        let pulled = merge_for_account(&local, Some(&remote), None, "tt0133093", 9_000);
        assert_eq!(pulled.local.len(), 1);
        assert_eq!(pulled.local[0].video.id, "tmdb:603");
        assert_eq!(pulled.local[0].title.id(), "tmdb:603");
        assert_eq!(pulled.local[0].position, Some(900.0));
        assert!(pulled.local[0].watched);
        assert_eq!(pulled.remote, None);

        let local_newer = [tmdb_movie(1500.0, true, 8_000)];
        let pushed = merge_for_account(&local_newer, None, None, "tt0133093", 9_000)
            .remote
            .expect("created item");
        assert_eq!(pushed.id(), "tt0133093");
        assert_eq!(pushed.video_id(), Some("tt0133093"));
        assert_eq!(pushed.offset_seconds(), Some(1500.0));
        assert_eq!(pushed.times_watched(), 1);
        assert!(is_account_safe(&pushed, None));
    }

    #[test]
    fn merge_for_account_maps_tmdb_series_and_realigns_watched_bitfield() {
        let tmdb_order: Vec<String> = ["1:1", "1:2", "1:3", "2:1", "0:1"]
            .iter()
            .map(|ep| format!("tt0903747:{ep}"))
            .collect();
        let cinemeta_order: Vec<String> = ["0:1", "1:1", "1:2", "1:3", "2:1"]
            .iter()
            .map(|ep| format!("tt0903747:{ep}"))
            .collect();
        let remote_flags = vec![false, true, false, false, false];
        let remote = RemoteItem::parse(json!({
            "_id": "tt0903747", "name": "Breaking Bad", "type": "series",
            "removed": false, "temp": false, "_mtime": iso_from_millis(5_000),
            "state": {
                "video_id": "tt0903747:1:2", "timeOffset": 600_000, "duration": 2_820_000,
                "watched": WatchedField::from_flags(&remote_flags, &cinemeta_order).encode(),
            }
        }))
        .expect("a library item");

        // Local finished 1:3 (newer) and has 1:1 unwatched; remote watched 1:1 and played 1:2.
        let local = [
            tmdb_episode(1, 1, 100.0, false, 1_000),
            tmdb_episode(1, 3, 2810.0, true, 8_000),
        ];

        let merged =
            merge_for_account(&local, Some(&remote), Some(&tmdb_order), "tt0903747", 9_000);

        // Remote 1:2 position picked up as tmdb:1396:1:2; remote 1:1 marked watched locally.
        let pulled_1_1 = merged
            .local
            .iter()
            .find(|entry| entry.video.id == "tmdb:1396:1:1")
            .expect("1:1 marked watched");
        assert!(pulled_1_1.watched);
        let pulled_1_2 = merged
            .local
            .iter()
            .find(|entry| entry.video.id == "tmdb:1396:1:2")
            .expect("1:2 pulled in as tmdb spelling");
        assert_eq!(pulled_1_2.position, Some(600.0));
        assert_eq!(pulled_1_2.title.id(), "tmdb:1396");

        // Pushed item keeps tt0903747, writes tt0903747:1:3, and unions watched bitfield.
        let pushed = merged.remote.expect("local 1:3 is newer");
        assert_eq!(pushed.id(), "tt0903747");
        assert_eq!(pushed.video_id(), Some("tt0903747:1:3"));
        assert!(is_account_safe(&pushed, None));
        let pushed_flags = pushed.watched().expect("a field").resolve(&tmdb_order);
        assert_eq!(pushed_flags, vec![true, false, true, false, false]);
    }

    #[test]
    fn merge_for_account_refuses_non_imdb_ids_and_never_writes_tmdb() {
        let local = [tmdb_movie(100.0, false, 5_000)];
        assert_eq!(
            merge_for_account(&local, None, None, "tmdb:603", 9_000),
            Merged::default()
        );
        assert_eq!(
            merge_for_account(&local, None, None, "kitsu:12", 9_000),
            Merged::default()
        );

        let bad_series_video = WatchProgress {
            video: VideoRef::parse("series", "tmdb:1396:unnumbered").expect("a Video"),
            title: tmdb_stub("series", "tmdb:1396"),
            position: Some(100.0),
            duration: Some(2820.0),
            watched: false,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at: 5_000,
        };
        assert_eq!(
            merge_for_account(&[bad_series_video], None, None, "tt0903747", 9_000),
            Merged::default(),
            "an unspellable tmdb series video id must not create an account item"
        );
    }
}
