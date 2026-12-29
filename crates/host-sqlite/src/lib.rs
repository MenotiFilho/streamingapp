//! The Host's SQLite store.
//!
//! One database, in the platform data directory, holding everything the Host owns
//! that is not a credential. It implements [`host_core::Store`], so no SQL — and no
//! schema — is visible above this crate.

mod migrations;

use std::path::Path;
use std::sync::{Arc, Mutex};

use host_core::{
    Addon, AddonId, ArmMiss, CachedTitle, Device, DeviceId, DeviceName, FeaturedCatalog,
    InvalidUpNextPlayback, LanguageList, Manifest, ManifestUrl, Mode, NextEpisode, Preferences,
    ProfileId, ProfileRecord, Replacement, SeriesStatus, Store, StoreError, StreamBuffer,
    SubtitleColor, SubtitleScale, SyncedList, Title, TitleCard, TitleKey, TitleLink, TitleSource,
    TitleStub, TokenDigest, TorrentCache, UpNextPlayback, VideoRef, WatchProgress,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction};

pub use migrations::{latest_version, migrate, schema_version, Migration, MIGRATIONS};

/// The key the Subtitle languages are stored under: a JSON array of tags.
const SUBTITLE_LANGUAGES: &str = "subtitle_languages";

/// The key the Audio languages are stored under: a JSON array of tags.
const AUDIO_LANGUAGES: &str = "audio_languages";

/// The key the subtitle colour preference is stored under.
const SUBTITLE_COLOR: &str = "subtitle_color";

/// The key the subtitle size preference is stored under.
const SUBTITLE_SCALE: &str = "subtitle_scale";

/// The key the Stream buffer preference is stored under.
const STREAM_BUFFER: &str = "stream_buffer";

/// The key the Torrent cache preference is stored under.
const TORRENT_CACHE: &str = "torrent_cache";

/// The key the Up next playback preference is stored under.
const UP_NEXT_PLAYBACK: &str = "up_next_playback";

/// The key the Autoplay preference is stored under.
const AUTOPLAY: &str = "autoplay";

/// The key the ARM anime-linking preference is stored under.
const ARM_ENABLED: &str = "arm_enabled";
const SHOW_ADDON_TEXT: &str = "show_addon_text";

/// The keys the Title page's two row preferences are stored under.
const SHOW_CAST: &str = "show_cast";
const SHOW_MORE_LIKE_THIS: &str = "show_more_like_this";

/// The key the permission to keep Addons in step is stored under (ADR-0060).
const ADDON_SYNC: &str = "addon_sync";

/// The key a TV's mode is stored under; no row is none chosen (ADR-0056 §2).
const MODE: &str = "mode";

/// The key the Featured catalog preference is stored under.
const FEATURED_CATALOG: &str = "featured_catalog";

/// The key the Metadata source preference is stored under; no row is TMDB.
const METADATA_SOURCE: &str = "metadata_source";

/// The key the moment the Metadata source in effect last changed is stored
/// under.
const METADATA_SOURCE_CHANGED_AT: &str = "metadata_source_changed_at";

/// The preferences that are an Account profile's; every other is the device's
/// (ADR-0063).
const PROFILE_PREFERENCES: &[&str] = &[
    SUBTITLE_LANGUAGES,
    AUDIO_LANGUAGES,
    SUBTITLE_COLOR,
    SUBTITLE_SCALE,
    UP_NEXT_PLAYBACK,
    AUTOPLAY,
    SHOW_ADDON_TEXT,
    SHOW_CAST,
    SHOW_MORE_LIKE_THIS,
    FEATURED_CATALOG,
    ADDON_SYNC,
];

/// The tables a profile's data is in.
const PROFILE_TABLES: [&str; 4] = [
    "profile_preferences",
    "profile_addons",
    "profile_watch",
    "profile_addon_sync",
];

/// Which halves of the preferences a write takes, and whose the profile's is.
#[derive(Clone, Copy)]
struct Take {
    device: bool,
    profile: Option<ProfileId>,
}

/// Write one preference row, or drop it when the value is `None`: setting and
/// clearing are one decision, so the two preferences cannot drift apart.
fn put_preference(
    transaction: &Transaction<'_>,
    take: Take,
    key: &str,
    value: Option<&str>,
) -> Result<(), StoreError> {
    let written = if PROFILE_PREFERENCES.contains(&key) {
        let Some(profile) = &take.profile else {
            return Ok(());
        };
        let profile = profile.as_str();
        match value {
            Some(value) => transaction.execute(
                "INSERT INTO profile_preferences (profile, key, value) VALUES (?1, ?2, ?3)
                 ON CONFLICT(profile, key) DO UPDATE SET value = excluded.value",
                params![profile, key, value],
            ),
            None => transaction.execute(
                "DELETE FROM profile_preferences WHERE profile = ?1 AND key = ?2",
                params![profile, key],
            ),
        }
    } else {
        if !take.device {
            return Ok(());
        }
        match value {
            Some(value) => transaction.execute(
                "INSERT INTO device_preferences (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            ),
            None => transaction.execute(
                "DELETE FROM device_preferences WHERE key = ?1",
                params![key],
            ),
        }
    };

    written.map(|_| ()).map_err(StoreError::write)
}

/// Upsert one Watch progress row inside an open transaction.
fn upsert_watch_progress(
    transaction: &Transaction<'_>,
    profile: &ProfileId,
    progress: &WatchProgress,
) -> Result<(), StoreError> {
    transaction
        .execute(
            "INSERT INTO profile_watch
                 (video_id, video_type, title_addon, title_id, title_type, title_name,
                  title_poster, title_background, title_logo, position, duration, watched,
                  updated_at, stream_addon, binge_group, dismissed, profile)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
             ON CONFLICT(profile, video_id) DO UPDATE SET
                 video_type       = excluded.video_type,
                 title_addon      = excluded.title_addon,
                 title_id         = excluded.title_id,
                 title_type       = excluded.title_type,
                 title_name       = excluded.title_name,
                 title_poster     = excluded.title_poster,
                 title_background = excluded.title_background,
                 title_logo       = excluded.title_logo,
                 position         = excluded.position,
                 duration         = excluded.duration,
                 watched          = excluded.watched,
                 updated_at       = excluded.updated_at,
                 stream_addon     = excluded.stream_addon,
                 binge_group      = excluded.binge_group,
                 dismissed        = excluded.dismissed",
            params![
                progress.video.id,
                progress.video.r#type,
                progress.title.addon().map(|addon| addon.as_str()),
                progress.title.id(),
                progress.title.r#type(),
                progress.title.name(),
                progress.title.poster(),
                progress.title.background(),
                progress.title.logo(),
                progress.position,
                progress.duration,
                i64::from(progress.watched),
                progress.updated_at,
                progress.stream_addon.as_ref().map(AddonId::as_str),
                progress.binge_group,
                progress.dismissed,
                profile.as_str(),
            ],
        )
        .map(|_| ())
        .map_err(StoreError::write)
}

/// Write every preference row, inside a transaction of the caller's.
fn put_preferences(
    transaction: &Transaction<'_>,
    take: Take,
    preferences: &Preferences,
) -> Result<(), StoreError> {
    put_preference(
        transaction,
        take,
        SUBTITLE_LANGUAGES,
        language_list_row(preferences.subtitle_languages())?.as_deref(),
    )?;
    put_preference(
        transaction,
        take,
        AUDIO_LANGUAGES,
        language_list_row(preferences.audio_languages())?.as_deref(),
    )?;
    // The appearance is always a value — white and 1.0 are answers, not the
    // absence of one — so both rows are written with every preference
    // write, in the same transaction (#126, ADR-0024).
    put_preference(
        transaction,
        take,
        SUBTITLE_COLOR,
        Some(preferences.subtitle_color().as_str()),
    )?;
    let scale = preferences.subtitle_scale().value().to_string();
    put_preference(transaction, take, SUBTITLE_SCALE, Some(&scale))?;
    // The buffer's two numbers are one preference and one row, for the same
    // reason the Featured catalog is one document: a pair written apart can
    // disagree, and a half-read pair is a buffer nobody chose (ADR-0026).
    let buffer = serde_json::to_string(&preferences.stream_buffer()).map_err(StoreError::write)?;
    put_preference(transaction, take, STREAM_BUFFER, Some(&buffer))?;
    // The Torrent cache is one whole number of megabytes, written with every
    // preference write like the buffer beside it (ADR-0042 §3).
    let cache = preferences.torrent_cache().megabytes().to_string();
    put_preference(transaction, take, TORRENT_CACHE, Some(&cache))?;
    // One word from a closed set, written with every preference write like
    // the appearance and the buffer (#276).
    put_preference(
        transaction,
        take,
        UP_NEXT_PLAYBACK,
        Some(preferences.up_next_playback().as_str()),
    )?;
    let autoplay = if preferences.autoplay() {
        "true"
    } else {
        "false"
    };
    put_preference(transaction, take, AUTOPLAY, Some(autoplay))?;
    let arm_enabled = if preferences.arm_enabled() {
        "true"
    } else {
        "false"
    };
    put_preference(transaction, take, ARM_ENABLED, Some(arm_enabled))?;
    let show_addon_text = preferences.show_addon_text().to_string();
    put_preference(transaction, take, SHOW_ADDON_TEXT, Some(&show_addon_text))?;
    let show_cast = preferences.show_cast().to_string();
    put_preference(transaction, take, SHOW_CAST, Some(&show_cast))?;
    let show_more_like_this = preferences.show_more_like_this().to_string();
    put_preference(
        transaction,
        take,
        SHOW_MORE_LIKE_THIS,
        Some(&show_more_like_this),
    )?;
    let addon_sync = preferences.addon_sync().to_string();
    put_preference(transaction, take, ADDON_SYNC, Some(&addon_sync))?;
    put_preference(
        transaction,
        take,
        MODE,
        preferences.mode().map(Mode::as_str),
    )?;
    // The whole pair as one document: an id is only half of what an Addon's
    // Catalog is, and two rows could disagree.
    let featured = match preferences.featured_catalog() {
        Some(featured) => Some(serde_json::to_string(featured).map_err(StoreError::write)?),
        None => None,
    };
    put_preference(transaction, take, FEATURED_CATALOG, featured.as_deref())?;
    put_preference(
        transaction,
        take,
        METADATA_SOURCE,
        preferences.metadata_source().map(AddonId::as_str),
    )?;
    let changed_at = preferences
        .metadata_source_changed_at()
        .map(|at| at.to_string());
    put_preference(
        transaction,
        take,
        METADATA_SOURCE_CHANGED_AT,
        changed_at.as_deref(),
    )?;

    Ok(())
}

/// Replace the Addon rows, inside a transaction of the caller's.
fn put_addons(
    transaction: &Transaction<'_>,
    profile: &ProfileId,
    addons: &[Addon],
) -> Result<(), StoreError> {
    transaction
        .execute(
            "DELETE FROM profile_addons WHERE profile = ?1",
            params![profile.as_str()],
        )
        .map_err(StoreError::write)?;
    for (position, addon) in addons.iter().enumerate() {
        let manifest = serde_json::to_string(addon.manifest()).map_err(StoreError::write)?;
        transaction
            .execute(
                "INSERT INTO profile_addons (id, position, url, manifest, enabled, profile)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    addon.id().as_str(),
                    i64::try_from(position).map_err(StoreError::write)?,
                    addon.manifest_url().as_str(),
                    manifest,
                    i64::from(addon.is_enabled()),
                    profile.as_str(),
                ],
            )
            .map_err(StoreError::write)?;
    }
    Ok(())
}

/// A language list as its row holds it: a JSON array of tags, or no row at all
/// for an empty list, so that "follow the file" is the absence of a choice.
fn language_list_row(list: &LanguageList) -> Result<Option<String>, StoreError> {
    if list.is_empty() {
        return Ok(None);
    }

    serde_json::to_string(list)
        .map(Some)
        .map_err(StoreError::write)
}

/// A language list read back from its row, judged as it was written: a row that
/// drifted is a read failure, never a list no client chose.
fn read_language_list(value: &str, what: &str) -> Result<LanguageList, StoreError> {
    let unusable = |error: String| StoreError::Read {
        detail: format!("the stored {what} are unusable: {error}"),
    };
    let tags: Vec<String> =
        serde_json::from_str(value).map_err(|error| unusable(error.to_string()))?;

    LanguageList::parse(&tags).map_err(|error| unusable(format!("{error:?}")))
}

/// The Host's database.
pub struct SqliteStore {
    connection: Arc<Mutex<Connection>>,
    /// Whose data this handle reads and writes.
    profile: ProfileId,
}

impl SqliteStore {
    /// Open the Host's database, creating it and running any migration it is
    /// missing. The parent directory must exist; the app shell resolves it.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let connection = Connection::open(path).map_err(StoreError::prepare)?;
        Self::prepare(connection)
    }

    /// The same store, in memory: what the store's own tests run against.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let connection = Connection::open_in_memory().map_err(StoreError::prepare)?;
        Self::prepare(connection)
    }

    /// The version of the schema this database is at, for the Host to log at
    /// startup.
    pub fn schema_version(&self) -> Result<u32, StoreError> {
        let connection = self.locked()?;
        migrations::schema_version(&connection)
    }

    fn prepare(mut connection: Connection) -> Result<Self, StoreError> {
        connection
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA foreign_keys = ON;
                 PRAGMA busy_timeout = 5000;",
            )
            .map_err(StoreError::prepare)?;
        migrations::migrate(&mut connection, MIGRATIONS)?;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
            profile: ProfileId::local(),
        })
    }

    fn locked(&self) -> Result<std::sync::MutexGuard<'_, Connection>, StoreError> {
        self.connection.lock().map_err(|_| StoreError::Read {
            detail: "another thread panicked while holding the database".to_owned(),
        })
    }
}

/// The record's row, written inside whatever the caller holds open.
fn put_record(connection: &Connection, record: &ProfileRecord) -> Result<(), StoreError> {
    let record = serde_json::to_string(record).map_err(StoreError::write)?;
    connection
        .execute(
            "INSERT INTO profile_record (id, record) VALUES (0, ?1)
             ON CONFLICT(id) DO UPDATE SET record = excluded.record",
            params![record],
        )
        .map(|_| ())
        .map_err(StoreError::write)
}

/// A profile id read back from a row.
fn stored_profile(id: &str) -> Result<ProfileId, StoreError> {
    ProfileId::parse(id).ok_or_else(|| StoreError::Read {
        detail: "a stored row names no profile".to_owned(),
    })
}

/// Before the local data moves into `into`: its preferences go if local holds
/// any, and its Addons line up behind the local ones, those local names gone.
fn make_way(transaction: &Transaction<'_>, into: &ProfileId) -> Result<(), StoreError> {
    let local = ProfileId::local();
    let ids = params![into.as_str(), local.as_str()];
    transaction
        .execute(
            "DELETE FROM profile_preferences WHERE profile = ?1
             AND EXISTS (SELECT 1 FROM profile_preferences WHERE profile = ?2)",
            ids,
        )
        .map_err(StoreError::write)?;
    transaction
        .execute(
            "DELETE FROM profile_addons WHERE profile = ?1
             AND id IN (SELECT id FROM profile_addons WHERE profile = ?2)",
            ids,
        )
        .map_err(StoreError::write)?;

    let mut statement = transaction
        .prepare(
            "SELECT id FROM profile_addons WHERE profile IN (?1, ?2)
             ORDER BY profile = ?1, position, rowid",
        )
        .map_err(StoreError::write)?;
    let order = statement
        .query_map(ids, |row| row.get::<_, String>(0))
        .map_err(StoreError::write)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(StoreError::write)?;
    // No id is held twice by now, so each names one row of the two.
    for (position, id) in order.iter().enumerate() {
        transaction
            .execute(
                "UPDATE profile_addons SET position = ?1
                 WHERE id = ?2 AND profile IN (?3, ?4)",
                params![
                    i64::try_from(position).map_err(StoreError::write)?,
                    id,
                    into.as_str(),
                    local.as_str()
                ],
            )
            .map_err(StoreError::write)?;
    }
    Ok(())
}

/// One profile's Watch progress, or everyone's, most recently written first.
fn read_watch(
    connection: &Connection,
    profile: Option<&ProfileId>,
) -> Result<Vec<(ProfileId, WatchProgress)>, StoreError> {
    let mut statement = connection
        .prepare(
            "SELECT video_type, video_id, title_addon, title_id, title_type, title_name,
                        title_poster, title_background, title_logo, position, duration, watched,
                        updated_at, stream_addon, binge_group, dismissed, profile
                 FROM profile_watch WHERE ?1 IS NULL OR profile = ?1
                 ORDER BY updated_at DESC,
                          CASE WHEN ?1 IS NULL THEN profile END,
                          CASE WHEN ?1 IS NULL THEN video_id END,
                          rowid",
        )
        .map_err(StoreError::read)?;
    let rows = statement
        .query_map(params![profile.map(ProfileId::as_str)], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<f64>>(9)?,
                row.get::<_, Option<f64>>(10)?,
                row.get::<_, i64>(11)?,
                row.get::<_, i64>(12)?,
                row.get::<_, Option<String>>(13)?,
                row.get::<_, Option<String>>(14)?,
                row.get::<_, bool>(15)?,
                row.get::<_, String>(16)?,
            ))
        })
        .map_err(StoreError::read)?;

    let mut watch = Vec::new();
    for row in rows {
        // Nothing here is named in the message: a Title's addon and id are
        // the owner's Watch progress, and a read failure ends up in a log or
        // in an error a client sees.
        let (
            video_type,
            video_id,
            title_addon,
            title_id,
            title_type,
            title_name,
            title_poster,
            title_background,
            title_logo,
            position,
            duration,
            watched,
            updated_at,
            stream_addon,
            binge_group,
            dismissed,
            owner,
        ) = row.map_err(StoreError::read)?;

        let video = VideoRef::parse(&video_type, &video_id).map_err(|_| StoreError::Read {
            detail: "a stored Watch progress entry names no Video".to_owned(),
        })?;
        // No Addon is a Discovered Title rather than a broken row: a Title
        // TMDB named before any Addon did has none (ADR-0020). What is one is
        // an Addon id that cannot be read at all.
        let addon = title_addon
            .as_deref()
            .map(|addon| {
                AddonId::parse(addon).map_err(|_| StoreError::Read {
                    detail: "a stored Watch progress entry names no Addon".to_owned(),
                })
            })
            .transpose()?;
        // The Title is read back through the same judgement it was written
        // with, so a row that somehow drifted cannot reach a Snapshot.
        let title = TitleStub::parse(&TitleCard {
            addon,
            id: title_id,
            r#type: title_type,
            name: title_name,
            poster: title_poster,
            background: title_background,
            logo: title_logo,
        })
        .map_err(|_| StoreError::Read {
            detail: "a stored Watch progress entry names no Title".to_owned(),
        })?;

        // The Stream's Addon is judged as an Addon id, and a row written
        // before this field existed simply has none — the continuity of an
        // Up next is then unknown, and Playing it refuses for the picker.
        let stream_addon = stream_addon
            .as_deref()
            .map(|addon| {
                AddonId::parse(addon).map_err(|_| StoreError::Read {
                    detail: "a stored Watch progress entry names no Stream Addon".to_owned(),
                })
            })
            .transpose()?;

        let owner = stored_profile(&owner)?;

        watch.push((
            owner,
            WatchProgress {
                video,
                title,
                position,
                duration,
                watched: watched != 0,
                stream_addon,
                binge_group,
                dismissed,
                updated_at,
            },
        ));
    }

    Ok(watch)
}

impl Store for SqliteStore {
    fn for_profile(&self, profile: &ProfileId) -> Arc<dyn Store> {
        Arc::new(Self {
            connection: Arc::clone(&self.connection),
            profile: *profile,
        })
    }

    fn read_profiles(&self) -> Result<ProfileRecord, StoreError> {
        let connection = self.locked()?;
        let row = connection
            .query_row("SELECT record FROM profile_record", [], |row| {
                row.get::<_, String>(0)
            })
            .optional()
            .map_err(StoreError::read)?;
        // What serde says of a bad row is dropped: it quotes names.
        row.map_or_else(
            || Ok(ProfileRecord::default()),
            |record| {
                serde_json::from_str(&record).map_err(|_| StoreError::Read {
                    detail: "the stored profile record is unusable".to_owned(),
                })
            },
        )
    }

    fn write_profiles(&self, record: &ProfileRecord) -> Result<(), StoreError> {
        put_record(&*self.locked()?, record)
    }

    fn adopt_local(&self, into: &ProfileId, record: &ProfileRecord) -> Result<(), StoreError> {
        let mut connection = self.locked()?;
        let transaction = connection.transaction().map_err(StoreError::write)?;
        if *into != ProfileId::local() {
            make_way(&transaction, into)?;
        }
        for table in PROFILE_TABLES {
            transaction
                .execute(
                    &format!("UPDATE OR REPLACE {table} SET profile = ?1 WHERE profile = ?2"),
                    params![into.as_str(), ProfileId::local().as_str()],
                )
                .map_err(StoreError::write)?;
        }
        put_record(&transaction, record)?;
        transaction.commit().map_err(StoreError::write)
    }

    fn read_profile_ids(&self) -> Result<Vec<ProfileId>, StoreError> {
        let connection = self.locked()?;
        let mut statement = connection
            .prepare(
                "SELECT profile FROM profile_watch
                 UNION SELECT profile FROM profile_addons
                 UNION SELECT profile FROM profile_preferences
                 ORDER BY profile",
            )
            .map_err(StoreError::read)?;
        let ids = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(StoreError::read)?;
        ids.map(|id| stored_profile(&id.map_err(StoreError::read)?))
            .collect()
    }

    fn read_all_watch_progress(&self) -> Result<Vec<(ProfileId, WatchProgress)>, StoreError> {
        read_watch(&*self.locked()?, None)
    }

    fn read_preferences(&self) -> Result<Preferences, StoreError> {
        let connection = self.locked()?;
        let mut statement = connection
            .prepare(
                "SELECT key, value FROM device_preferences
                 UNION ALL
                 SELECT key, value FROM profile_preferences WHERE profile = ?1",
            )
            .map_err(StoreError::read)?;
        let rows = statement
            .query_map(params![self.profile.as_str()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(StoreError::read)?;

        let mut subtitle_languages = LanguageList::empty();
        let mut audio_languages = LanguageList::empty();
        let mut subtitle_color = SubtitleColor::default();
        let mut subtitle_scale = SubtitleScale::default();
        let mut stream_buffer = StreamBuffer::default();
        let mut torrent_cache = TorrentCache::default();
        let mut up_next_playback = UpNextPlayback::default();
        let mut autoplay = true;
        let mut arm_enabled = true;
        let mut show_addon_text = false;
        let mut show_cast = true;
        let mut show_more_like_this = true;
        let mut addon_sync = false;
        let mut mode = None;
        let mut featured_catalog = None;
        let mut metadata_source = None;
        let mut metadata_source_changed_at = None;
        for row in rows {
            let (key, value) = row.map_err(StoreError::read)?;
            match key.as_str() {
                SUBTITLE_LANGUAGES => {
                    subtitle_languages = read_language_list(&value, "Subtitle languages")?;
                }
                AUDIO_LANGUAGES => {
                    audio_languages = read_language_list(&value, "Audio languages")?;
                }
                SUBTITLE_COLOR => {
                    subtitle_color =
                        SubtitleColor::parse(&value).map_err(|error| StoreError::Read {
                            detail: format!("the stored subtitle colour is unusable: {error}"),
                        })?;
                }
                SUBTITLE_SCALE => {
                    // A number read back as a number: a row that is not one, or
                    // one outside the range the Host sets, is a read failure
                    // rather than a size no client chose (#126, ADR-0024).
                    let scale = value.parse::<f64>().map_err(|error| StoreError::Read {
                        detail: format!("the stored subtitle size is unusable: {error}"),
                    })?;
                    subtitle_scale =
                        SubtitleScale::parse(scale).map_err(|error| StoreError::Read {
                            detail: format!("the stored subtitle size is unusable: {error}"),
                        })?;
                }
                FEATURED_CATALOG => {
                    // The document is read back, and the Catalog inside it is
                    // judged as it was written: a row that somehow drifted is a
                    // read failure and never a Catalog a Snapshot points Home at.
                    let unusable = |error: String| StoreError::Read {
                        detail: format!("the stored featured catalog is unusable: {error}"),
                    };
                    let featured: FeaturedCatalog = serde_json::from_str(&value)
                        .map_err(|error| unusable(error.to_string()))?;
                    featured_catalog = Some(featured);
                }
                METADATA_SOURCE => {
                    metadata_source =
                        Some(AddonId::parse(&value).map_err(|error| StoreError::Read {
                            detail: format!("the stored Metadata source is unusable: {error}"),
                        })?);
                }
                METADATA_SOURCE_CHANGED_AT => {
                    metadata_source_changed_at =
                        Some(value.parse::<i64>().map_err(|error| StoreError::Read {
                            detail: format!(
                                "the stored Metadata source change is unusable: {error}"
                            ),
                        })?);
                }
                STREAM_BUFFER => {
                    // The pair is read back as one document and judged as it
                    // was written: a row that drifted is a read failure, never
                    // a buffer no client chose (ADR-0026).
                    let unusable = |error: String| StoreError::Read {
                        detail: format!("the stored stream buffer is unusable: {error}"),
                    };
                    stream_buffer = serde_json::from_str(&value)
                        .map_err(|error| unusable(error.to_string()))?;
                }
                TORRENT_CACHE => {
                    // One whole number of megabytes, judged as it was written:
                    // a row that drifted is a read failure, never a ceiling no
                    // client chose (ADR-0042 §3).
                    let unusable = |error: String| StoreError::Read {
                        detail: format!("the stored torrent cache is unusable: {error}"),
                    };
                    let megabytes: u64 = value
                        .parse()
                        .map_err(|error: std::num::ParseIntError| unusable(error.to_string()))?;
                    torrent_cache = TorrentCache::parse(megabytes)
                        .map_err(|error| unusable(error.to_string()))?;
                }
                UP_NEXT_PLAYBACK => {
                    // One word from a closed set, judged as it was written: a
                    // row that drifted is a read failure, never a choice no
                    // client offered (#276).
                    up_next_playback =
                        value
                            .parse()
                            .map_err(|error: InvalidUpNextPlayback| StoreError::Read {
                                detail: format!("the stored Up next playback is unusable: {error}"),
                            })?;
                }
                AUTOPLAY => {
                    autoplay = value.parse::<bool>().map_err(|error| StoreError::Read {
                        detail: format!("the stored Autoplay is unusable: {error}"),
                    })?;
                }
                ARM_ENABLED => {
                    arm_enabled = value.parse::<bool>().map_err(|error| StoreError::Read {
                        detail: format!("the stored ARM linking preference is unusable: {error}"),
                    })?;
                }
                SHOW_ADDON_TEXT => {
                    show_addon_text = value.parse::<bool>().map_err(|error| StoreError::Read {
                        detail: format!("the stored Addon text preference is unusable: {error}"),
                    })?;
                }
                SHOW_CAST => {
                    show_cast = value.parse::<bool>().map_err(|error| StoreError::Read {
                        detail: format!("the stored Cast preference is unusable: {error}"),
                    })?;
                }
                SHOW_MORE_LIKE_THIS => {
                    show_more_like_this =
                        value.parse::<bool>().map_err(|error| StoreError::Read {
                            detail: format!(
                                "the stored More like this preference is unusable: {error}"
                            ),
                        })?;
                }
                ADDON_SYNC => {
                    addon_sync = value.parse::<bool>().map_err(|error| StoreError::Read {
                        detail: format!("the stored Addon sync preference is unusable: {error}"),
                    })?;
                }
                MODE => {
                    mode = Some(value.parse().map_err(|error| StoreError::Read {
                        detail: format!("the stored mode is unusable: {error}"),
                    })?);
                }
                // A preference written by a newer Host than this one: leaving it
                // alone keeps it for the Host that understands it.
                _ => continue,
            }
        }

        let mut preferences = Preferences::from_stored(
            subtitle_languages,
            audio_languages,
            subtitle_color,
            subtitle_scale,
            stream_buffer,
            torrent_cache,
            up_next_playback,
            autoplay,
            arm_enabled,
            show_addon_text,
            show_cast,
            show_more_like_this,
            featured_catalog,
            metadata_source,
        );
        preferences.set_metadata_source_changed_at(metadata_source_changed_at);
        preferences.set_addon_sync(addon_sync);
        preferences.set_mode(mode);
        Ok(preferences)
    }

    fn write_preferences(&self, preferences: &Preferences) -> Result<(), StoreError> {
        let mut connection = self.locked()?;
        let transaction = connection.transaction().map_err(StoreError::write)?;
        let take = Take {
            device: true,
            profile: Some(self.profile),
        };
        put_preferences(&transaction, take, preferences)?;
        transaction.commit().map_err(StoreError::write)
    }

    fn read_addons(&self) -> Result<Vec<Addon>, StoreError> {
        let connection = self.locked()?;
        let mut statement = connection
            .prepare(
                "SELECT url, manifest, enabled FROM profile_addons
                 WHERE profile = ?1 ORDER BY position, rowid",
            )
            .map_err(StoreError::read)?;
        let rows = statement
            .query_map(params![self.profile.as_str()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(StoreError::read)?;

        let mut addons = Vec::new();
        for row in rows {
            let (url, manifest, enabled) = row.map_err(StoreError::read)?;
            // Nothing stored here is named in the message: an Addon's manifest URL
            // can carry its credentials, and a read failure ends up in a log or in
            // an error a client sees.
            let url = ManifestUrl::parse(&url).map_err(|_| StoreError::Read {
                detail: "a stored Addon is at a URL that is not one".to_owned(),
            })?;
            // The Host's own reading of what the Addon served. Reading it back
            // judges the Addon id and nothing else: see `Manifest`.
            let manifest: Manifest =
                serde_json::from_str(&manifest).map_err(|error| StoreError::Read {
                    detail: format!("a stored Addon's manifest is unusable: {error}"),
                })?;
            addons.push(Addon::new(url, manifest).with_enabled(enabled != 0));
        }

        Ok(addons)
    }

    fn write_addons(&self, addons: &[Addon]) -> Result<(), StoreError> {
        let mut connection = self.locked()?;
        let transaction = connection.transaction().map_err(StoreError::write)?;
        put_addons(&transaction, &self.profile, addons)?;
        transaction.commit().map_err(StoreError::write)
    }

    fn replace_owner_data(&self, replacement: &Replacement) -> Result<(), StoreError> {
        let mut connection = self.locked()?;
        let transaction = connection.transaction().map_err(StoreError::write)?;
        if let Some(preferences) = &replacement.device {
            let device = Take {
                device: true,
                profile: None,
            };
            put_preferences(&transaction, device, preferences)?;
        }
        for profile in &replacement.cleared {
            for table in PROFILE_TABLES {
                transaction
                    .execute(
                        &format!("DELETE FROM {table} WHERE profile = ?1"),
                        params![profile.as_str()],
                    )
                    .map_err(StoreError::write)?;
            }
        }
        for data in &replacement.profiles {
            let take = Take {
                device: false,
                profile: Some(data.profile),
            };
            put_preferences(&transaction, take, &data.preferences)?;
            put_addons(&transaction, &data.profile, &data.addons)?;
            transaction
                .execute(
                    "DELETE FROM profile_addon_sync WHERE profile = ?1",
                    params![data.profile.as_str()],
                )
                .map_err(StoreError::write)?;
            for progress in &data.watch {
                upsert_watch_progress(&transaction, &data.profile, progress)?;
            }
        }
        for link in &replacement.title_links {
            transaction
                .execute(
                    "INSERT INTO title_links (type, source_id, tmdb_id, tmdb_season)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(type, source_id) DO NOTHING",
                    params![link.r#type, link.source_id, link.tmdb_id, link.tmdb_season],
                )
                .map_err(StoreError::write)?;
        }
        if let Some(record) = &replacement.record {
            put_record(&transaction, record)?;
        }
        transaction.commit().map_err(StoreError::write)
    }

    fn read_watch_progress(&self) -> Result<Vec<WatchProgress>, StoreError> {
        let read = read_watch(&*self.locked()?, Some(&self.profile))?;
        Ok(read.into_iter().map(|(_, entry)| entry).collect())
    }

    fn write_watch_progress(&self, progress: &WatchProgress) -> Result<(), StoreError> {
        let mut connection = self.locked()?;
        let transaction = connection.transaction().map_err(StoreError::write)?;
        upsert_watch_progress(&transaction, &self.profile, progress)?;
        transaction.commit().map_err(StoreError::write)
    }

    fn replace_watch_progress(
        &self,
        remove: &[VideoRef],
        write: &[WatchProgress],
    ) -> Result<(), StoreError> {
        if remove.is_empty() && write.is_empty() {
            return Ok(());
        }
        let mut connection = self.locked()?;
        let transaction = connection.transaction().map_err(StoreError::write)?;
        for video in remove {
            transaction
                .execute(
                    "DELETE FROM profile_watch
                     WHERE video_id = ?1 AND video_type = ?2 AND profile = ?3",
                    params![video.id, video.r#type, self.profile.as_str()],
                )
                .map_err(StoreError::write)?;
        }
        for progress in write {
            upsert_watch_progress(&transaction, &self.profile, progress)?;
        }
        transaction.commit().map_err(StoreError::write)
    }

    fn read_titles(&self) -> Result<Vec<CachedTitle>, StoreError> {
        let connection = self.locked()?;
        let mut statement = connection
            .prepare(
                "SELECT key, title, source, status, read_at, next_season, next_episode
                 FROM titles ORDER BY read_at, key",
            )
            .map_err(StoreError::read)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<u32>>(5)?,
                    row.get::<_, Option<u32>>(6)?,
                ))
            })
            .map_err(StoreError::read)?;

        let mut titles = Vec::new();
        for row in rows {
            // Nothing here is named in the message: a Title's id is the owner's
            // browsing, and a read failure ends up in a log or a client's error.
            let (key, title, source, status, read_at, next_season, next_episode) =
                row.map_err(StoreError::read)?;

            let key: TitleKey = serde_json::from_str(&key).map_err(|error| StoreError::Read {
                detail: format!("a kept Title's key is unusable: {error}"),
            })?;
            let title: Title = serde_json::from_str(&title).map_err(|error| StoreError::Read {
                detail: format!("a kept Title is unusable: {error}"),
            })?;
            if title.key != key {
                return Err(StoreError::Read {
                    detail: "a kept Title's key and title disagree".to_owned(),
                });
            }
            let source = TitleSource::parse(&source).ok_or_else(|| StoreError::Read {
                detail: "a kept Title's source is unusable".to_owned(),
            })?;
            let status = status
                .as_deref()
                .map(|status| {
                    SeriesStatus::from_stored(status).ok_or_else(|| StoreError::Read {
                        detail: "a kept Title's series status is unusable".to_owned(),
                    })
                })
                .transpose()?;
            let next_episode = match (next_season, next_episode) {
                (Some(season), Some(episode)) => Some(NextEpisode { season, episode }),
                (None, None) => None,
                _ => {
                    return Err(StoreError::Read {
                        detail: "a kept Title's next episode is incomplete".to_owned(),
                    })
                }
            };

            titles.push(CachedTitle {
                title,
                read_at,
                source,
                status,
                next_episode,
            });
        }

        Ok(titles)
    }

    fn write_title(&self, cached: &CachedTitle) -> Result<(), StoreError> {
        let connection = self.locked()?;
        let key = serde_json::to_string(&cached.title.key).map_err(StoreError::write)?;
        let title = serde_json::to_string(&cached.title).map_err(StoreError::write)?;
        let next_season = cached.next_episode.map(|next| next.season);
        let next_episode = cached.next_episode.map(|next| next.episode);

        connection
            .execute(
                "INSERT INTO titles (key, title, source, status, read_at, next_season, next_episode)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(key) DO UPDATE SET
                     title        = excluded.title,
                     source       = excluded.source,
                     status       = excluded.status,
                     read_at      = excluded.read_at,
                     next_season  = excluded.next_season,
                     next_episode = excluded.next_episode",
                params![
                    key,
                    title,
                    cached.source.as_str(),
                    cached.status.map(SeriesStatus::as_str),
                    cached.read_at,
                    next_season,
                    next_episode,
                ],
            )
            .map_err(StoreError::write)?;

        Ok(())
    }

    fn remove_title(&self, key: &TitleKey) -> Result<(), StoreError> {
        let connection = self.locked()?;
        let key = serde_json::to_string(key).map_err(StoreError::write)?;

        connection
            .execute("DELETE FROM titles WHERE key = ?1", params![key])
            .map_err(StoreError::write)?;

        Ok(())
    }

    fn read_title_links(&self) -> Result<Vec<TitleLink>, StoreError> {
        let connection = self.locked()?;
        let mut statement = connection
            .prepare("SELECT type, source_id, tmdb_id, tmdb_season FROM title_links ORDER BY type, source_id")
            .map_err(StoreError::read)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                ))
            })
            .map_err(StoreError::read)?;

        let mut links = Vec::new();
        for row in rows {
            let (r#type, source_id, tmdb_id, tmdb_season) = row.map_err(StoreError::read)?;
            let tmdb_id = u32::try_from(tmdb_id).map_err(|_| StoreError::Read {
                detail: "a stored title link holds an unusable TMDB id".to_owned(),
            })?;
            let tmdb_season = tmdb_season
                .map(|season| {
                    u32::try_from(season).map_err(|_| StoreError::Read {
                        detail: "a stored title link holds an unusable TMDB season".to_owned(),
                    })
                })
                .transpose()?;
            links.push(TitleLink {
                r#type,
                source_id,
                tmdb_id,
                tmdb_season,
            });
        }

        Ok(links)
    }

    fn write_title_link(&self, link: &TitleLink) -> Result<(), StoreError> {
        let connection = self.locked()?;
        connection
            .execute(
                "INSERT INTO title_links (type, source_id, tmdb_id, tmdb_season)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(type, source_id) DO UPDATE SET
                     tmdb_id     = excluded.tmdb_id,
                     tmdb_season = excluded.tmdb_season",
                params![link.r#type, link.source_id, link.tmdb_id, link.tmdb_season],
            )
            .map_err(StoreError::write)?;

        Ok(())
    }

    fn read_arm_misses(&self) -> Result<Vec<ArmMiss>, StoreError> {
        let connection = self.locked()?;
        let mut statement = connection
            .prepare("SELECT type, source_id, missed_at FROM arm_misses ORDER BY type, source_id")
            .map_err(StoreError::read)?;
        let rows = statement
            .query_map([], |row| {
                Ok(ArmMiss {
                    r#type: row.get::<_, String>(0)?,
                    source_id: row.get::<_, String>(1)?,
                    missed_at: row.get::<_, i64>(2)?,
                })
            })
            .map_err(StoreError::read)?;

        let mut misses = Vec::new();
        for row in rows {
            misses.push(row.map_err(StoreError::read)?);
        }
        Ok(misses)
    }

    fn write_arm_miss(&self, miss: &ArmMiss) -> Result<(), StoreError> {
        let connection = self.locked()?;
        connection
            .execute(
                "INSERT INTO arm_misses (type, source_id, missed_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(type, source_id) DO UPDATE SET
                     missed_at = excluded.missed_at",
                params![miss.r#type, miss.source_id, miss.missed_at],
            )
            .map_err(StoreError::write)?;
        Ok(())
    }

    fn remove_arm_miss(&self, r#type: &str, source_id: &str) -> Result<(), StoreError> {
        let connection = self.locked()?;
        connection
            .execute(
                "DELETE FROM arm_misses WHERE type = ?1 AND source_id = ?2",
                params![r#type, source_id],
            )
            .map_err(StoreError::write)?;
        Ok(())
    }

    fn read_devices(&self) -> Result<Vec<Device>, StoreError> {
        let connection = self.locked()?;
        // Read in `rowid` order, which is the order the devices paired: the list
        // a Snapshot carries, and nothing a query has to sort.
        let mut statement = connection
            .prepare(
                "SELECT id, name, token_digest, paired_at, last_connected_at \
                 FROM devices ORDER BY rowid",
            )
            .map_err(StoreError::read)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                ))
            })
            .map_err(StoreError::read)?;

        let mut devices = Vec::new();
        for row in rows {
            // Nothing here is named in the message: a device's name is the
            // owner's, and a read failure ends up in a log or in an error a
            // client sees.
            let (id, name, digest, paired_at, last_connected_at) = row.map_err(StoreError::read)?;

            let id = DeviceId::parse(&id).map_err(|_| StoreError::Read {
                detail: "a stored device names no device id".to_owned(),
            })?;
            let name = DeviceName::parse(&name).map_err(|_| StoreError::Read {
                detail: "a stored device has a name this Host would not have taken".to_owned(),
            })?;
            // What is stored is the digest of a token, never the token: a row
            // that somehow drifted is not a device that can be matched, and is
            // reported rather than paired.
            let digest = TokenDigest::parse(&digest).map_err(|_| StoreError::Read {
                detail: "a stored device's token digest is unusable".to_owned(),
            })?;

            devices.push(
                Device::read(id, name, digest, paired_at).with_last_connected(last_connected_at),
            );
        }

        Ok(devices)
    }

    fn write_device(&self, device: &Device) -> Result<(), StoreError> {
        let connection = self.locked()?;

        connection
            .execute(
                "INSERT INTO devices (id, name, token_digest, paired_at, last_connected_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                     name         = excluded.name,
                     token_digest = excluded.token_digest,
                     paired_at    = excluded.paired_at,
                     last_connected_at = excluded.last_connected_at",
                params![
                    device.id().as_str(),
                    device.name().as_str(),
                    device.digest().as_str(),
                    device.paired_at(),
                    device.last_connected_at(),
                ],
            )
            .map_err(StoreError::write)?;

        Ok(())
    }

    fn remove_device(&self, id: &DeviceId) -> Result<(), StoreError> {
        let connection = self.locked()?;

        connection
            .execute("DELETE FROM devices WHERE id = ?1", params![id.as_str()])
            .map_err(StoreError::write)?;

        Ok(())
    }

    fn read_synced_addons(&self) -> Result<Option<SyncedList>, StoreError> {
        let connection = self.locked()?;
        let row = connection
            .query_row(
                "SELECT account, list FROM profile_addon_sync WHERE profile = ?1",
                params![self.profile.as_str()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(StoreError::read)?;
        // What serde says of a bad row is dropped: it quotes the address.
        row.map(|(account, list)| {
            let list = serde_json::from_str(&list).map_err(|_| StoreError::Read {
                detail: "the stored Addon sync list is unusable".to_owned(),
            })?;
            Ok(SyncedList { account, list })
        })
        .transpose()
    }

    fn write_synced_addons(&self, synced: Option<&SyncedList>) -> Result<(), StoreError> {
        let connection = self.locked()?;
        let written = match synced {
            Some(synced) => {
                let list = serde_json::to_string(&synced.list).map_err(StoreError::write)?;
                connection.execute(
                    "INSERT INTO profile_addon_sync (account, list, profile) VALUES (?1, ?2, ?3)
                     ON CONFLICT(profile)
                     DO UPDATE SET account = excluded.account, list = excluded.list",
                    params![synced.account, list, self.profile.as_str()],
                )
            }
            None => connection.execute(
                "DELETE FROM profile_addon_sync WHERE profile = ?1",
                params![self.profile.as_str()],
            ),
        };
        written.map(|_| ()).map_err(StoreError::write)
    }
}
