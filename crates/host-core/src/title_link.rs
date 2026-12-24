//! Kept links from outside ids (`tt...`, and later anime ids in #417) to TMDB
//! records.
//!
//! A link is learned once — from TMDB's `/find`, from `imdb_id` /
//! `external_ids` in a TMDB record, or when `/external_ids` is asked for a
//! Discovered Title — and persisted in the store so a second open does not ask
//! again and a TMDB outage cannot lose the Title's identity. Both directions
//! are asked: outside to TMDB when opening, TMDB to outside when spelling
//! Videos back for Addons, building Snapshot aliases, or syncing (#416, #417).

use std::sync::Arc;

use crate::arm::{AnimeId, AnimeSource};
use crate::meta::TitleKey;
use crate::store::{Store, StoreError};
use crate::title_cache::CachedTitle;
use crate::title_open::OpenIdKind;
use crate::tmdb::{is_imdb_id, video_spelling, Kind, TmdbId};

/// One kept mapping between an outside id and a TMDB record.
///
/// `source_id` is stored as written (for example `tt0133093`). `tmdb_season` is
/// `None` for whole-title links and holds the season number when an outside id
/// names a single season of a TMDB series (#417).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleLink {
    pub r#type: String,
    pub source_id: String,
    pub tmdb_id: u32,
    pub tmdb_season: Option<u32>,
}

impl TitleLink {
    /// A whole-title link from an outside id to a TMDB record.
    pub fn whole(r#type: impl Into<String>, source_id: impl Into<String>, tmdb_id: TmdbId) -> Self {
        Self {
            r#type: r#type.into(),
            source_id: source_id.into(),
            tmdb_id: tmdb_id.0,
            tmdb_season: None,
        }
    }
}

/// The Host's kept links, held in memory and written through to the [`Store`].
///
/// Loaded once at startup beside Watch progress and the Title cache. Every
/// lookup is pure and never touches disk or network, so building Snapshots or
/// opening a cached Title adds no I/O per card.
pub struct TitleLinks {
    store: Arc<dyn Store>,
    links: Vec<TitleLink>,
}

impl TitleLinks {
    /// Load every kept link from the store.
    pub fn load(store: Arc<dyn Store>) -> Result<Self, StoreError> {
        let links = store.read_title_links()?;
        Ok(Self { store, links })
    }

    /// Look up the whole-title TMDB id for an outside id, where one is kept.
    ///
    /// Scoped by `type` so a link learned for a film cannot answer for a series
    /// that an Addon mislabelled.
    pub fn tmdb_for(&self, r#type: &str, source_id: &str) -> Option<TmdbId> {
        self.links
            .iter()
            .find(|link| {
                link.r#type == r#type && link.source_id == source_id && link.tmdb_season.is_none()
            })
            .and_then(|link| TmdbId::from_number(link.tmdb_id))
    }

    /// Look up any kept link for `(type, source_id)`, including season-scoped
    /// links (#417).
    pub fn link_for(&self, r#type: &str, source_id: &str) -> Option<TitleLink> {
        self.links
            .iter()
            .find(|link| link.r#type == r#type && link.source_id == source_id)
            .cloned()
    }

    /// Look up an anime id in `source` for a TMDB record.
    ///
    /// - For a series episode (`season: Some(s)`), only an exact season-scoped
    ///   link (`tmdb_season == Some(s)`) matches; a link with no known season
    ///   or another season never answers with a guess (#417).
    /// - For a film (`season: None`), only a whole-title link
    ///   (`tmdb_season.is_none()`) matches.
    pub fn anime_for_tmdb(
        &self,
        r#type: &str,
        tmdb_id: TmdbId,
        source: AnimeSource,
        season: Option<u32>,
    ) -> Option<String> {
        self.links
            .iter()
            .find(|link| {
                link.r#type == r#type
                    && link.tmdb_id == tmdb_id.0
                    && link.tmdb_season == season
                    && AnimeId::parse(&link.source_id).is_some_and(|anime| anime.source == source)
            })
            .map(|link| link.source_id.clone())
    }

    /// Every kept link pointing to a TMDB record of `type` (for #416 and #417).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn links_for_tmdb(&self, r#type: &str, tmdb_id: TmdbId) -> Vec<TitleLink> {
        self.links
            .iter()
            .filter(|link| link.r#type == r#type && link.tmdb_id == tmdb_id.0)
            .cloned()
            .collect()
    }

    /// The whole-title IMDb (`tt...`) id kept for a TMDB record, where one is
    /// known. Avoids an extra `/external_ids` round trip when asking Addons for
    /// Streams or subtitles.
    pub fn imdb_for_tmdb(&self, r#type: &str, tmdb_id: TmdbId) -> Option<String> {
        self.links
            .iter()
            .find(|link| {
                link.r#type == r#type
                    && link.tmdb_id == tmdb_id.0
                    && link.tmdb_season.is_none()
                    && is_imdb_id(&link.source_id)
            })
            .map(|link| link.source_id.clone())
    }

    /// Record a link in memory and persist it. Writing an identical link is a
    /// no-op so re-reading a record does not touch the store.
    pub fn keep(&mut self, link: TitleLink) {
        if let Some(existing) = self
            .links
            .iter_mut()
            .find(|held| held.r#type == link.r#type && held.source_id == link.source_id)
        {
            if *existing == link {
                return;
            }
            *existing = link.clone();
        } else {
            self.links.push(link.clone());
        }
        let _ = self.store.write_title_link(&link);
    }

    /// Hold links the store has already written, keeping any held for the same id.
    pub(crate) fn adopt(&mut self, links: Vec<TitleLink>) {
        for link in links {
            if self.link_for(&link.r#type, &link.source_id).is_none() {
                self.links.push(link);
            }
        }
    }

    /// Every link currently held.
    pub(crate) fn as_slice(&self) -> &[TitleLink] {
        &self.links
    }
}

/// Pure alias lookup over a slice of kept links.
///
/// - For a `tmdb:<id>` entry, returns every whole-title `source_id` linked to
///   that TMDB record (so Catalog cards carrying `tt...` match progress under
///   `tmdb:<id>`).
/// - For a legacy outside-id entry (`tt...`), returns `["tmdb:<id>"]` when a
///   whole-title link is known (so opening the TMDB Title still sees progress
///   recorded before #418 migrates it).
/// - Season-scoped links (`tmdb_season.is_some()`) are excluded because an
///   anime season id is not the whole series.
pub fn known_aliases(r#type: &str, id: &str, links: &[TitleLink]) -> Vec<String> {
    let mut aliases = Vec::new();
    if let Some(tmdb_id) = id.strip_prefix("tmdb:").and_then(TmdbId::parse) {
        for link in links {
            if link.r#type == r#type
                && link.tmdb_id == tmdb_id.0
                && link.tmdb_season.is_none()
                && link.source_id != id
            {
                aliases.push(link.source_id.clone());
            }
        }
    } else if let Some(link) = links
        .iter()
        .find(|link| link.r#type == r#type && link.source_id == id && link.tmdb_season.is_none())
    {
        if let Some(tmdb_id) = TmdbId::from_number(link.tmdb_id) {
            let tmdb_spelling = video_spelling(tmdb_id, None);
            if tmdb_spelling != id {
                aliases.push(tmdb_spelling);
            }
        }
    }
    aliases.sort();
    aliases.dedup();
    aliases
}

/// Learn whole-title links from cached copies written before ADR-0048, which
/// hold a TMDB key alongside an outside `id` (`tt...`) and source Addon.
///
/// Episode ids (`tt...:s:e`), `tmdb:` ids, and entries that already have a
/// kept link (including season-scoped ones for #417) are skipped.
pub(crate) fn learn_from_cache(cached: &[CachedTitle], links: &mut TitleLinks) {
    for held in cached {
        let TitleKey::Tmdb { id } = held.title.key else {
            continue;
        };
        let Some(tmdb_id) = TmdbId::from_number(id) else {
            continue;
        };
        if Kind::parse(&held.title.r#type).is_none() {
            continue;
        }
        let source_id = held.title.id.as_str();
        if OpenIdKind::of(&held.title.r#type, source_id) != OpenIdKind::Imdb {
            continue;
        }
        if links.link_for(&held.title.r#type, source_id).is_none() {
            links.keep(TitleLink::whole(&held.title.r#type, source_id, tmdb_id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::InMemoryStore;

    #[test]
    fn keeps_and_queries_both_directions_scoped_by_type() {
        let store = Arc::new(InMemoryStore::new());
        let mut links = TitleLinks::load(store.clone()).expect("load links");

        links.keep(TitleLink::whole("movie", "tt0133093", TmdbId(603)));
        links.keep(TitleLink {
            r#type: "series".to_owned(),
            source_id: "kitsu:12".to_owned(),
            tmdb_id: 1429,
            tmdb_season: Some(1),
        });
        links.keep(TitleLink::whole("series", "tt2560140", TmdbId(1429)));

        // Outside -> TMDB (whole-title only, type-scoped)
        assert_eq!(links.tmdb_for("movie", "tt0133093"), Some(TmdbId(603)));
        assert_eq!(
            links.tmdb_for("series", "tt0133093"),
            None,
            "a movie link must not answer for a series"
        );
        assert_eq!(
            links.tmdb_for("series", "kitsu:12"),
            None,
            "a season-scoped link is not a whole-title link"
        );
        assert_eq!(
            links
                .link_for("series", "kitsu:12")
                .and_then(|l| l.tmdb_season),
            Some(1)
        );

        // TMDB -> outside
        assert_eq!(
            links.imdb_for_tmdb("movie", TmdbId(603)).as_deref(),
            Some("tt0133093")
        );
        assert_eq!(
            links.imdb_for_tmdb("series", TmdbId(1429)).as_deref(),
            Some("tt2560140")
        );
        assert_eq!(links.links_for_tmdb("series", TmdbId(1429)).len(), 2);

        // Persisted to store
        let reloaded = TitleLinks::load(store).expect("reload links");
        assert_eq!(reloaded.tmdb_for("movie", "tt0133093"), Some(TmdbId(603)));
        assert_eq!(reloaded.as_slice().len(), 3);
    }

    #[test]
    fn keeping_the_same_link_twice_is_idempotent() {
        let store = Arc::new(InMemoryStore::new());
        let mut links = TitleLinks::load(store.clone()).expect("load links");
        links.keep(TitleLink::whole("movie", "tt0133093", TmdbId(603)));
        links.keep(TitleLink::whole("movie", "tt0133093", TmdbId(603)));

        assert_eq!(links.as_slice().len(), 1);
        assert_eq!(store.persisted_title_links().len(), 1);
    }

    #[test]
    fn known_aliases_maps_both_tmdb_and_legacy_entries_and_excludes_seasons() {
        let links = vec![
            TitleLink::whole("movie", "tt0133093", TmdbId(603)),
            TitleLink::whole("series", "tt2560140", TmdbId(1429)),
            TitleLink {
                r#type: "series".to_owned(),
                source_id: "kitsu:12".to_owned(),
                tmdb_id: 1429,
                tmdb_season: Some(1),
            },
        ];

        assert_eq!(
            known_aliases("movie", "tmdb:603", &links),
            vec!["tt0133093"]
        );
        assert_eq!(
            known_aliases("movie", "tt0133093", &links),
            vec!["tmdb:603"]
        );
        assert_eq!(
            known_aliases("series", "tmdb:1429", &links),
            vec!["tt2560140"],
            "season-scoped anime links are not whole-title aliases"
        );
        assert!(known_aliases("series", "tt0133093", &links).is_empty());
        assert!(known_aliases("series", "kitsu:12", &links).is_empty());
    }

    #[test]
    fn anime_for_tmdb_matches_exact_season_and_never_guesses_unknown_season() {
        let store = Arc::new(InMemoryStore::new());
        let mut links = TitleLinks::load(store).expect("load links");

        links.keep(TitleLink {
            r#type: "series".to_owned(),
            source_id: "kitsu:7442".to_owned(),
            tmdb_id: 1429,
            tmdb_season: Some(1),
        });
        links.keep(TitleLink {
            r#type: "series".to_owned(),
            source_id: "kitsu:8671".to_owned(),
            tmdb_id: 1429,
            tmdb_season: Some(2),
        });
        links.keep(TitleLink {
            r#type: "series".to_owned(),
            source_id: "kitsu:12".to_owned(),
            tmdb_id: 37854,
            tmdb_season: None,
        });
        links.keep(TitleLink {
            r#type: "movie".to_owned(),
            source_id: "kitsu:11614".to_owned(),
            tmdb_id: 372058,
            tmdb_season: None,
        });

        assert_eq!(
            links
                .anime_for_tmdb("series", TmdbId(1429), AnimeSource::Kitsu, Some(1))
                .as_deref(),
            Some("kitsu:7442")
        );
        assert_eq!(
            links
                .anime_for_tmdb("series", TmdbId(1429), AnimeSource::Kitsu, Some(2))
                .as_deref(),
            Some("kitsu:8671")
        );
        assert_eq!(
            links.anime_for_tmdb("series", TmdbId(1429), AnimeSource::Kitsu, Some(3)),
            None
        );
        assert_eq!(
            links.anime_for_tmdb("series", TmdbId(37854), AnimeSource::Kitsu, Some(1)),
            None,
            "a series link with unknown season must never answer for a specific season"
        );
        assert_eq!(
            links
                .anime_for_tmdb("movie", TmdbId(372058), AnimeSource::Kitsu, None)
                .as_deref(),
            Some("kitsu:11614")
        );
        assert_eq!(
            links.anime_for_tmdb("series", TmdbId(1429), AnimeSource::Mal, Some(2)),
            None
        );
    }
}
