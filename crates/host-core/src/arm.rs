//! ARM (haglund.dev) anime-to-TMDB linking.
//!
//! Catalogs that name anime by `kitsu:`, `mal:`, `anilist:` or `anidb:` are
//! linked to TMDB through ARM's keyless v2 endpoint:
//! `GET https://arm.haglund.dev/api/v2/ids?source=<arm_name>&id=<n>`.
//!
//! Only the source name and numeric id leave the Host — no key, no account, no
//! user data (ADR-0049). Confirmed hits are persisted in `title_links`
//! (including `themoviedb-season` when ARM knows it); confirmed misses are
//! persisted in `arm_misses` for [`ARM_MISS_TTL_MILLIS`] so unmapped items are
//! not re-asked on every open; outages are never kept as misses.

use std::sync::Arc;

use serde_json::Value;

use crate::store::{Store, StoreError};
use crate::tmdb::{is_imdb_id, Kind, TmdbId};

/// ARM v2 lookup endpoint (no credential required).
pub const ARM_ROOT: &str = "https://arm.haglund.dev/api/v2/ids";

/// How long a confirmed ARM miss is kept before asking ARM again (7 days).
///
/// Long enough that repeatedly opening an unmapped anime does not hammer a
/// community-run service; short enough that mappings added after release are
/// picked up automatically without manual cache clearing (ADR-0049).
pub const ARM_MISS_TTL_MILLIS: i64 = 7 * 24 * 60 * 60 * 1000;

/// Largest numeric id ARM's v2 schema accepts (`Expected <=50000000`).
pub const MAX_ARM_ID: u32 = 50_000_000;

/// Anime id namespaces supported by Stremio catalogs and ARM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimeSource {
    Kitsu,
    Mal,
    AniList,
    AniDb,
}

impl AnimeSource {
    /// Every supported source, in the preference order used when an Addon
    /// declares more than one anime prefix.
    pub const ALL: [Self; 4] = [Self::Kitsu, Self::Mal, Self::AniList, Self::AniDb];

    /// The prefix Stremio addons use in item ids and manifest `idPrefixes`.
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Kitsu => "kitsu",
            Self::Mal => "mal",
            Self::AniList => "anilist",
            Self::AniDb => "anidb",
        }
    }

    /// The `source` query value ARM v2 accepts and the matching JSON field name
    /// in ARM's response. Note that `mal:` on Stremio is `myanimelist` on ARM.
    pub const fn arm_name(self) -> &'static str {
        match self {
            Self::Kitsu => "kitsu",
            Self::Mal => "myanimelist",
            Self::AniList => "anilist",
            Self::AniDb => "anidb",
        }
    }

    /// Match a Stremio id prefix (with or without a trailing colon).
    pub fn from_prefix(prefix: &str) -> Option<Self> {
        let bare = prefix.strip_suffix(':').unwrap_or(prefix);
        match bare {
            "kitsu" => Some(Self::Kitsu),
            "mal" => Some(Self::Mal),
            "anilist" => Some(Self::AniList),
            "anidb" => Some(Self::AniDb),
            _ => None,
        }
    }
}

/// One validated whole-title anime id (`kitsu:12`, `mal:25777`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AnimeId {
    pub source: AnimeSource,
    pub id: u32,
}

impl AnimeId {
    /// Parse a whole-title anime id.
    ///
    /// Rejects episode ids (`kitsu:12:3`), zero, ids above [`MAX_ARM_ID`],
    /// non-digit characters, and unknown prefixes.
    pub fn parse(raw: &str) -> Option<Self> {
        let (prefix, rest) = raw.split_once(':')?;
        if rest.contains(':') || rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let source = AnimeSource::from_prefix(prefix)?;
        let id = rest.parse::<u32>().ok()?;
        if id == 0 || id > MAX_ARM_ID {
            return None;
        }
        Some(Self { source, id })
    }

    /// The canonical Stremio whole-title spelling (`<prefix>:<id>`).
    pub fn to_source_id(self) -> String {
        format!("{}:{}", self.source.prefix(), self.id)
    }

    /// The ARM v2 request URL containing only `source` and `id`.
    pub fn arm_url(self) -> String {
        format!("{ARM_ROOT}?source={}&id={}", self.source.arm_name(), self.id)
    }
}

/// The anime sources declared in an Addon's `idPrefixes`, in declaration order
/// without duplicates.
pub fn declared_anime_sources(prefixes: &[String]) -> Vec<AnimeSource> {
    let mut sources = Vec::new();
    for prefix in prefixes {
        if let Some(source) = AnimeSource::from_prefix(prefix) {
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
    }
    sources
}

/// One parsed positive answer from ARM v2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmAnswer {
    pub tmdb_id: TmdbId,
    /// The TMDB season number when ARM knows it (only meaningful for series).
    pub tmdb_season: Option<u32>,
    /// The whole-title IMDb id when ARM returned a valid `tt...` id.
    pub imdb: Option<String>,
    /// Every valid anime id ARM returned alongside the TMDB mapping.
    pub anime_ids: Vec<AnimeId>,
}

/// Why an ARM response could not be read as either a hit or a definitive miss.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ArmError {
    #[error("ARM answered with something that is not JSON: {detail}")]
    NotJson { detail: String },
    #[error("ARM answered with an unexpected JSON shape")]
    UnexpectedShape,
}

/// Read an ARM v2 response body for `kind`.
///
/// - `Ok(Some(answer))`: ARM mapped the item to TMDB for `kind`.
/// - `Ok(None)`: definitive miss — JSON `null`, missing/null `themoviedb`, or
///   a `MOVIE`/`TV` mismatch with `kind`. Safe to keep for [`ARM_MISS_TTL_MILLIS`].
/// - `Err(_)`: malformed response (treated like an outage — never kept as a miss).
pub fn read_arm(body: &str, kind: Kind) -> Result<Option<ArmAnswer>, ArmError> {
    let value: Value = serde_json::from_str(body).map_err(|error| ArmError::NotJson {
        detail: error.to_string(),
    })?;

    if value.is_null() {
        return Ok(None);
    }

    let Some(obj) = value.as_object() else {
        return Err(ArmError::UnexpectedShape);
    };

    if let Some(media) = obj.get("media").and_then(Value::as_str) {
        if (kind == Kind::Tv && media == "MOVIE") || (kind == Kind::Movie && media == "TV") {
            return Ok(None);
        }
    }

    let tmdb_raw = match obj.get("themoviedb") {
        None | Some(Value::Null) => return Ok(None),
        Some(other) => other
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .and_then(TmdbId::from_number),
    };
    let Some(tmdb_id) = tmdb_raw else {
        return Ok(None);
    };

    let tmdb_season = match kind {
        Kind::Movie => None,
        Kind::Tv => obj
            .get("themoviedb-season")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok()),
    };

    let imdb = obj
        .get("imdb")
        .and_then(Value::as_str)
        .filter(|raw| is_imdb_id(raw))
        .map(str::to_owned);

    let mut anime_ids = Vec::new();
    for source in AnimeSource::ALL {
        if let Some(n) = obj
            .get(source.arm_name())
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n >= 1 && n <= MAX_ARM_ID)
        {
            anime_ids.push(AnimeId { source, id: n });
        }
    }

    Ok(Some(ArmAnswer {
        tmdb_id,
        tmdb_season,
        imdb,
        anime_ids,
    }))
}

/// One kept ARM miss, with the timestamp (epoch millis) when ARM answered none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmMiss {
    pub r#type: String,
    pub source_id: String,
    pub missed_at: i64,
}

impl ArmMiss {
    /// Whether this miss is still within [`ARM_MISS_TTL_MILLIS`] at `now`.
    pub fn is_fresh(&self, now: i64) -> bool {
        now.saturating_sub(self.missed_at) < ARM_MISS_TTL_MILLIS
    }
}

/// The Host's kept ARM misses, held in memory and written through to [`Store`].
pub struct ArmMisses {
    store: Arc<dyn Store>,
    misses: Vec<ArmMiss>,
}

impl ArmMisses {
    /// Load every kept ARM miss from the store.
    pub fn load(store: Arc<dyn Store>) -> Result<Self, StoreError> {
        let misses = store.read_arm_misses()?;
        Ok(Self { store, misses })
    }

    /// Whether a non-expired miss is kept for `(type, source_id)` at `now`.
    pub fn is_fresh_miss(&self, r#type: &str, source_id: &str, now: i64) -> bool {
        self.misses
            .iter()
            .any(|miss| miss.r#type == r#type && miss.source_id == source_id && miss.is_fresh(now))
    }

    /// Record a definitive ARM miss in memory and persist it.
    pub fn keep(&mut self, r#type: impl Into<String>, source_id: impl Into<String>, now: i64) {
        let miss = ArmMiss {
            r#type: r#type.into(),
            source_id: source_id.into(),
            missed_at: now,
        };
        if let Some(existing) = self
            .misses
            .iter_mut()
            .find(|held| held.r#type == miss.r#type && held.source_id == miss.source_id)
        {
            *existing = miss.clone();
        } else {
            self.misses.push(miss.clone());
        }
        let _ = self.store.write_arm_miss(&miss);
    }

    /// Remove a kept miss once ARM returns a hit for `(type, source_id)`.
    pub fn clear(&mut self, r#type: &str, source_id: &str) {
        let before = self.misses.len();
        self.misses
            .retain(|miss| !(miss.r#type == r#type && miss.source_id == source_id));
        if self.misses.len() != before {
            let _ = self.store.remove_arm_miss(r#type, source_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::InMemoryStore;

    #[test]
    fn anime_id_parses_all_four_sources_and_maps_mal_to_myanimelist() {
        assert_eq!(
            AnimeId::parse("kitsu:12").map(AnimeId::arm_url),
            Some("https://arm.haglund.dev/api/v2/ids?source=kitsu&id=12".to_owned())
        );
        assert_eq!(
            AnimeId::parse("mal:25777").map(AnimeId::arm_url),
            Some("https://arm.haglund.dev/api/v2/ids?source=myanimelist&id=25777".to_owned())
        );
        assert_eq!(
            AnimeId::parse("anilist:20958").map(AnimeId::arm_url),
            Some("https://arm.haglund.dev/api/v2/ids?source=anilist&id=20958".to_owned())
        );
        assert_eq!(
            AnimeId::parse("anidb:10944").map(AnimeId::arm_url),
            Some("https://arm.haglund.dev/api/v2/ids?source=anidb&id=10944".to_owned())
        );

        assert_eq!(AnimeId::parse("kitsu:12:3"), None);
        assert_eq!(AnimeId::parse("kitsu:0"), None);
        assert_eq!(AnimeId::parse("kitsu:50000001"), None);
        assert_eq!(AnimeId::parse("kitsu:abc"), None);
        assert_eq!(AnimeId::parse("kitsu:"), None);
        assert_eq!(AnimeId::parse("tt0133093"), None);
        assert_eq!(AnimeId::parse("tmdb:603"), None);
        assert_eq!(AnimeId::parse("myanimelist:21"), None);
    }

    #[test]
    fn declared_anime_sources_accepts_with_or_without_colon() {
        let prefixes = vec![
            "tt".to_owned(),
            "kitsu:".to_owned(),
            "mal".to_owned(),
            "kitsu".to_owned(),
            "anilist:".to_owned(),
            "anidb".to_owned(),
        ];
        assert_eq!(
            declared_anime_sources(&prefixes),
            vec![
                AnimeSource::Kitsu,
                AnimeSource::Mal,
                AnimeSource::AniList,
                AnimeSource::AniDb,
            ]
        );
    }

    #[test]
    fn read_arm_parses_season_hit_movie_hit_unknown_season_miss_and_errors() {
        let aot_s2 = r#"{"anidb":10944,"anilist":20958,"imdb":"tt2560140","kitsu":8671,"myanimelist":25777,"media":"TV","themoviedb":1429,"themoviedb-season":2}"#;
        let parsed = read_arm(aot_s2, Kind::Tv)
            .expect("valid json")
            .expect("hit");
        assert_eq!(parsed.tmdb_id, TmdbId(1429));
        assert_eq!(parsed.tmdb_season, Some(2));
        assert_eq!(parsed.imdb.as_deref(), Some("tt2560140"));
        assert_eq!(parsed.anime_ids.len(), 4);
        assert!(parsed.anime_ids.contains(&AnimeId {
            source: AnimeSource::Kitsu,
            id: 8671
        }));
        assert!(parsed.anime_ids.contains(&AnimeId {
            source: AnimeSource::Mal,
            id: 25777
        }));

        // Type mismatch -> miss
        assert_eq!(read_arm(aot_s2, Kind::Movie), Ok(None));

        let your_name = r#"{"anidb":11829,"anilist":21519,"imdb":"tt5311514","kitsu":11614,"myanimelist":32281,"media":"MOVIE","themoviedb":372058,"themoviedb-season":null}"#;
        let movie = read_arm(your_name, Kind::Movie)
            .expect("valid json")
            .expect("hit");
        assert_eq!(movie.tmdb_id, TmdbId(372058));
        assert_eq!(movie.tmdb_season, None);
        assert_eq!(read_arm(your_name, Kind::Tv), Ok(None));

        // Unknown season stays None
        let one_piece = r#"{"kitsu":12,"media":"TV","themoviedb":37854,"themoviedb-season":null}"#;
        let op = read_arm(one_piece, Kind::Tv)
            .expect("valid json")
            .expect("hit");
        assert_eq!(op.tmdb_id, TmdbId(37854));
        assert_eq!(op.tmdb_season, None);

        // ARM miss shapes
        assert_eq!(read_arm("null", Kind::Tv), Ok(None));
        assert_eq!(
            read_arm(r#"{"kitsu":999,"themoviedb":null}"#, Kind::Tv),
            Ok(None)
        );
        assert_eq!(read_arm(r#"{"kitsu":999}"#, Kind::Tv), Ok(None));

        // Malformed shapes are errors, not misses
        assert!(matches!(
            read_arm("<html>502</html>", Kind::Tv),
            Err(ArmError::NotJson { .. })
        ));
        assert_eq!(read_arm("[1,2,3]", Kind::Tv), Err(ArmError::UnexpectedShape));
    }

    #[test]
    fn arm_misses_honour_ttl_and_persist_through_store() {
        let store = Arc::new(InMemoryStore::new());
        let mut misses = ArmMisses::load(store.clone()).expect("load misses");

        misses.keep("series", "kitsu:99999", 1_000);
        assert!(misses.is_fresh_miss("series", "kitsu:99999", 1_000));
        assert!(misses.is_fresh_miss(
            "series",
            "kitsu:99999",
            1_000 + ARM_MISS_TTL_MILLIS - 1
        ));
        assert!(!misses.is_fresh_miss(
            "series",
            "kitsu:99999",
            1_000 + ARM_MISS_TTL_MILLIS
        ));
        assert!(!misses.is_fresh_miss("movie", "kitsu:99999", 1_000));

        let reloaded = ArmMisses::load(store.clone()).expect("reload misses");
        assert!(reloaded.is_fresh_miss("series", "kitsu:99999", 2_000));

        misses.clear("series", "kitsu:99999");
        assert!(!misses.is_fresh_miss("series", "kitsu:99999", 2_000));
        assert!(store.persisted_arm_misses().is_empty());
    }
}
