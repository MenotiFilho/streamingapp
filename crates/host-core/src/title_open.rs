//! Pure decision table for opening a Title.
//!
//! Separated from fetching so every combination of kept link, key presence,
//! cache state, and Addon state is tested as a table without network I/O.

use crate::arm;
use crate::meta::{Title, TitleKey, Video};
use crate::tmdb::{self, TmdbId};

/// What kind of id a Title open asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenIdKind {
    /// Already TMDB's own `tmdb:<id>` spelling.
    Tmdb(TmdbId),
    /// A whole-title IMDb id (`tt` followed by digits only, never `tt...:s:e`).
    Imdb,
    /// A whole-title anime id (`kitsu:`, `mal:`, `anilist:`, `anidb:`) for a
    /// TMDB-supported type (`movie` or `series`).
    Anime,
    /// Anything else (custom id, `tt` episode id, unsupported type).
    Other,
}

impl OpenIdKind {
    pub(crate) fn of(r#type: &str, id: &str) -> Self {
        match tmdb::ExternalId::parse(r#type, id) {
            Some(tmdb::ExternalId::Tmdb(tmdb_id)) => Self::Tmdb(tmdb_id),
            Some(tmdb::ExternalId::Imdb(_)) => Self::Imdb,
            None if tmdb::Kind::parse(r#type).is_some() && arm::AnimeId::parse(id).is_some() => {
                Self::Anime
            }
            None => Self::Other,
        }
    }
}

/// The state of the Title cache for one key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CacheState {
    Absent,
    Fresh,
    Stale,
}

/// Which path an open takes before hitting the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenPlan {
    /// Return the kept TMDB-keyed copy; queue a background refresh if stale.
    ReturnTmdbCached { id: TmdbId, refresh: bool },
    /// Fetch TMDB's record for a known `tmdb_id` (from the id itself or a kept
    /// link). On TMDB outage, fall back while keeping `tmdb:<id>` identity.
    OpenTmdb { id: TmdbId },
    /// Look up the IMDb id via TMDB `/find`; on a hit, keep the link and open
    /// TMDB's record; on no record, fall back (and cache if from Addon); on
    /// TMDB outage, fall back without caching as unmapped.
    FindThenTmdb,
    /// Look up an anime id via ARM; on a hit, keep the link (and season if
    /// known) and open TMDB's record; on a definitive miss, keep the miss for
    /// its TTL and fall back; on outage, fall back without keeping a miss.
    ArmThenTmdb,
    /// Return the kept Addon-keyed copy; queue a background refresh if stale.
    ReturnAddonCached { refresh: bool },
    /// No TMDB lookup applies: go straight to the fallback ladder.
    Fallback,
}

/// Decide which path opening a Title takes.
///
/// The source Addon's state never blocks a Title whose TMDB id is known or
/// discoverable: TMDB is asked first, and the Addon is only consulted in the
/// fallback ladder when TMDB cannot answer.
pub(crate) fn plan_open(
    id_kind: OpenIdKind,
    kept_link: Option<TmdbId>,
    tmdb_key: bool,
    arm_enabled: bool,
    arm_miss_fresh: bool,
    tmdb_cache: CacheState,
    addon_cache: CacheState,
) -> OpenPlan {
    // 1. A known TMDB id — from `tmdb:<id>` itself or a kept link — wins
    // regardless of Addon state, key presence, or whether ARM is switched off.
    let known_tmdb = match id_kind {
        OpenIdKind::Tmdb(id) => Some(id),
        _ => kept_link,
    };
    if let Some(id) = known_tmdb {
        return match tmdb_cache {
            CacheState::Fresh => OpenPlan::ReturnTmdbCached { id, refresh: false },
            CacheState::Stale => OpenPlan::ReturnTmdbCached { id, refresh: true },
            CacheState::Absent => OpenPlan::OpenTmdb { id },
        };
    }

    // 2. No kept link yet. A whole-title IMDb id asks `/find` when we hold a
    // key and do not already hold a fresh unmapped copy.
    if id_kind == OpenIdKind::Imdb {
        return match (tmdb_key, addon_cache) {
            (_, CacheState::Fresh) => OpenPlan::ReturnAddonCached { refresh: false },
            (true, CacheState::Absent) => OpenPlan::FindThenTmdb,
            (true, CacheState::Stale) => OpenPlan::ReturnAddonCached { refresh: true },
            (false, CacheState::Stale) => OpenPlan::ReturnAddonCached { refresh: true },
            (false, CacheState::Absent) => OpenPlan::Fallback,
        };
    }

    // 3. No kept link yet. A whole-title anime id asks ARM when the switch is
    // on and no fresh miss is kept — even when an Addon-keyed copy was cached
    // while ARM was off or after an earlier miss that has since expired.
    if id_kind == OpenIdKind::Anime {
        if arm_enabled && !arm_miss_fresh {
            return OpenPlan::ArmThenTmdb;
        }
        return match addon_cache {
            CacheState::Fresh => OpenPlan::ReturnAddonCached { refresh: false },
            CacheState::Stale => OpenPlan::ReturnAddonCached { refresh: true },
            CacheState::Absent => OpenPlan::Fallback,
        };
    }

    // 4. Non-mappable ids (custom namespace, `tt` episode id, unsupported type)
    // stay on the Addon/fallback path.
    match addon_cache {
        CacheState::Fresh => OpenPlan::ReturnAddonCached { refresh: false },
        CacheState::Stale => OpenPlan::ReturnAddonCached { refresh: true },
        CacheState::Absent => OpenPlan::Fallback,
    }
}

/// Which fallback source supplies the Title when TMDB has no record or is down
/// with no TMDB-keyed copy kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FallbackSource {
    AddonMeta,
    KeptCopy,
    Preview,
    None,
}

/// Pick the first available fallback source in order: source Addon's `meta`,
/// then any kept copy, then the Catalog card's preview.
pub(crate) fn fallback_source(
    addon_answered: bool,
    has_kept_copy: bool,
    has_preview: bool,
) -> FallbackSource {
    if addon_answered {
        FallbackSource::AddonMeta
    } else if has_kept_copy {
        FallbackSource::KeptCopy
    } else if has_preview {
        FallbackSource::Preview
    } else {
        FallbackSource::None
    }
}

/// Whether a TMDB fallback should be written to the Title cache under an
/// Addon-keyed `TitleSource::Addon` entry.
///
/// An outage is not "no record": caching an Addon fallback after a failed
/// `/find` would suppress retrying TMDB for a month. Only a definitive "no
/// record" (or an id TMDB never answers for) is cached as unmapped.
pub(crate) fn cache_unmapped_fallback(
    known_tmdb: Option<TmdbId>,
    tmdb_outage: bool,
    from_addon_meta: bool,
) -> bool {
    known_tmdb.is_none() && !tmdb_outage && from_addon_meta
}

/// Whether a fallback page keeps TMDB's identity instead of the Addon's.
///
/// When a link is known and TMDB is down with no kept copy, Watch progress
/// started from the fallback page must not create a second identity that stays.
pub(crate) fn fallback_key(known_tmdb: Option<TmdbId>, addon_key: TitleKey) -> TitleKey {
    match known_tmdb {
        Some(id) => TitleKey::Tmdb { id: id.0 },
        None => addon_key,
    }
}

/// Spell each Video that names a season and episode in TMDB's spelling so
/// Watch progress started from a fallback or legacy copy shares one identity
/// with the TMDB record. A Video with no season or episode keeps its own id.
pub(crate) fn respell_videos_for_tmdb(videos: &mut [Video], id: TmdbId) {
    for video in videos {
        if let (Some(season), Some(episode)) = (video.season, video.episode) {
            video.id = tmdb::video_spelling(id, Some((season, episode)));
        }
    }
}

/// Move a fallback or legacy Title onto its TMDB identity (`tmdb:<id>`, no
/// Addon, and numbered Videos respelled to `tmdb:<id>:<s>:<e>`).
pub(crate) fn as_tmdb_identity(title: &mut Title, id: TmdbId) {
    as_tmdb_identity_for_season(title, id, None);
}

/// Move a fallback or legacy Title onto its TMDB identity, overriding each
/// non-special episode's season number when a season-scoped link (e.g. from
/// ARM) tells us which TMDB season this anime entry represents.
pub(crate) fn as_tmdb_identity_for_season(
    title: &mut Title,
    id: TmdbId,
    known_season: Option<u32>,
) {
    title.key = fallback_key(Some(id), title.key.clone());
    title.id = tmdb::video_spelling(id, None);
    title.addon = None;
    if let Some(season) = known_season {
        for video in &mut title.videos {
            if let Some(episode) = video.episode {
                if video.season == Some(0) {
                    video.id = tmdb::video_spelling(id, Some((0, episode)));
                } else {
                    video.season = Some(season);
                    video.id = tmdb::video_spelling(id, Some((season, episode)));
                }
            }
        }
    } else {
        respell_videos_for_tmdb(&mut title.videos, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addon::AddonId;

    #[test]
    fn open_id_kind_classifies_tmdb_imdb_episode_and_type_mismatch() {
        assert_eq!(
            OpenIdKind::of("movie", "tmdb:603"),
            OpenIdKind::Tmdb(TmdbId(603))
        );
        assert_eq!(
            OpenIdKind::of("series", "tmdb:1396"),
            OpenIdKind::Tmdb(TmdbId(1396))
        );
        assert_eq!(OpenIdKind::of("movie", "tt0133093"), OpenIdKind::Imdb);
        assert_eq!(OpenIdKind::of("series", "tt0903747"), OpenIdKind::Imdb);
        assert_eq!(
            OpenIdKind::of("series", "tt0903747:1:1"),
            OpenIdKind::Other,
            "an IMDb episode id must not be treated as a whole-title IMDb lookup"
        );
        assert_eq!(OpenIdKind::of("series", "kitsu:12"), OpenIdKind::Anime);
        assert_eq!(OpenIdKind::of("movie", "kitsu:11614"), OpenIdKind::Anime);
        assert_eq!(OpenIdKind::of("series", "mal:25777"), OpenIdKind::Anime);
        assert_eq!(OpenIdKind::of("series", "anilist:20958"), OpenIdKind::Anime);
        assert_eq!(OpenIdKind::of("series", "anidb:10944"), OpenIdKind::Anime);
        assert_eq!(OpenIdKind::of("series", "kitsu:12:3"), OpenIdKind::Other);
        assert_eq!(OpenIdKind::of("channel", "kitsu:12"), OpenIdKind::Other);
        assert_eq!(
            OpenIdKind::of("channel", "tt0133093"),
            OpenIdKind::Other,
            "TMDB has no records for unsupported protocol types"
        );
    }

    #[test]
    fn plan_open_table() {
        use CacheState::{Absent, Fresh, Stale};
        use OpenIdKind::{Imdb, Other, Tmdb};
        use OpenPlan::*;

        struct Case {
            label: &'static str,
            id_kind: OpenIdKind,
            link: Option<TmdbId>,
            key: bool,
            tmdb_cache: CacheState,
            addon_cache: CacheState,
            expected: OpenPlan,
        }
        let case = |label, id_kind, link, key, tmdb_cache, addon_cache, expected| Case {
            label,
            id_kind,
            link,
            key,
            tmdb_cache,
            addon_cache,
            expected,
        };

        let id = TmdbId(603);
        let cases = [
            // Direct tmdb: id
            case(
                "tmdb fresh",
                Tmdb(id),
                None,
                true,
                Fresh,
                Absent,
                ReturnTmdbCached { id, refresh: false },
            ),
            case(
                "tmdb stale",
                Tmdb(id),
                None,
                true,
                Stale,
                Absent,
                ReturnTmdbCached { id, refresh: true },
            ),
            case(
                "tmdb absent with key",
                Tmdb(id),
                None,
                true,
                Absent,
                Absent,
                OpenTmdb { id },
            ),
            case(
                "tmdb absent without key",
                Tmdb(id),
                None,
                false,
                Absent,
                Absent,
                OpenTmdb { id },
            ),
            // Kept link overrides Addon/cache/key
            case(
                "linked imdb fresh",
                Imdb,
                Some(id),
                true,
                Fresh,
                Fresh,
                ReturnTmdbCached { id, refresh: false },
            ),
            case(
                "linked imdb stale",
                Imdb,
                Some(id),
                false,
                Stale,
                Absent,
                ReturnTmdbCached { id, refresh: true },
            ),
            case(
                "linked imdb absent key",
                Imdb,
                Some(id),
                true,
                Absent,
                Absent,
                OpenTmdb { id },
            ),
            case(
                "linked imdb absent no key",
                Imdb,
                Some(id),
                false,
                Absent,
                Absent,
                OpenTmdb { id },
            ),
            case(
                "linked custom id",
                Other,
                Some(id),
                true,
                Absent,
                Absent,
                OpenTmdb { id },
            ),
            // Unlinked imdb
            case(
                "unlinked imdb key absent",
                Imdb,
                None,
                true,
                Absent,
                Absent,
                FindThenTmdb,
            ),
            case(
                "unlinked imdb key fresh addon",
                Imdb,
                None,
                true,
                Absent,
                Fresh,
                ReturnAddonCached { refresh: false },
            ),
            case(
                "unlinked imdb key stale addon",
                Imdb,
                None,
                true,
                Absent,
                Stale,
                ReturnAddonCached { refresh: true },
            ),
            case(
                "unlinked imdb no key absent",
                Imdb,
                None,
                false,
                Absent,
                Absent,
                Fallback,
            ),
            case(
                "unlinked imdb no key stale",
                Imdb,
                None,
                false,
                Absent,
                Stale,
                ReturnAddonCached { refresh: true },
            ),
            // Non-mappable id
            case(
                "other fresh",
                Other,
                None,
                true,
                Absent,
                Fresh,
                ReturnAddonCached { refresh: false },
            ),
            case(
                "other stale",
                Other,
                None,
                true,
                Absent,
                Stale,
                ReturnAddonCached { refresh: true },
            ),
            case("other absent", Other, None, true, Absent, Absent, Fallback),
        ];

        for c in cases {
            assert_eq!(
                plan_open(
                    c.id_kind,
                    c.link,
                    c.key,
                    true,
                    false,
                    c.tmdb_cache,
                    c.addon_cache
                ),
                c.expected,
                "case: {}",
                c.label
            );
        }

        // Anime cases
        assert_eq!(
            plan_open(OpenIdKind::Anime, None, true, true, false, Absent, Absent),
            ArmThenTmdb
        );
        assert_eq!(
            plan_open(OpenIdKind::Anime, None, false, true, false, Absent, Absent),
            ArmThenTmdb,
            "ARM needs no TMDB key"
        );
        assert_eq!(
            plan_open(OpenIdKind::Anime, None, true, false, false, Absent, Absent),
            Fallback,
            "switch off makes no ARM request"
        );
        assert_eq!(
            plan_open(OpenIdKind::Anime, None, true, true, true, Absent, Absent),
            Fallback,
            "fresh miss skips ARM"
        );
        assert_eq!(
            plan_open(OpenIdKind::Anime, None, true, true, true, Absent, Fresh),
            ReturnAddonCached { refresh: false },
            "fresh miss with cached Addon copy serves the cached copy"
        );
        assert_eq!(
            plan_open(OpenIdKind::Anime, None, true, true, false, Absent, Fresh),
            ArmThenTmdb,
            "an expired miss or re-enabled ARM switch retries ARM past a cached Addon copy"
        );
        assert_eq!(
            plan_open(OpenIdKind::Anime, None, true, false, false, Absent, Fresh),
            ReturnAddonCached { refresh: false },
            "switch off serves cached Addon copy without asking ARM"
        );
        assert_eq!(
            plan_open(
                OpenIdKind::Anime,
                Some(id),
                true,
                false,
                false,
                Absent,
                Absent
            ),
            OpenTmdb { id },
            "kept anime link still opens TMDB when switch is off"
        );
    }

    #[test]
    fn fallback_source_orders_addon_then_kept_copy_then_preview() {
        assert_eq!(fallback_source(true, true, true), FallbackSource::AddonMeta);
        assert_eq!(fallback_source(false, true, true), FallbackSource::KeptCopy);
        assert_eq!(fallback_source(false, false, true), FallbackSource::Preview);
        assert_eq!(fallback_source(false, false, false), FallbackSource::None);
    }

    #[test]
    fn outage_never_caches_unmapped_and_known_link_keeps_tmdb_key() {
        let addon = AddonId::parse("com.linvo.cinemeta").expect("addon id");
        let addon_key = TitleKey::Addon {
            addon,
            id: "tt0133093".to_owned(),
        };

        assert!(!cache_unmapped_fallback(Some(TmdbId(603)), true, true));
        assert!(!cache_unmapped_fallback(Some(TmdbId(603)), false, true));
        assert!(!cache_unmapped_fallback(None, true, true));
        assert!(!cache_unmapped_fallback(None, false, false));
        assert!(cache_unmapped_fallback(None, false, true));

        assert_eq!(
            fallback_key(Some(TmdbId(603)), addon_key.clone()),
            TitleKey::Tmdb { id: 603 }
        );
        assert_eq!(fallback_key(None, addon_key.clone()), addon_key);
    }

    #[test]
    fn as_tmdb_identity_respells_numbered_videos_and_leaves_unnumbered_alone() {
        let addon = AddonId::parse("com.linvo.cinemeta").expect("addon id");
        let mut title = Title {
            addon: Some(addon.clone()),
            id: "tt0903747".to_owned(),
            key: TitleKey::Addon {
                addon,
                id: "tt0903747".to_owned(),
            },
            r#type: "series".to_owned(),
            name: "Breaking Bad".to_owned(),
            poster: None,
            background: None,
            logo: None,
            description: None,
            release_info: None,
            runtime: None,
            imdb_rating: None,
            genres: Vec::new(),
            videos: vec![
                Video {
                    id: "tt0903747:1:1".to_owned(),
                    name: Some("Pilot".to_owned()),
                    season: Some(1),
                    episode: Some(1),
                    thumbnail: None,
                    air_date: None,
                    description: None,
                },
                Video {
                    id: "tt0903747:special".to_owned(),
                    name: Some("Special".to_owned()),
                    season: Some(0),
                    episode: None,
                    thumbnail: None,
                    air_date: None,
                    description: None,
                },
                Video {
                    id: "tt0903747:trailer".to_owned(),
                    name: Some("Trailer".to_owned()),
                    season: None,
                    episode: None,
                    thumbnail: None,
                    air_date: None,
                    description: None,
                },
            ],
            ratings: Vec::new(),
            certification: None,
            tagline: None,
            cast: Vec::new(),
            directors: Vec::new(),
            writers: Vec::new(),
        };

        as_tmdb_identity(&mut title, TmdbId(1396));

        assert_eq!(title.key, TitleKey::Tmdb { id: 1396 });
        assert_eq!(title.id, "tmdb:1396");
        assert_eq!(title.addon, None);
        assert_eq!(title.videos[0].id, "tmdb:1396:1:1");
        assert_eq!(title.videos[1].id, "tt0903747:special");
        assert_eq!(title.videos[2].id, "tt0903747:trailer");
    }
}
