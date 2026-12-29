//! The schema, and the only code that changes it.
//!
//! Migrations are forward-only steps, each one a version and the SQL that takes
//! the database to it. A database records how far it has come in `PRAGMA
//! user_version`, so opening an existing database applies exactly what it is
//! missing and nothing twice.

use host_core::StoreError;
use rusqlite::Connection;

/// One forward step of the schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Migration {
    /// Strictly increasing across the list; lands in `PRAGMA user_version` once applied.
    pub version: u32,
    pub sql: &'static str,
}

/// Every step the Host's schema has taken.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: "CREATE TABLE preferences (
                 key   TEXT PRIMARY KEY NOT NULL,
                 value TEXT NOT NULL
             );",
    },
    Migration {
        // An Addon is an id, where its manifest lives, and the manifest itself,
        // in the order they were configured. The manifest URL is a column of its
        // own because it is the Addon's address; the manifest is a document,
        // because nothing here queries inside one (ADR-0009).
        version: 2,
        sql: "CREATE TABLE addons (
                 id       TEXT PRIMARY KEY NOT NULL,
                 position INTEGER NOT NULL,
                 url      TEXT NOT NULL,
                 manifest TEXT NOT NULL
             );",
    },
    Migration {
        // Watch progress, one row per Video (#29). The Video is keyed by the id
        // it is indexed by, and the Title it belongs to is carried beside it as
        // the card the library draws — the Addon that supplied it included,
        // which is the first one asked for the Title when it is opened. `updated_at`
        // is milliseconds since the epoch: it orders the library, and it is what
        // a later merge resolves two writes by. `position` and `duration` are
        // deliberately nullable — a Stream that has only just opened has neither.
        version: 3,
        sql: "CREATE TABLE watch_progress (
                 video_id     TEXT PRIMARY KEY NOT NULL,
                 video_type   TEXT NOT NULL,
                 title_addon  TEXT NOT NULL,
                 title_id     TEXT NOT NULL,
                 title_type   TEXT NOT NULL,
                 title_name   TEXT NOT NULL,
                 title_poster TEXT,
                 position     REAL,
                 duration     REAL,
                 watched      INTEGER NOT NULL,
                 updated_at   INTEGER NOT NULL
             );",
    },
    Migration {
        // The devices the Host has paired (#31). What is kept is the *digest* of
        // a device's token rather than the token: a copy of this database is then
        // a list of what paired, not a list of live keys, and the token itself
        // was handed to the device once and is compared, never stored. A device
        // is revoked by dropping its row, so there is no `revoked` flag to keep
        // honest. Rows read back in `rowid` order, which is the order they
        // paired.
        version: 4,
        sql: "CREATE TABLE devices (
                 id           TEXT PRIMARY KEY NOT NULL,
                 name         TEXT NOT NULL,
                 token_digest TEXT NOT NULL,
                 paired_at    INTEGER NOT NULL
             );",
    },
    Migration {
        // The Continue watching card's backdrop (#62, #73): the row draws 16:9
        // art, and the poster the card already carried is portrait. It sits
        // beside that poster, which is what a client falls back to, and is null
        // for every entry written before this column existed.
        version: 5,
        sql: "ALTER TABLE watch_progress ADD COLUMN title_background TEXT;",
    },
    Migration {
        // A Watch progress entry's Title may have no Addon behind it at all:
        // a **Discovered Title** is one TMDB named before any Addon did, and
        // there is no Addon whose removal could be judged against it (ADR-0020).
        // SQLite cannot drop a `NOT NULL` in place, so the table is rebuilt and
        // the rows copied across — the backdrop column the step before this one
        // added included. A row written before this step has an Addon and keeps
        // it.
        version: 6,
        sql: "ALTER TABLE watch_progress RENAME TO watch_progress_v5;
              CREATE TABLE watch_progress (
                  video_id         TEXT PRIMARY KEY NOT NULL,
                  video_type       TEXT NOT NULL,
                  title_addon      TEXT,
                  title_id         TEXT NOT NULL,
                  title_type       TEXT NOT NULL,
                  title_name       TEXT NOT NULL,
                  title_poster     TEXT,
                  title_background TEXT,
                  position         REAL,
                  duration         REAL,
                  watched          INTEGER NOT NULL,
                  updated_at       INTEGER NOT NULL
              );
              INSERT INTO watch_progress
                  (video_id, video_type, title_addon, title_id, title_type, title_name,
                   title_poster, title_background, position, duration, watched, updated_at)
                  SELECT video_id, video_type, title_addon, title_id, title_type, title_name,
                         title_poster, title_background, position, duration, watched, updated_at
                  FROM watch_progress_v5;
              DROP TABLE watch_progress_v5;",
    },
    Migration {
        // The Titles the Host has read (ADR-0038): the Title itself as it was
        // answered — its metadata, Videos and key — with the moment it was
        // read, where the copy came from, and what TMDB said about a series'
        // run. `key` is the Title's identity written as JSON, because a Title
        // is keyed by a TMDB id or by an Addon's pair and SQL should not learn
        // a second spelling of it. `title` is a document for the same reason an
        // Addon's manifest is: nothing here queries inside one.
        version: 7,
        sql: "CREATE TABLE titles (
                 key      TEXT PRIMARY KEY NOT NULL,
                 title    TEXT NOT NULL,
                 source   TEXT NOT NULL,
                 status   TEXT,
                 read_at  INTEGER NOT NULL
             );
             CREATE INDEX titles_read_at ON titles (read_at);",
    },
    Migration {
        // The episode TMDB said comes next when a Title was read (#277): the
        // hint the caught-up rule reads to know which season is worth reading
        // again. Nullable because a film and a series with nothing announced
        // have none, and the list of Videos stays the truth either way
        // (ADR-0038 §5).
        version: 8,
        sql: "ALTER TABLE titles ADD COLUMN next_season INTEGER;
              ALTER TABLE titles ADD COLUMN next_episode INTEGER;",
    },
    Migration {
        // The Stream a Video was played from, for Playing its Title's Up next
        // (#276): the Addon that answered the `stream` request and the
        // `bingeGroup` it grouped the release by. Playing Up next continues
        // that Addon and release rather than picking an unrelated candidate
        // (ADR-0012, ADR-0014). Both are null for a row written before this
        // step and for a position merged from the Stremio account, neither of
        // which saw a Stream; Playing such an Up next refuses for the picker.
        version: 9,
        sql: "ALTER TABLE watch_progress ADD COLUMN stream_addon TEXT;
              ALTER TABLE watch_progress ADD COLUMN binge_group TEXT;",
    },
    Migration {
        // The Subtitle languages (ADR-0041, #323): the single `subtitle_language`
        // row becomes a one-entry JSON array under `subtitle_languages`, and the
        // old key is dropped, so nothing the owner set is lost. With no row there
        // is nothing to carry: an absent list reads as empty. The Audio languages
        // have no old key, and no row of their own until one is set.
        version: 10,
        sql: "INSERT INTO preferences (key, value)
                  SELECT 'subtitle_languages', json_array(value)
                  FROM preferences WHERE key = 'subtitle_language';
              DELETE FROM preferences WHERE key = 'subtitle_language';",
    },
    Migration {
        // The Title's wordmark logo for Continue watching Wide cards and the
        // Opening surface (ADR-0044 §7). Sits beside `title_poster` and
        // `title_background`, and is null for every entry written before this
        // column existed.
        version: 11,
        sql: "ALTER TABLE watch_progress ADD COLUMN title_logo TEXT;",
    },
    Migration {
        // Whether an Addon is enabled or switched off by the owner without
        // removing it (ADR-0044 §2, #355): every Addon configured before this
        // step upgrades as enabled (`1`).
        version: 12,
        sql: "ALTER TABLE addons ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1;",
    },
    Migration {
        // Kept links from outside ids (`tt...`, and later season-scoped anime
        // ids in #417) to TMDB records (ADR-0048). Indexed by `(type, tmdb_id)`
        // for reverse lookup (Stream spelling, Snapshot aliases, sync in #416).
        version: 13,
        sql: "CREATE TABLE title_links (
                 type        TEXT NOT NULL,
                 source_id   TEXT NOT NULL,
                 tmdb_id     INTEGER NOT NULL,
                 tmdb_season INTEGER,
                 PRIMARY KEY (type, source_id)
             );
             CREATE INDEX title_links_tmdb ON title_links (type, tmdb_id);",
    },
    Migration {
        // Confirmed ARM misses (ADR-0049, #417), kept with the timestamp they
        // were recorded at so unmapped anime ids are not re-asked within the
        // TTL. Outages are never stored here.
        version: 14,
        sql: "CREATE TABLE arm_misses (
                 type      TEXT NOT NULL,
                 source_id TEXT NOT NULL,
                 missed_at INTEGER NOT NULL,
                 PRIMARY KEY (type, source_id)
             );",
    },
    Migration {
        // A Title removed from Continue watching stays removed across restarts
        // (ADR-0051): nothing written before this step was removed (`0`).
        version: 15,
        sql: "ALTER TABLE watch_progress ADD COLUMN dismissed INTEGER NOT NULL DEFAULT 0;",
    },
    Migration {
        // When the Host last accepted a connection as this Device (#459), in the
        // form `paired_at` takes. A Device paired before has none until it
        // connects.
        version: 16,
        sql: "ALTER TABLE devices ADD COLUMN last_connected_at INTEGER;",
    },
    Migration {
        // The Addon list as of the last sync with the account (ADR-0060 §3),
        // one JSON document in one row: no row is "never synced", which an
        // empty list is not. A table of its own, which an older Host reads past.
        version: 17,
        sql: "CREATE TABLE addon_sync (
                 id   INTEGER PRIMARY KEY CHECK (id = 0),
                 account TEXT NOT NULL,
                 list TEXT NOT NULL
             );",
    },
    Migration {
        // One set of data per Account profile (ADR-0063): what there is goes to
        // the local profile, and the device keeps its own preferences. Every
        // table a v17 build reads before it starts gets a new name, so that it
        // fails there instead of mixing profiles.
        version: 18,
        sql: "CREATE TABLE device_preferences (
                  key   TEXT PRIMARY KEY NOT NULL,
                  value TEXT NOT NULL
              );
              CREATE TABLE profile_preferences (
                  profile TEXT NOT NULL,
                  key     TEXT NOT NULL,
                  value   TEXT NOT NULL,
                  PRIMARY KEY (profile, key)
              );
              INSERT INTO profile_preferences (profile, key, value)
                  SELECT 'local', key, value FROM preferences
                  WHERE key IN ('subtitle_languages', 'audio_languages', 'subtitle_color',
                                'subtitle_scale', 'up_next_playback', 'autoplay',
                                'show_addon_text', 'show_cast', 'show_more_like_this',
                                'featured_catalog', 'addon_sync');
              INSERT INTO device_preferences (key, value)
                  SELECT key, value FROM preferences
                  WHERE key NOT IN (SELECT key FROM profile_preferences);
              DROP TABLE preferences;

              CREATE TABLE profile_addons (
                  profile  TEXT NOT NULL,
                  id       TEXT NOT NULL,
                  position INTEGER NOT NULL,
                  url      TEXT NOT NULL,
                  manifest TEXT NOT NULL,
                  enabled  INTEGER NOT NULL DEFAULT 1,
                  PRIMARY KEY (profile, id)
              );
              INSERT INTO profile_addons (profile, id, position, url, manifest, enabled)
                  SELECT 'local', id, position, url, manifest, enabled
                  FROM addons ORDER BY rowid;
              DROP TABLE addons;

              CREATE TABLE profile_watch (
                  profile          TEXT NOT NULL,
                  video_id         TEXT NOT NULL,
                  video_type       TEXT NOT NULL,
                  title_addon      TEXT,
                  title_id         TEXT NOT NULL,
                  title_type       TEXT NOT NULL,
                  title_name       TEXT NOT NULL,
                  title_poster     TEXT,
                  title_background TEXT,
                  position         REAL,
                  duration         REAL,
                  watched          INTEGER NOT NULL,
                  updated_at       INTEGER NOT NULL,
                  title_logo       TEXT,
                  stream_addon     TEXT,
                  binge_group      TEXT,
                  dismissed        INTEGER NOT NULL DEFAULT 0,
                  PRIMARY KEY (profile, video_id)
              );
              INSERT INTO profile_watch
                  (profile, video_id, video_type, title_addon, title_id, title_type, title_name,
                   title_poster, title_background, position, duration, watched, updated_at,
                   title_logo, stream_addon, binge_group, dismissed)
                  SELECT 'local', video_id, video_type, title_addon, title_id, title_type,
                         title_name, title_poster, title_background, position, duration, watched,
                         updated_at, title_logo, stream_addon, binge_group, dismissed
                  FROM watch_progress ORDER BY rowid;
              DROP TABLE watch_progress;

              CREATE TABLE profile_addon_sync (
                  profile TEXT PRIMARY KEY NOT NULL,
                  account TEXT NOT NULL,
                  list    TEXT NOT NULL
              );
              INSERT INTO profile_addon_sync (profile, account, list)
                  SELECT 'local', account, list FROM addon_sync;
              DROP TABLE addon_sync;

              CREATE TABLE profile_record (
                  id     INTEGER PRIMARY KEY CHECK (id = 0),
                  record TEXT NOT NULL
              );",
    },
];

/// The version a database is at once every migration in `migrations` has run.
pub fn latest_version(migrations: &[Migration]) -> u32 {
    migrations
        .iter()
        .map(|migration| migration.version)
        .max()
        .unwrap_or(0)
}

/// The version a database is at now.
pub fn schema_version(connection: &Connection) -> Result<u32, StoreError> {
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(StoreError::read)?;
    Ok(u32::try_from(version).unwrap_or(0))
}

/// Bring the database up to the newest version in `migrations`, applying only the
/// steps it has not taken — each in its own transaction, so a failed migration
/// leaves the version where it was rather than half-applied.
pub fn migrate(connection: &mut Connection, migrations: &[Migration]) -> Result<u32, StoreError> {
    let mut version = schema_version(connection)?;
    let mut previous = 0;

    for migration in migrations {
        if migration.version <= previous {
            return Err(StoreError::Prepare {
                detail: format!(
                    "migration {} is not newer than the migration before it ({})",
                    migration.version, previous
                ),
            });
        }
        previous = migration.version;

        if migration.version <= version {
            continue;
        }

        let transaction = connection.transaction().map_err(StoreError::prepare)?;
        transaction
            .execute_batch(migration.sql)
            .map_err(StoreError::prepare)?;
        transaction
            .pragma_update(None, "user_version", migration.version)
            .map_err(StoreError::prepare)?;
        transaction.commit().map_err(StoreError::prepare)?;
        version = migration.version;
    }

    Ok(version)
}
