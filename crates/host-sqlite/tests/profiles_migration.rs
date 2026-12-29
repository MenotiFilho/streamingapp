//! The step to one set of data per Account profile (v17 to v18, ADR-0063). It
//! moves what the owner has and no older build can take it back, so every column
//! of a real v17 database is compared before and after.

use std::path::{Path, PathBuf};

use host_core::{Manifest, Store};
use host_sqlite::{migrate, schema_version, Migration, SqliteStore, MIGRATIONS};
use rusqlite::types::Value;
use rusqlite::Connection;

/// The three reads a v17 build makes before it starts, as it spells them.
const V17_WATCH: &str =
    "SELECT video_type, video_id, title_addon, title_id, title_type, title_name,
                        title_poster, title_background, title_logo, position, duration, watched,
                        updated_at, stream_addon, binge_group, dismissed
                 FROM watch_progress ORDER BY updated_at DESC";
const V17_PREFERENCES: &str = "SELECT key, value FROM preferences";
const V17_ADDONS: &str = "SELECT url, manifest, enabled FROM addons ORDER BY position";

/// The preference keys that are a profile's; every other row is the device's.
const PROFILE_KEYS: &str = "'subtitle_languages','audio_languages','subtitle_color',\
    'subtitle_scale','up_next_playback','autoplay','show_addon_text','show_cast',\
    'show_more_like_this','featured_catalog','addon_sync'";

fn v17() -> &'static [Migration] {
    &MIGRATIONS[..17]
}

/// An empty database as a v17 build leaves it, built by its own migrations.
fn v17_database() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().expect("a temporary directory is available");
    let path = directory.path().join("host.sqlite3");
    let mut connection = Connection::open(&path).expect("the database opens");
    assert_eq!(migrate(&mut connection, v17()), Ok(17));
    (directory, path)
}

fn manifest(id: &str) -> String {
    let parsed = Manifest::parse(&format!(
        r#"{{"id":{id:?},"name":"Example","version":"1.0.0","resources":["catalog"],
            "types":["movie"],"catalogs":[{{"type":"movie","id":"top","name":"Top"}}]}}"#
    ))
    .expect("the fixture manifest parses");
    serde_json::to_string(&parsed).expect("a manifest is a document")
}

/// Rows in every table: full ones, ones with every nullable column NULL, and
/// ones written without the columns that have defaults.
fn seed(path: &Path) {
    let connection = Connection::open(path).expect("the database opens");
    for (key, value) in [
        ("subtitle_languages", r#"["pt-BR","en"]"#),
        ("audio_languages", r#"["en"]"#),
        ("subtitle_color", "#FFFF00"),
        ("subtitle_scale", "1.25"),
        ("stream_buffer", r#"{"seconds":600,"megabytes":1024}"#),
        ("torrent_cache", "8000"),
        ("up_next_playback", "picker"),
        ("autoplay", "false"),
        ("arm_enabled", "false"),
        ("show_addon_text", "true"),
        ("show_cast", "false"),
        ("show_more_like_this", "false"),
        ("addon_sync", "true"),
        ("mode", "receiver"),
        (
            "featured_catalog",
            r#"{"addon":"org.example.first","catalog":{"type":"movie","id":"top"}}"#,
        ),
        ("metadata_source", "org.example.first"),
        ("metadata_source_changed_at", "1700000000000"),
        ("a_key_nobody_knows", "kept"),
    ] {
        connection
            .execute(
                "INSERT INTO preferences (key, value) VALUES (?1, ?2)",
                [key, value],
            )
            .expect("a preference row");
    }
    // Written in an order that is not the configured one, the second without
    // `enabled`.
    connection
        .execute(
            "INSERT INTO addons (id, position, url, manifest, enabled)
             VALUES ('org.example.second', 1, 'https://second.example.org/manifest.json', ?1, 0)",
            [manifest("org.example.second")],
        )
        .expect("an Addon row");
    connection
        .execute(
            "INSERT INTO addons (id, position, url, manifest)
             VALUES ('org.example.first', 0, 'https://first.example.org/manifest.json', ?1)",
            [manifest("org.example.first")],
        )
        .expect("an Addon row");
    connection
        .execute_batch(
            r#"INSERT INTO watch_progress VALUES
                 ('tt0000001', 'movie', 'org.example.first', 'tt0000001', 'movie', 'Invented One',
                  'https://img.example.org/p.jpg', 'https://img.example.org/b.jpg', 12.5, 100.0,
                  0, 2000, 'https://img.example.org/l.png', 'org.example.second', 'group-a', 1);
               INSERT INTO watch_progress
                   (video_id, video_type, title_id, title_type, title_name, watched, updated_at)
                 VALUES ('tt0000002:1:2', 'series', 'tt0000002', 'series', 'Invented Two', 1, 1000);
               INSERT INTO addon_sync VALUES
                 (0, 'account-one',
                  '[{"id":"org.example.first","url":"https://first.example.org/manifest.json"}]');
               INSERT INTO devices (id, name, token_digest, paired_at)
                 VALUES ('d1', 'Invented phone', 'digest', 5);
               INSERT INTO titles (key, title, source, read_at) VALUES ('k', 't', 's', 6);
               INSERT INTO title_links VALUES ('movie', 'tt0000001', 1, NULL);
               INSERT INTO arm_misses VALUES ('series', 'kitsu:1', 7);"#,
        )
        .expect("the other tables take rows");
}

/// Every column of every row a query answers, with the column names.
fn rows(connection: &Connection, sql: &str) -> (Vec<String>, Vec<Vec<Value>>) {
    let mut statement = connection.prepare(sql).expect("the query prepares");
    let names: Vec<String> = statement
        .column_names()
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let read = statement
        .query_map([], |row| {
            (0..names.len()).map(|column| row.get(column)).collect()
        })
        .expect("the query runs")
        .collect::<Result<Vec<Vec<Value>>, _>>()
        .expect("every row reads");
    (names, read)
}

/// The whole database: each table's definition and every row in it.
fn dump(path: &Path) -> Vec<(String, String, Vec<Vec<Value>>)> {
    let connection = Connection::open(path).expect("the database opens");
    let (_, tables) = rows(
        &connection,
        "SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name",
    );
    tables
        .into_iter()
        .map(|table| {
            let [Value::Text(name), Value::Text(sql)] = &table[..] else {
                panic!("a table has a name and a definition");
            };
            let read = if sql.starts_with("CREATE TABLE") {
                rows(&connection, &format!("SELECT * FROM {name} ORDER BY rowid")).1
            } else {
                Vec::new()
            };
            (name.clone(), sql.clone(), read)
        })
        .collect()
}

#[test]
fn every_column_of_a_v17_database_is_still_there_under_the_local_profile() {
    let (_directory, path) = v17_database();
    seed(&path);
    let before = Connection::open(&path).expect("the database opens");
    let select = |table: &str, tail: &str| rows(&before, &format!("SELECT * FROM {table} {tail}"));
    let watch = select("watch_progress", "ORDER BY video_id");
    let addons = select("addons", "ORDER BY id");
    let sync = rows(&before, "SELECT account, list FROM addon_sync");
    let profile_preferences = rows(
        &before,
        &format!("SELECT key, value FROM preferences WHERE key IN ({PROFILE_KEYS}) ORDER BY key"),
    );
    let device_preferences = rows(
        &before,
        &format!(
            "SELECT key, value FROM preferences WHERE key NOT IN ({PROFILE_KEYS}) ORDER BY key"
        ),
    );
    let untouched = ["arm_misses", "devices", "title_links", "titles"];
    let kept: Vec<_> = untouched.iter().map(|table| select(table, "")).collect();
    assert_eq!(watch.1.len(), 2);
    assert_eq!(addons.1.len(), 2);
    assert_eq!(profile_preferences.1.len(), 11);
    assert_eq!(device_preferences.1.len(), 7);
    drop(before);

    let store = SqliteStore::open(&path).expect("the store migrates and opens");
    assert_eq!(store.schema_version(), Ok(18));
    drop(store);

    let after = Connection::open(&path).expect("the database opens");
    let same = |table: &str, expected: &(Vec<String>, Vec<Vec<Value>>), order: &str| {
        let sql = format!(
            "SELECT {} FROM {table} WHERE profile = 'local' ORDER BY {order}",
            expected.0.join(", ")
        );
        assert_eq!(&rows(&after, &sql), expected, "{table}");
        let (_, count) = rows(&after, &format!("SELECT * FROM {table}"));
        assert_eq!(count.len(), expected.1.len(), "{table} holds nothing else");
    };
    same("profile_watch", &watch, "video_id");
    same("profile_addons", &addons, "id");
    same("profile_addon_sync", &sync, "account");
    same("profile_preferences", &profile_preferences, "key");
    assert_eq!(
        rows(
            &after,
            "SELECT key, value FROM device_preferences ORDER BY key"
        ),
        device_preferences
    );
    for (table, expected) in untouched.iter().zip(&kept) {
        assert_eq!(&rows(&after, &format!("SELECT * FROM {table}")), expected);
    }
}

#[test]
fn a_migrated_database_reads_back_as_it_was_set_up() {
    let (_directory, path) = v17_database();
    seed(&path);
    let store = SqliteStore::open(&path).expect("the store migrates and opens");

    let preferences = store.read_preferences().expect("preferences");
    assert_eq!(preferences.subtitle_languages().len(), 2);
    assert_eq!(preferences.subtitle_color().as_str(), "#FFFF00");
    assert_eq!(preferences.torrent_cache().megabytes(), 8000);
    assert_eq!(
        preferences.metadata_source_changed_at(),
        Some(1_700_000_000_000)
    );
    assert!(preferences.addon_sync());
    assert!(preferences.featured_catalog().is_some());
    let addons = store.read_addons().expect("Addons");
    assert_eq!(
        addons
            .iter()
            .map(|addon| (addon.id().as_str(), addon.is_enabled()))
            .collect::<Vec<_>>(),
        [("org.example.first", true), ("org.example.second", false)]
    );
    let watch = store.read_watch_progress().expect("Watch progress");
    assert_eq!(watch.len(), 2);
    assert!(watch[0].dismissed && watch[1].watched);
    assert_eq!(watch[1].position, None);
    let synced = store
        .read_synced_addons()
        .expect("merge base")
        .expect("one");
    assert_eq!(
        (synced.account.as_str(), synced.list.len()),
        ("account-one", 1)
    );
}

#[test]
fn an_empty_v17_database_migrates_to_an_empty_local_profile() {
    let (_directory, path) = v17_database();

    let store = SqliteStore::open(&path).expect("the store migrates and opens");

    assert_eq!(store.schema_version(), Ok(18));
    assert_eq!(store.read_preferences(), Ok(host_core::Preferences::new()));
    assert_eq!(store.read_addons(), Ok(Vec::new()));
    assert_eq!(store.read_watch_progress(), Ok(Vec::new()));
    assert_eq!(store.read_synced_addons(), Ok(None));
}

#[test]
fn a_migration_that_fails_part_way_changes_nothing() {
    // A table standing where the last one goes stops the real step after it
    // has moved the others.
    let (_directory, path) = v17_database();
    seed(&path);
    Connection::open(&path)
        .expect("the database opens")
        .execute_batch("CREATE TABLE profile_record (in_the_way TEXT);")
        .expect("an obstacle");
    let before = dump(&path);

    assert!(SqliteStore::open(&path).is_err());

    assert_eq!(dump(&path), before);
    let connection = Connection::open(&path).expect("the database opens");
    assert_eq!(schema_version(&connection), Ok(17));
    connection
        .execute_batch("DROP TABLE profile_record;")
        .expect("the obstacle goes");
    drop(connection);
    let store = SqliteStore::open(&path).expect("it migrates once nothing is in the way");
    assert_eq!(store.read_watch_progress().expect("reads").len(), 2);
}

#[test]
fn a_v17_build_cannot_read_what_it_starts_from() {
    let (_directory, path) = v17_database();
    seed(&path);
    let reads = [V17_WATCH, V17_PREFERENCES, V17_ADDONS];
    let connection = Connection::open(&path).expect("the database opens");
    for read in reads {
        assert!(connection.prepare(read).is_ok(), "v17 reads v17: {read}");
    }
    drop(connection);

    drop(SqliteStore::open(&path).expect("the store migrates and opens"));

    // A v17 build finds nothing left for it to migrate, and then reads.
    let mut connection = Connection::open(&path).expect("the database opens");
    assert_eq!(migrate(&mut connection, v17()), Ok(18));
    for read in reads {
        assert!(connection.prepare(read).is_err(), "v17 still reads: {read}");
    }
}
