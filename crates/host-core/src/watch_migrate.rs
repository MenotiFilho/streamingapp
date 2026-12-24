//! Pure planning and merge rules for migrating legacy Watch progress entries
//! onto TMDB's identity (`tmdb:<id>`, ADR-0048, ADR-0049).
//!
//! No network, no store, no locks: callers resolve missing links off the change
//! lock first, then re-read live Watch progress under the lock and pass it here
//! to produce an atomic [`MigrationPlan`].

use std::collections::BTreeMap;

use crate::meta::{episode_of, TitleKey};
use crate::progress::{TitleCard, TitleStub, WatchProgress};
use crate::request::VideoRef;
use crate::title_cache::CachedTitle;
use crate::title_link::TitleLink;
use crate::title_open::OpenIdKind;
use crate::tmdb::{self, Kind, TmdbId};

/// An atomic batch of Watch progress changes: old rows to delete and merged
/// `tmdb:` rows to upsert in one transaction.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MigrationPlan {
    pub(crate) remove: Vec<VideoRef>,
    pub(crate) write: Vec<WatchProgress>,
}

impl MigrationPlan {
    pub(crate) fn is_empty(&self) -> bool {
        self.remove.is_empty() && self.write.is_empty()
    }
}

/// Whether any Watch progress entry is a candidate for linking to TMDB
/// (a whole-title IMDb or anime id that is not already `tmdb:`).
pub(crate) fn has_candidates(watch: &[WatchProgress]) -> bool {
    watch.iter().any(|entry| {
        matches!(
            OpenIdKind::of(entry.title.r#type(), entry.title.id()),
            OpenIdKind::Imdb | OpenIdKind::Anime
        )
    })
}

/// Unique `(type, source_id)` pairs worth resolving before planning a
/// migration pass, preserving first-seen order.
pub(crate) fn candidates(watch: &[WatchProgress]) -> Vec<(String, String)> {
    let mut seen: Vec<(String, String)> = Vec::new();
    for entry in watch {
        let r#type = entry.title.r#type();
        let id = entry.title.id();
        if !matches!(
            OpenIdKind::of(r#type, id),
            OpenIdKind::Imdb | OpenIdKind::Anime
        ) {
            continue;
        }
        if !seen.iter().any(|(t, s)| t == r#type && s == id) {
            seen.push((r#type.to_owned(), id.to_owned()));
        }
    }
    seen
}

/// Merge two Watch progress entries that collapse onto the same `Video`:
///
/// - `position` and `updated_at` come from the newer entry (ties favour
///   `existing`, so an already-migrated `tmdb:` row wins a tie).
/// - `duration` comes from the newer entry, falling back to the older entry's
///   duration if the newer entry has none.
/// - `watched` is `true` if **either** entry was watched.
/// - `stream_addon` and `binge_group` stay paired and come from the newest
///   entry that carries them (so a newer Stremio pull with neither preserves
///   the older entry's continuity, without mixing one Addon with another
///   Addon's `binge_group`).
pub(crate) fn merge_entries(existing: &WatchProgress, incoming: &WatchProgress) -> WatchProgress {
    let (newer, older) = if incoming.updated_at > existing.updated_at {
        (incoming, existing)
    } else {
        (existing, incoming)
    };

    let (stream_addon, binge_group) = if newer.stream_addon.is_some() || newer.binge_group.is_some()
    {
        (newer.stream_addon.clone(), newer.binge_group.clone())
    } else {
        (older.stream_addon.clone(), older.binge_group.clone())
    };

    WatchProgress {
        video: newer.video.clone(),
        title: newer.title.clone(),
        position: newer.position,
        duration: newer.duration.or(older.duration),
        watched: newer.watched || older.watched,
        stream_addon,
        binge_group,
        dismissed: newer.dismissed,
        updated_at: newer.updated_at,
    }
}

/// Build the migration plan against the live Watch progress, kept links, and
/// kept cached Titles.
///
/// Entries that cannot be linked, anime series links whose `tmdb_season` is
/// unknown, unparseable or unnumbered episode ids, and the currently playing
/// video (when supplied in `skip`) are left untouched.
pub(crate) fn plan_migration(
    live: &[WatchProgress],
    links: &[TitleLink],
    cached: &[CachedTitle],
    skip: Option<&VideoRef>,
) -> MigrationPlan {
    // Map target (video_type, video_id) -> accumulated WatchProgress.
    // Using BTreeMap keeps write ordering deterministic.
    let mut targets: BTreeMap<(String, String), WatchProgress> = BTreeMap::new();
    let mut remove: Vec<VideoRef> = Vec::new();

    for entry in live {
        if skip.is_some_and(|playing| playing == &entry.video) {
            continue;
        }
        let Some(migrated) = migrate_entry(entry, links, cached) else {
            continue;
        };

        let target_key = (migrated.video.r#type.clone(), migrated.video.id.clone());
        remove.push(entry.video.clone());

        let merged = if let Some(acc) = targets.remove(&target_key) {
            merge_entries(&acc, &migrated)
        } else if let Some(existing_tmdb) = live.iter().find(|other| other.video == migrated.video)
        {
            merge_entries(existing_tmdb, &migrated)
        } else {
            migrated
        };
        targets.insert(target_key, merged);
    }

    MigrationPlan {
        remove,
        write: targets.into_values().collect(),
    }
}

/// Apply a committed [`MigrationPlan`] to the in-memory Watch progress list,
/// preserving most-recent-first order.
pub(crate) fn apply_migration(watch: &mut Vec<WatchProgress>, plan: &MigrationPlan) {
    if plan.is_empty() {
        return;
    }
    watch.retain(|entry| !plan.remove.contains(&entry.video));
    for entry in &plan.write {
        watch.retain(|held| held.video != entry.video);
        watch.push(entry.clone());
    }
    watch.sort_by_key(|entry| std::cmp::Reverse(entry.updated_at));
}

/// Respell one legacy Watch progress entry onto `tmdb:<id>`, or `None` when it
/// is already migrated, unlinked, or cannot be mapped without guessing.
fn migrate_entry(
    entry: &WatchProgress,
    links: &[TitleLink],
    cached: &[CachedTitle],
) -> Option<WatchProgress> {
    let r#type = entry.title.r#type();
    let source_id = entry.title.id();
    let kind = Kind::parse(r#type)?;

    let (tmdb_id, target_video_id) = match OpenIdKind::of(r#type, source_id) {
        OpenIdKind::Imdb => {
            let link = links.iter().find(|link| {
                link.r#type == r#type && link.source_id == source_id && link.tmdb_season.is_none()
            })?;
            let tmdb_id = TmdbId::from_number(link.tmdb_id)?;
            let video_id = respell_imdb_video(kind, source_id, &entry.video.id, tmdb_id)?;
            (tmdb_id, video_id)
        }
        OpenIdKind::Anime => {
            let link = links
                .iter()
                .find(|link| link.r#type == r#type && link.source_id == source_id)?;
            let tmdb_id = TmdbId::from_number(link.tmdb_id)?;
            let video_id =
                respell_anime_video(kind, source_id, &entry.video.id, tmdb_id, link.tmdb_season)?;
            (tmdb_id, video_id)
        }
        OpenIdKind::Tmdb(_) | OpenIdKind::Other => return None,
    };

    let video = VideoRef::parse(&entry.video.r#type, &target_video_id).ok()?;
    let title = migrated_stub(&entry.title, tmdb_id, cached)?;

    Some(WatchProgress {
        video,
        title,
        position: entry.position,
        duration: entry.duration,
        watched: entry.watched,
        stream_addon: entry.stream_addon.clone(),
        binge_group: entry.binge_group.clone(),
        dismissed: entry.dismissed,
        updated_at: entry.updated_at,
    })
}

/// Respell an IMDb film (`tt...`) or episode (`tt...:s:e`) video id.
fn respell_imdb_video(
    kind: Kind,
    source_id: &str,
    video_id: &str,
    tmdb_id: TmdbId,
) -> Option<String> {
    match kind {
        Kind::Movie => (video_id == source_id).then(|| tmdb::video_spelling(tmdb_id, None)),
        Kind::Tv => {
            let (prefix, season, episode) = episode_of(video_id)?;
            (prefix == source_id).then(|| tmdb::video_spelling(tmdb_id, Some((season, episode))))
        }
    }
}

/// Respell an anime film (`kitsu:11614`) or series episode (`kitsu:8671:3`,
/// `kitsu:8671:1:3`, or special `kitsu:8671:0:1`). Refuses to guess when a
/// series link has no known `tmdb_season`.
fn respell_anime_video(
    kind: Kind,
    source_id: &str,
    video_id: &str,
    tmdb_id: TmdbId,
    tmdb_season: Option<u32>,
) -> Option<String> {
    match kind {
        Kind::Movie => {
            // Only a whole-title link may migrate a film.
            if tmdb_season.is_some() || video_id != source_id {
                return None;
            }
            Some(tmdb::video_spelling(tmdb_id, None))
        }
        Kind::Tv => {
            let season = tmdb_season?;
            // First check `<source_id>:<season>:<episode>` (prefix match is
            // essential because `episode_of("kitsu:8671:3")` returns prefix
            // `"kitsu"`, not `"kitsu:8671"`).
            if let Some((prefix, raw_season, episode)) = episode_of(video_id) {
                if prefix == source_id {
                    let mapped_season = if raw_season == 0 { 0 } else { season };
                    return Some(tmdb::video_spelling(
                        tmdb_id,
                        Some((mapped_season, episode)),
                    ));
                }
            }
            // Otherwise accept `<source_id>:<episode>`.
            let rest = video_id.strip_prefix(source_id)?.strip_prefix(':')?;
            if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let episode = rest.parse::<u32>().ok()?;
            Some(tmdb::video_spelling(tmdb_id, Some((season, episode))))
        }
    }
}

/// Build the migrated `TitleStub` with `addon: None` and `id: "tmdb:<id>"`,
/// preserving existing metadata and filling missing art or placeholder name
/// from a held TMDB cache copy if one exists.
fn migrated_stub(old: &TitleStub, tmdb_id: TmdbId, cached: &[CachedTitle]) -> Option<TitleStub> {
    let tmdb_title_id = tmdb::video_spelling(tmdb_id, None);
    let kept = cached
        .iter()
        .filter(|held| {
            held.title.key == TitleKey::Tmdb { id: tmdb_id.0 } && held.title.r#type == old.r#type()
        })
        .max_by_key(|held| held.read_at)
        .map(|held| &held.title);

    let name = if old.name() == old.id() {
        kept.map(|title| title.name.clone())
            .unwrap_or_else(|| old.name().to_owned())
    } else {
        old.name().to_owned()
    };
    let poster = old
        .poster()
        .map(str::to_owned)
        .or_else(|| kept.and_then(|title| title.poster.clone()));
    let background = old
        .background()
        .map(str::to_owned)
        .or_else(|| kept.and_then(|title| title.background.clone()));
    let logo = old
        .logo()
        .map(str::to_owned)
        .or_else(|| kept.and_then(|title| title.logo.clone()));

    TitleStub::parse(&TitleCard {
        addon: None,
        id: tmdb_title_id,
        r#type: old.r#type().to_owned(),
        name,
        poster,
        background,
        logo,
    })
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addon::AddonId;
    use crate::meta::Title;
    use crate::title_cache::TitleSource;

    fn addon(id: &str) -> AddonId {
        AddonId::parse(id).expect("valid addon id")
    }

    fn stub(addon_id: Option<&str>, r#type: &str, id: &str, name: &str) -> TitleStub {
        TitleStub::parse(&TitleCard {
            addon: addon_id.map(addon),
            id: id.to_owned(),
            r#type: r#type.to_owned(),
            name: name.to_owned(),
            poster: Some("https://images.example.org/poster.jpg".to_owned()),
            background: Some("https://images.example.org/bg.jpg".to_owned()),
            logo: Some("https://images.example.org/logo.png".to_owned()),
        })
        .expect("valid stub")
    }

    fn entry(
        title: TitleStub,
        video_id: &str,
        position: Option<f64>,
        duration: Option<f64>,
        watched: bool,
        updated_at: i64,
    ) -> WatchProgress {
        WatchProgress {
            video: VideoRef::parse(title.r#type(), video_id).expect("valid video ref"),
            title,
            position,
            duration,
            watched,
            stream_addon: None,
            binge_group: None,
            dismissed: false,
            updated_at,
        }
    }

    fn with_stream(
        mut entry: WatchProgress,
        stream_addon: &str,
        binge_group: Option<&str>,
    ) -> WatchProgress {
        entry.stream_addon = Some(addon(stream_addon));
        entry.binge_group = binge_group.map(str::to_owned);
        entry
    }

    fn cached_tmdb(r#type: &str, id: u32, name: &str) -> CachedTitle {
        CachedTitle {
            title: Title {
                addon: None,
                id: format!("tmdb:{id}"),
                key: TitleKey::Tmdb { id },
                r#type: r#type.to_owned(),
                name: name.to_owned(),
                poster: Some("https://image.tmdb.org/p.jpg".to_owned()),
                background: Some("https://image.tmdb.org/b.jpg".to_owned()),
                logo: Some("https://image.tmdb.org/l.png".to_owned()),
                description: None,
                release_info: None,
                runtime: None,
                imdb_rating: None,
                genres: Vec::new(),
                videos: Vec::new(),
                ratings: Vec::new(),
                certification: None,
                tagline: None,
                cast: Vec::new(),
                directors: Vec::new(),
                writers: Vec::new(),
            },
            read_at: 1_000,
            source: TitleSource::Tmdb,
            status: None,
            next_episode: None,
        }
    }

    #[test]
    fn merge_picks_newest_position_ors_watched_and_falls_back_duration() {
        let target = stub(None, "series", "tmdb:1396", "Breaking Bad");
        let older = with_stream(
            entry(
                target.clone(),
                "tmdb:1396:1:1",
                Some(400.0),
                Some(2800.0),
                true,
                1_000,
            ),
            "org.addon.old",
            Some("group-old"),
        );
        let newer = entry(
            target.clone(),
            "tmdb:1396:1:1",
            Some(900.0),
            None,
            false,
            2_000,
        );

        let merged = merge_entries(&older, &newer);
        assert_eq!(merged.position, Some(900.0));
        assert_eq!(merged.duration, Some(2800.0));
        assert_eq!(merged.updated_at, 2_000);
        assert!(merged.watched, "watched is OR of both entries");
        assert_eq!(
            merged.stream_addon.as_ref().map(AddonId::as_str),
            Some("org.addon.old")
        );
        assert_eq!(merged.binge_group.as_deref(), Some("group-old"));

        // Argument order does not change the result.
        assert_eq!(merge_entries(&newer, &older), merged);
    }

    #[test]
    fn merge_keeps_stream_addon_and_binge_group_paired_from_newest_entry_that_has_them() {
        let target = stub(None, "series", "tmdb:1396", "Breaking Bad");
        let older = with_stream(
            entry(
                target.clone(),
                "tmdb:1396:1:1",
                Some(200.0),
                Some(2800.0),
                false,
                1_000,
            ),
            "org.addon.old",
            Some("group-old"),
        );
        let newer_with_addon_only = with_stream(
            entry(
                target.clone(),
                "tmdb:1396:1:1",
                Some(600.0),
                Some(2820.0),
                false,
                2_000,
            ),
            "org.addon.new",
            None,
        );
        let merged = merge_entries(&older, &newer_with_addon_only);
        assert_eq!(
            merged.stream_addon.as_ref().map(AddonId::as_str),
            Some("org.addon.new")
        );
        assert_eq!(
            merged.binge_group, None,
            "never mix a newer Addon with an older Addon's binge_group"
        );
        assert_eq!(merged.duration, Some(2820.0));

        let newer_with_both = with_stream(
            entry(
                target,
                "tmdb:1396:1:1",
                Some(700.0),
                Some(2850.0),
                false,
                3_000,
            ),
            "org.addon.newest",
            Some("group-newest"),
        );
        let merged2 = merge_entries(&older, &newer_with_both);
        assert_eq!(
            merged2.stream_addon.as_ref().map(AddonId::as_str),
            Some("org.addon.newest")
        );
        assert_eq!(merged2.binge_group.as_deref(), Some("group-newest"));
    }

    #[test]
    fn merge_tie_on_updated_at_favours_existing_entry() {
        let target = stub(None, "movie", "tmdb:603", "The Matrix");
        let existing = with_stream(
            entry(
                target.clone(),
                "tmdb:603",
                Some(1200.0),
                Some(8160.0),
                false,
                5_000,
            ),
            "org.addon.existing",
            Some("g1"),
        );
        let incoming = with_stream(
            entry(target, "tmdb:603", Some(800.0), Some(8100.0), true, 5_000),
            "org.addon.incoming",
            Some("g2"),
        );

        let merged = merge_entries(&existing, &incoming);
        assert_eq!(merged.position, Some(1200.0));
        assert_eq!(merged.duration, Some(8160.0));
        assert!(merged.watched);
        assert_eq!(
            merged.stream_addon.as_ref().map(AddonId::as_str),
            Some("org.addon.existing")
        );
    }

    #[test]
    fn plan_migrates_imdb_film_and_series_and_leaves_unparseable_alone() {
        let movie = with_stream(
            entry(
                stub(
                    Some("com.linvo.cinemeta"),
                    "movie",
                    "tt0133093",
                    "The Matrix",
                ),
                "tt0133093",
                Some(600.0),
                Some(8160.0),
                false,
                1_000,
            ),
            "org.stream",
            Some("bg-1"),
        );
        let ep = entry(
            stub(
                Some("com.linvo.cinemeta"),
                "series",
                "tt0903747",
                "Breaking Bad",
            ),
            "tt0903747:2:5",
            Some(300.0),
            Some(2800.0),
            false,
            2_000,
        );
        let unnumbered = entry(
            stub(
                Some("com.linvo.cinemeta"),
                "series",
                "tt0903747",
                "Breaking Bad",
            ),
            "tt0903747:special",
            Some(100.0),
            Some(600.0),
            false,
            3_000,
        );
        let one_number = entry(
            stub(
                Some("com.linvo.cinemeta"),
                "series",
                "tt0903747",
                "Breaking Bad",
            ),
            "tt0903747:1",
            Some(100.0),
            Some(600.0),
            false,
            3_500,
        );
        let custom = entry(
            stub(Some("org.custom"), "series", "custom:42", "Custom Show"),
            "custom:42:1:1",
            Some(50.0),
            Some(1000.0),
            false,
            4_000,
        );
        let links = vec![
            TitleLink::whole("movie", "tt0133093", TmdbId(603)),
            TitleLink::whole("series", "tt0903747", TmdbId(1396)),
        ];

        let plan = plan_migration(
            &[
                movie,
                ep,
                unnumbered.clone(),
                one_number.clone(),
                custom.clone(),
            ],
            &links,
            &[],
            None,
        );

        assert_eq!(plan.remove.len(), 2);
        assert!(plan.remove.iter().any(|v| v.id == "tt0133093"));
        assert!(plan.remove.iter().any(|v| v.id == "tt0903747:2:5"));
        assert_eq!(plan.write.len(), 2);

        let migrated_movie = plan
            .write
            .iter()
            .find(|e| e.video.id == "tmdb:603")
            .expect("migrated movie");
        assert_eq!(migrated_movie.title.addon(), None);
        assert_eq!(migrated_movie.title.id(), "tmdb:603");
        assert_eq!(migrated_movie.title.name(), "The Matrix");
        assert_eq!(
            migrated_movie.title.poster(),
            Some("https://images.example.org/poster.jpg")
        );
        assert_eq!(
            migrated_movie.title.background(),
            Some("https://images.example.org/bg.jpg")
        );
        assert_eq!(
            migrated_movie.title.logo(),
            Some("https://images.example.org/logo.png")
        );
        assert_eq!(
            migrated_movie.stream_addon.as_ref().map(AddonId::as_str),
            Some("org.stream")
        );
        assert_eq!(migrated_movie.binge_group.as_deref(), Some("bg-1"));

        let migrated_ep = plan
            .write
            .iter()
            .find(|e| e.video.id == "tmdb:1396:2:5")
            .expect("migrated episode");
        assert_eq!(migrated_ep.title.addon(), None);
        assert_eq!(migrated_ep.title.id(), "tmdb:1396");
        assert_eq!(migrated_ep.title.name(), "Breaking Bad");
    }

    #[test]
    fn plan_migrates_anime_with_known_season_and_never_guesses_unknown_season() {
        let s2_ep = with_stream(
            entry(
                stub(
                    Some("org.anime"),
                    "series",
                    "kitsu:8671",
                    "Attack on Titan S2",
                ),
                "kitsu:8671:3",
                Some(420.0),
                Some(1440.0),
                false,
                2_000,
            ),
            "org.stream.anime",
            Some("aot-s2"),
        );
        let s2_three_part = entry(
            stub(
                Some("org.anime"),
                "series",
                "kitsu:8671",
                "Attack on Titan S2",
            ),
            "kitsu:8671:1:4",
            Some(100.0),
            Some(1440.0),
            false,
            2_100,
        );
        let s2_special = entry(
            stub(
                Some("org.anime"),
                "series",
                "kitsu:8671",
                "Attack on Titan S2",
            ),
            "kitsu:8671:0:1",
            Some(50.0),
            Some(1440.0),
            false,
            2_200,
        );
        let unknown_season = entry(
            stub(Some("org.anime"), "series", "kitsu:12", "One Piece"),
            "kitsu:12:500",
            Some(300.0),
            Some(1440.0),
            false,
            3_000,
        );
        let anime_film = entry(
            stub(Some("org.anime"), "movie", "kitsu:11614", "Your Name"),
            "kitsu:11614",
            Some(1000.0),
            Some(6360.0),
            false,
            4_000,
        );
        let links = vec![
            TitleLink {
                r#type: "series".to_owned(),
                source_id: "kitsu:8671".to_owned(),
                tmdb_id: 1429,
                tmdb_season: Some(2),
            },
            TitleLink {
                r#type: "series".to_owned(),
                source_id: "kitsu:12".to_owned(),
                tmdb_id: 37854,
                tmdb_season: None,
            },
            TitleLink::whole("movie", "kitsu:11614", TmdbId(372058)),
        ];

        let plan = plan_migration(
            &[s2_ep, s2_three_part, s2_special, unknown_season, anime_film],
            &links,
            &[],
            None,
        );

        assert_eq!(plan.remove.len(), 4);
        assert!(
            !plan.remove.iter().any(|v| v.id == "kitsu:12:500"),
            "unknown anime season must be left untouched"
        );
        assert!(plan.write.iter().any(|e| e.video.id == "tmdb:1429:2:3"));
        assert!(plan.write.iter().any(|e| e.video.id == "tmdb:1429:2:4"));
        assert!(plan.write.iter().any(|e| e.video.id == "tmdb:1429:0:1"));
        assert!(plan.write.iter().any(|e| e.video.id == "tmdb:372058"));
    }

    #[test]
    fn plan_merges_old_entries_with_existing_tmdb_and_each_other() {
        let existing_tmdb = entry(
            stub(None, "series", "tmdb:1429", "Attack on Titan"),
            "tmdb:1429:2:3",
            Some(900.0),
            None,
            false,
            3_000,
        );
        let old_imdb = with_stream(
            entry(
                stub(
                    Some("com.linvo.cinemeta"),
                    "series",
                    "tt2560140",
                    "Attack on Titan",
                ),
                "tt2560140:2:3",
                Some(400.0),
                Some(1440.0),
                true,
                2_000,
            ),
            "org.addon.imdb",
            Some("bg-imdb"),
        );
        let old_kitsu = with_stream(
            entry(
                stub(
                    Some("org.anime"),
                    "series",
                    "kitsu:8671",
                    "Attack on Titan S2",
                ),
                "kitsu:8671:3",
                Some(200.0),
                Some(1400.0),
                false,
                1_000,
            ),
            "org.addon.kitsu",
            Some("bg-kitsu"),
        );
        let links = vec![
            TitleLink::whole("series", "tt2560140", TmdbId(1429)),
            TitleLink {
                r#type: "series".to_owned(),
                source_id: "kitsu:8671".to_owned(),
                tmdb_id: 1429,
                tmdb_season: Some(2),
            },
        ];

        let plan = plan_migration(&[existing_tmdb, old_imdb, old_kitsu], &links, &[], None);
        assert_eq!(plan.remove.len(), 2);
        assert_eq!(plan.write.len(), 1);
        let merged = &plan.write[0];
        assert_eq!(merged.video.id, "tmdb:1429:2:3");
        assert_eq!(merged.position, Some(900.0));
        assert_eq!(merged.duration, Some(1440.0));
        assert!(merged.watched);
        assert_eq!(
            merged.stream_addon.as_ref().map(AddonId::as_str),
            Some("org.addon.imdb")
        );
        assert_eq!(merged.binge_group.as_deref(), Some("bg-imdb"));
    }

    #[test]
    fn plan_fills_missing_art_and_placeholder_name_from_cached_tmdb_title() {
        let bare = entry(
            TitleStub::parse(&TitleCard {
                addon: Some(addon("com.linvo.cinemeta")),
                id: "tt0133093".to_owned(),
                r#type: "movie".to_owned(),
                name: "tt0133093".to_owned(),
                poster: None,
                background: None,
                logo: None,
            })
            .expect("valid stub"),
            "tt0133093",
            Some(120.0),
            Some(8160.0),
            false,
            1_000,
        );
        let links = vec![TitleLink::whole("movie", "tt0133093", TmdbId(603))];
        let cached = vec![cached_tmdb("movie", 603, "The Matrix")];

        let plan = plan_migration(&[bare], &links, &cached, None);
        assert_eq!(plan.write.len(), 1);
        let stub = &plan.write[0].title;
        assert_eq!(stub.name(), "The Matrix");
        assert_eq!(stub.poster(), Some("https://image.tmdb.org/p.jpg"));
        assert_eq!(stub.background(), Some("https://image.tmdb.org/b.jpg"));
        assert_eq!(stub.logo(), Some("https://image.tmdb.org/l.png"));
    }

    #[test]
    fn second_plan_after_apply_is_empty_and_skip_protects_playing_video() {
        let old = entry(
            stub(
                Some("com.linvo.cinemeta"),
                "series",
                "tt0903747",
                "Breaking Bad",
            ),
            "tt0903747:1:1",
            Some(100.0),
            Some(2800.0),
            false,
            1_000,
        );
        let links = vec![TitleLink::whole("series", "tt0903747", TmdbId(1396))];
        let skipped = plan_migration(std::slice::from_ref(&old), &links, &[], Some(&old.video));
        assert!(skipped.is_empty());

        let mut live = vec![old];
        let plan = plan_migration(&live, &links, &[], None);
        assert_eq!(plan.remove.len(), 1);
        assert_eq!(plan.write.len(), 1);

        apply_migration(&mut live, &plan);
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].video.id, "tmdb:1396:1:1");
        assert!(plan_migration(&live, &links, &[], None).is_empty());
    }

    #[test]
    fn candidates_are_unique_and_exclude_tmdb_and_custom_ids() {
        let items = vec![
            entry(
                stub(Some("com.linvo.cinemeta"), "series", "tt0903747", "BB"),
                "tt0903747:1:1",
                Some(10.0),
                None,
                false,
                1,
            ),
            entry(
                stub(Some("com.linvo.cinemeta"), "series", "tt0903747", "BB"),
                "tt0903747:1:2",
                Some(20.0),
                None,
                false,
                2,
            ),
            entry(
                stub(None, "movie", "tmdb:603", "Matrix"),
                "tmdb:603",
                Some(30.0),
                None,
                false,
                3,
            ),
            entry(
                stub(Some("org.anime"), "series", "kitsu:8671", "AoT S2"),
                "kitsu:8671:3",
                Some(40.0),
                None,
                false,
                4,
            ),
            entry(
                stub(Some("org.custom"), "series", "custom:1", "Custom"),
                "custom:1:1:1",
                Some(50.0),
                None,
                false,
                5,
            ),
        ];

        assert!(has_candidates(&items));
        assert_eq!(
            candidates(&items),
            vec![
                ("series".to_owned(), "tt0903747".to_owned()),
                ("series".to_owned(), "kitsu:8671".to_owned()),
            ]
        );
    }
}
