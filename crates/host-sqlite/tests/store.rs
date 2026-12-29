//! The SQLite store, as the Host uses it: preferences in, preferences out.

use std::path::{Path, PathBuf};

use host_core::{
    Addon, AddonId, ArmMiss, CatalogRef, FeaturedCatalog, Language, LanguageList, Manifest,
    ManifestUrl, Preferences, ProfileData, ProfileId, Replacement, Store, StoreError, StreamBuffer,
    SubtitleColor, SubtitleScale, Synced, SyncedList, TitleLink, TorrentCache, UpNextPlayback,
};
use host_sqlite::SqliteStore;
use rusqlite::Connection;

fn languages(tags: &[&str]) -> LanguageList {
    LanguageList::parse(tags)
        .unwrap_or_else(|error| panic!("{tags:?} is a language list: {error:?}"))
}

fn tags(list: &LanguageList) -> Vec<&str> {
    list.iter().map(Language::as_str).collect()
}

/// A Featured catalog as the Host would have written it.
fn featured(addon: &str, kind: &str, id: &str) -> FeaturedCatalog {
    FeaturedCatalog {
        addon: AddonId::parse(addon).expect("an Addon id"),
        catalog: CatalogRef::parse(kind, id).expect("a Catalog reference"),
    }
}

/// The preferences a store holding just this marking would hold.
fn featured_preferences(marking: FeaturedCatalog) -> Preferences {
    let mut preferences = Preferences::new();
    preferences.set_featured_catalog(Some(marking));
    preferences
}

/// An Addon as the Host would have parsed it, without needing a fixture file.
fn addon(id: &str, url: &str, version: &str, catalog: &str) -> Addon {
    let manifest = Manifest::parse(&format!(
        r#"{{
            "id": {id:?},
            "name": "Example {id}",
            "version": {version:?},
            "resources": ["catalog", {{ "name": "meta", "types": ["movie"], "idPrefixes": ["tt"] }}],
            "types": ["movie", "series"],
            "catalogs": [{{ "type": "movie", "id": {catalog:?}, "name": "Top" }}]
        }}"#
    ))
    .unwrap_or_else(|error| panic!("the fixture manifest should parse: {error}"));

    Addon::new(
        ManifestUrl::parse(url).unwrap_or_else(|error| panic!("{url} is a URL: {error}")),
        manifest,
    )
}

fn store() -> SqliteStore {
    SqliteStore::open_in_memory().expect("an in-memory store opens")
}

/// A store on a file, for the tests that need to get at the database behind it.
fn store_on_disk() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().expect("a temporary directory is available");
    let path = directory.path().join("host.sqlite3");
    (directory, path)
}

fn stored_rows(path: &Path, key: &str) -> i64 {
    Connection::open(path)
        .expect("the database opens")
        .query_row(
            "SELECT count(*) FROM (SELECT key FROM device_preferences
                                   UNION ALL SELECT key FROM profile_preferences)
             WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .expect("the row count works")
}

#[test]
fn a_preference_that_was_never_written_reads_back_as_no_preference() {
    let store = store();

    assert_eq!(store.read_preferences(), Ok(Preferences::new()));
}

#[test]
fn the_up_next_playback_preference_round_trips_and_defaults_to_direct() {
    // #276: direct until the owner chooses the picker, and a row of the
    // preferences table either way.
    let store = store();
    assert_eq!(
        store
            .read_preferences()
            .expect("the store reads back")
            .up_next_playback(),
        UpNextPlayback::Direct
    );

    let mut written = Preferences::new();
    written.set_up_next_playback(UpNextPlayback::Picker);
    store
        .write_preferences(&written)
        .expect("the store takes the preference");

    assert_eq!(
        store
            .read_preferences()
            .expect("the store reads back")
            .up_next_playback(),
        UpNextPlayback::Picker
    );
}

#[test]
fn the_autoplay_preference_round_trips_and_defaults_to_on() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    assert!(
        store
            .read_preferences()
            .expect("the store reads back")
            .autoplay(),
        "an empty store starts with Autoplay on"
    );

    let mut written = Preferences::new();
    written.set_autoplay(false);
    store
        .write_preferences(&written)
        .expect("the store takes the preference");

    assert_eq!(
        stored_rows(&path, "autoplay"),
        1,
        "autoplay is a row in the preferences table"
    );
    assert!(
        !store
            .read_preferences()
            .expect("the store reads back")
            .autoplay(),
        "turning Autoplay off survives reading back"
    );

    written.set_autoplay(true);
    store
        .write_preferences(&written)
        .expect("the store takes the preference back");
    assert!(store
        .read_preferences()
        .expect("the store reads back")
        .autoplay());
}

#[test]
fn a_stored_autoplay_that_is_not_a_boolean_is_reported_and_not_a_panic() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_preferences(&Preferences::new())
        .expect("the store takes a preference");
    Connection::open(&path)
        .expect("the database opens")
        .execute(
            "UPDATE profile_preferences SET value = 'maybe' WHERE key = 'autoplay'",
            [],
        )
        .expect("the stored autoplay is made unusable");

    let read = store.read_preferences();

    assert!(
        matches!(read, Err(StoreError::Read { .. })),
        "an unusable stored autoplay is a read failure, not a crash: {read:?}"
    );
}

#[test]
fn both_language_lists_round_trip_in_order() {
    let store = store();
    let mut written = Preferences::with_subtitle_languages(languages(&["pt-BR", "en", "fr-CA"]));
    written.set_audio_languages(languages(&["en", "pt-BR"]));

    store
        .write_preferences(&written)
        .expect("the store takes both lists");

    let read = store.read_preferences().expect("preferences read back");
    assert_eq!(tags(read.subtitle_languages()), ["pt-BR", "en", "fr-CA"]);
    assert_eq!(tags(read.audio_languages()), ["en", "pt-BR"]);
    assert_eq!(read, written);
}

#[test]
fn both_language_lists_default_to_empty() {
    let read = store().read_preferences().expect("the store answers");

    assert!(read.subtitle_languages().is_empty());
    assert!(read.audio_languages().is_empty());
}

#[test]
fn a_list_is_stored_as_a_json_array_of_tags_under_its_own_key() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    let mut written = Preferences::with_subtitle_languages(languages(&["pt-BR", "en"]));
    written.set_audio_languages(languages(&["fr"]));
    store
        .write_preferences(&written)
        .expect("the store takes both lists");

    let stored = |key: &str| -> String {
        Connection::open(&path)
            .expect("the database opens")
            .query_row(
                "SELECT value FROM profile_preferences WHERE key = ?1",
                [key],
                |row| row.get(0),
            )
            .expect("the row is there")
    };

    assert_eq!(stored("subtitle_languages"), r#"["pt-BR","en"]"#);
    assert_eq!(stored("audio_languages"), r#"["fr"]"#);
}

#[test]
fn writing_a_preference_again_replaces_the_one_before_it() {
    let store = store();

    store
        .write_preferences(&Preferences::with_subtitle_languages(languages(&["pt-BR"])))
        .expect("the store takes a preference");
    store
        .write_preferences(&Preferences::with_subtitle_languages(languages(&["en"])))
        .expect("the store takes a replacement");
    let replaced = store.read_preferences().expect("preferences read back");
    assert_eq!(tags(replaced.subtitle_languages()), ["en"]);

    store
        .write_preferences(&Preferences::new())
        .expect("the store takes a cleared preference");
    assert_eq!(
        store
            .read_preferences()
            .expect("preferences read back")
            .subtitle_languages(),
        &LanguageList::empty(),
        "clearing the preference leaves nothing behind"
    );
}

#[test]
fn clearing_a_language_list_removes_its_row_rather_than_blanking_it() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_preferences(&Preferences::with_subtitle_languages(languages(&["pt-BR"])))
        .expect("the store takes a preference");

    store
        .write_preferences(&Preferences::new())
        .expect("the store takes a cleared preference");

    assert_eq!(stored_rows(&path, "subtitle_languages"), 0);
    assert_eq!(stored_rows(&path, "audio_languages"), 0);
}

#[test]
fn a_subtitle_appearance_round_trips() {
    let store = store();
    let mut written = Preferences::new();
    written.set_subtitle_color(SubtitleColor::parse("#ffff00").expect("a colour"));
    written.set_subtitle_scale(SubtitleScale::parse(1.25).expect("a size"));

    store
        .write_preferences(&written)
        .expect("the store takes the appearance");

    assert_eq!(store.read_preferences(), Ok(written));
}

#[test]
fn a_subtitle_appearance_that_was_never_written_reads_back_as_white_at_full_size() {
    let store = store();
    let read = store.read_preferences().expect("the store answers");

    assert_eq!(read.subtitle_color().as_str(), "#FFFFFF");
    assert_eq!(read.subtitle_scale().value(), 1.0);
}

#[test]
fn the_appearance_is_written_beside_the_language_in_one_preference_write() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_preferences(&Preferences::with_subtitle_languages(languages(&["pt-BR"])))
        .expect("the store takes a preference");

    assert_eq!(stored_rows(&path, "subtitle_languages"), 1);
    assert_eq!(
        stored_rows(&path, "subtitle_color"),
        1,
        "white is a value the Host holds, not an absent row"
    );
    assert_eq!(
        stored_rows(&path, "subtitle_scale"),
        1,
        "1.0 is a value the Host holds, not an absent row"
    );
}

#[test]
fn a_stored_subtitle_colour_that_is_not_a_colour_is_reported_and_not_a_panic() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_preferences(&Preferences::new())
        .expect("the store takes a preference");
    Connection::open(&path)
        .expect("the database opens")
        .execute(
            "UPDATE profile_preferences SET value = 'red' WHERE key = 'subtitle_color'",
            [],
        )
        .expect("the stored colour is made unusable");

    let read = store.read_preferences();

    assert!(
        matches!(read, Err(StoreError::Read { .. })),
        "an unusable stored colour is a read failure, not a crash: {read:?}"
    );
}

#[test]
fn a_stored_subtitle_size_that_is_not_a_number_is_reported_and_not_a_panic() {
    for unusable in ["nonsense", "9", "NaN"] {
        let (_directory, path) = store_on_disk();
        let store = SqliteStore::open(&path).expect("the store opens");
        store
            .write_preferences(&Preferences::new())
            .expect("the store takes a preference");
        Connection::open(&path)
            .expect("the database opens")
            .execute(
                "UPDATE profile_preferences SET value = ?1 WHERE key = 'subtitle_scale'",
                [unusable],
            )
            .expect("the stored size is made unusable");

        let read = store.read_preferences();

        assert!(
            matches!(read, Err(StoreError::Read { .. })),
            "a stored size of {unusable:?} is a read failure, not a crash: {read:?}"
        );
    }
}

#[test]
fn a_stream_buffer_round_trips() {
    let store = store();
    let mut written = Preferences::new();
    written.set_stream_buffer(StreamBuffer::parse(600, 1024).expect("a buffer"));

    store
        .write_preferences(&written)
        .expect("the store takes the buffer");

    assert_eq!(store.read_preferences(), Ok(written));
}

#[test]
fn a_stream_buffer_that_was_never_written_reads_back_as_the_default() {
    let store = store();
    let read = store.read_preferences().expect("the store answers");

    assert_eq!(read.stream_buffer().seconds(), 300);
    assert_eq!(read.stream_buffer().megabytes(), 512);
}

#[test]
fn a_torrent_cache_round_trips() {
    let store = store();
    let mut written = Preferences::new();
    written.set_torrent_cache(TorrentCache::parse(8000).expect("a cache"));

    store
        .write_preferences(&written)
        .expect("the store takes the cache");

    assert_eq!(store.read_preferences(), Ok(written));
}

#[test]
fn a_torrent_cache_that_was_never_written_reads_back_as_two_gigabytes() {
    let store = store();
    let read = store.read_preferences().expect("the store answers");

    assert_eq!(read.torrent_cache().megabytes(), 2000);
}

#[test]
fn a_store_that_holds_no_torrent_cache_row_reads_the_default_beside_other_rows() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_preferences(&Preferences::with_subtitle_languages(languages(&["pt-BR"])))
        .expect("the store takes a preference");
    Connection::open(&path)
        .expect("the database opens")
        .execute(
            "DELETE FROM device_preferences WHERE key = 'torrent_cache'",
            [],
        )
        .expect("the row is removed, as in a store written before the preference");

    let read = store.read_preferences().expect("the store answers");

    assert_eq!(read.torrent_cache().megabytes(), 2000);
    assert_eq!(
        read.subtitle_languages().len(),
        1,
        "the rest is read as ever"
    );
}

#[test]
fn a_stored_torrent_cache_that_is_out_of_range_is_reported_and_not_a_panic() {
    for unusable in ["0", "255", "32001", "-1", "2 GB", "nonsense"] {
        let (_directory, path) = store_on_disk();
        let store = SqliteStore::open(&path).expect("the store opens");
        store
            .write_preferences(&Preferences::new())
            .expect("the store takes a preference");
        Connection::open(&path)
            .expect("the database opens")
            .execute(
                "UPDATE device_preferences SET value = ?1 WHERE key = 'torrent_cache'",
                [unusable],
            )
            .expect("the stored cache is made unusable");

        let read = store.read_preferences();

        assert!(
            matches!(read, Err(StoreError::Read { .. })),
            "a stored cache of {unusable:?} is a read failure, not a crash: {read:?}"
        );
    }
}

#[test]
fn the_buffer_is_written_beside_the_language_in_one_preference_write() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_preferences(&Preferences::with_subtitle_languages(languages(&["pt-BR"])))
        .expect("the store takes a preference");

    assert_eq!(
        stored_rows(&path, "stream_buffer"),
        1,
        "the default pair is a value the Host holds, not an absent row"
    );
}

#[test]
fn a_stored_stream_buffer_that_is_out_of_range_is_reported_and_not_a_panic() {
    for unusable in [
        r#"{"seconds":0,"megabytes":512}"#,
        r#"{"seconds":300,"megabytes":4097}"#,
        r#"{"seconds":300}"#,
        "nonsense",
    ] {
        let (_directory, path) = store_on_disk();
        let store = SqliteStore::open(&path).expect("the store opens");
        store
            .write_preferences(&Preferences::new())
            .expect("the store takes a preference");
        Connection::open(&path)
            .expect("the database opens")
            .execute(
                "UPDATE device_preferences SET value = ?1 WHERE key = 'stream_buffer'",
                [unusable],
            )
            .expect("the stored buffer is made unusable");

        let read = store.read_preferences();

        assert!(
            matches!(read, Err(StoreError::Read { .. })),
            "a stored buffer of {unusable:?} is a read failure, not a crash: {read:?}"
        );
        if unusable.contains("\"seconds\":0") {
            assert!(
                matches!(&read, Err(StoreError::Read { detail }) if detail
                    == "the stored stream buffer is unusable: 0 is not a buffer time \
                        — a time is a whole number of seconds from 5 to 3600"),
                "a range refusal keeps its wording: {read:?}"
            );
        }
    }
}

#[test]
fn the_metadata_source_round_trips_and_tmdb_leaves_no_row() {
    let (_guard, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    let chosen = AddonId::parse("org.example.first").expect("an Addon id");
    let mut preferences = Preferences::new();

    preferences.set_metadata_source(Some(chosen.clone()));
    store.write_preferences(&preferences).expect("written");
    let read = store.read_preferences().expect("read");
    assert_eq!(read.metadata_source(), Some(&chosen));

    preferences.set_metadata_source(None);
    store.write_preferences(&preferences).expect("written");
    assert_eq!(stored_rows(&path, "metadata_source"), 0);
}

#[test]
fn the_moment_the_metadata_source_changed_round_trips() {
    let store = store();
    let mut written = Preferences::new();
    written.set_metadata_source_changed_at(Some(1_700_000_000_000));

    store.write_preferences(&written).expect("written");

    assert_eq!(store.read_preferences(), Ok(written));
}

#[test]
fn a_featured_catalog_round_trips() {
    let store = store();
    let written = featured_preferences(featured("org.example.first", "movie", "top"));

    store
        .write_preferences(&written)
        .expect("the store takes a preference");

    assert_eq!(store.read_preferences(), Ok(written));
}

#[test]
fn a_featured_catalog_round_trips_beside_the_subtitle_languages() {
    let store = store();
    let mut written = Preferences::with_subtitle_languages(languages(&["pt-BR"]));
    written.set_featured_catalog(Some(featured("org.example.first", "movie", "top")));

    store
        .write_preferences(&written)
        .expect("the store takes both preferences");

    assert_eq!(store.read_preferences(), Ok(written));
}

#[test]
fn clearing_the_featured_catalog_removes_the_row_rather_than_blanking_it() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_preferences(&featured_preferences(featured(
            "org.example.first",
            "movie",
            "top",
        )))
        .expect("the store takes a preference");

    store
        .write_preferences(&Preferences::new())
        .expect("the store takes a cleared marking");

    assert_eq!(stored_rows(&path, "featured_catalog"), 0);
}

#[test]
fn a_stored_featured_catalog_that_is_not_a_document_is_reported_and_not_a_panic() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_preferences(&featured_preferences(featured(
            "org.example.first",
            "movie",
            "top",
        )))
        .expect("the store takes a preference");
    Connection::open(&path)
        .expect("the database opens")
        .execute(
            "UPDATE profile_preferences SET value = 'not json at all' WHERE key = 'featured_catalog'",
            [],
        )
        .expect("the stored marking is made unusable");

    let read = store.read_preferences();

    assert!(
        matches!(read, Err(StoreError::Read { .. })),
        "an unusable stored marking is a read failure, not a crash: {read:?}"
    );
}

#[test]
fn a_stored_featured_catalog_naming_an_unusable_catalog_is_reported_and_not_a_panic() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_preferences(&featured_preferences(featured(
            "org.example.first",
            "movie",
            "top",
        )))
        .expect("the store takes a preference");
    Connection::open(&path)
        .expect("the database opens")
        .execute(
            "UPDATE profile_preferences
             SET value = '{\"addon\":\"org.example.first\",\"catalog\":{\"type\":\"mov ie\",\"id\":\"top\"}}'
             WHERE key = 'featured_catalog'",
            [],
        )
        .expect("the stored Catalog is made unusable");

    let read = store.read_preferences();

    assert!(
        matches!(read, Err(StoreError::Read { .. })),
        "a Catalog the parser would refuse is refused however it arrives: {read:?}"
    );
}

#[test]
fn a_preference_a_newer_host_wrote_is_left_where_it_is() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    Connection::open(&path)
        .expect("the database opens behind the store")
        .execute(
            "INSERT INTO device_preferences (key, value) VALUES ('playback_speed', '1.25')",
            [],
        )
        .expect("a preference this Host does not know about lands in the table");

    store
        .write_preferences(&Preferences::with_subtitle_languages(languages(&["pt-BR"])))
        .expect("the store takes a preference");

    assert_eq!(
        stored_rows(&path, "playback_speed"),
        1,
        "it was not dropped"
    );
    assert_eq!(stored_rows(&path, "subtitle_languages"), 1);
}

#[test]
fn a_stored_language_list_that_is_not_a_list_is_reported_and_not_a_panic() {
    let (_directory, path) = store_on_disk();
    SqliteStore::open(&path)
        .expect("the store opens")
        .write_preferences(&Preferences::with_subtitle_languages(languages(&["pt-BR"])))
        .expect("the store takes a preference");
    for unusable in [
        "pt BR",                    // not JSON at all
        r#"["pt BR"]"#,             // an entry that is not a tag
        r#"["en","EN"]"#,           // a duplicate
        r#"["en","fr","de","es"]"#, // a fourth
        r#""en""#,                  // not an array
    ] {
        Connection::open(&path)
            .expect("the database opens")
            .execute(
                "UPDATE profile_preferences SET value = ?1 WHERE key = 'subtitle_languages'",
                [unusable],
            )
            .expect("the stored value is made unusable");

        let read = SqliteStore::open(&path)
            .expect("the store opens")
            .read_preferences();

        assert!(
            matches!(read, Err(StoreError::Read { .. })),
            "{unusable} is a read failure, not a crash: {read:?}"
        );
    }
}

#[test]
fn a_database_that_cannot_be_opened_is_a_store_error() {
    let (_directory, path) = store_on_disk();
    std::fs::create_dir(&path).expect("a directory stands where the database should be");

    let open = SqliteStore::open(&path);

    assert!(
        matches!(open, Err(StoreError::Prepare { .. })),
        "a database that will not open is reported, not panicked on"
    );
}

#[test]
fn no_addons_configured_reads_back_as_none() {
    assert_eq!(store().read_addons(), Ok(Vec::new()));
}

#[test]
fn an_addon_round_trips_through_the_store() {
    let store = store();
    let written = vec![
        addon(
            "org.example.first",
            "https://first.example.com/manifest.json",
            "1.0.0",
            "top",
        ),
        addon(
            "org.example.second",
            "https://second.example.com/manifest.json",
            "2.0.0",
            "popular",
        ),
    ];

    store
        .write_addons(&written)
        .expect("the store takes Addons");

    assert_eq!(store.read_addons(), Ok(written));
}

#[test]
fn addons_come_back_in_the_order_they_were_configured() {
    let store = store();
    let first = addon(
        "org.example.first",
        "https://first.example.com/manifest.json",
        "1.0.0",
        "top",
    );
    let second = addon(
        "org.example.second",
        "https://second.example.com/manifest.json",
        "1.0.0",
        "top",
    );

    store
        .write_addons(&[first.clone(), second.clone()])
        .expect("the store takes Addons");
    store
        .write_addons(&[second.clone(), first.clone()])
        .expect("the store takes the order it is given");

    assert_eq!(store.read_addons(), Ok(vec![second, first]));
}

#[test]
fn writing_addons_again_replaces_the_ones_before_them() {
    let store = store();
    store
        .write_addons(&[addon(
            "org.example.first",
            "https://first.example.com/manifest.json",
            "1.0.0",
            "top",
        )])
        .expect("the store takes an Addon");

    store
        .write_addons(&[addon(
            "org.example.second",
            "https://second.example.com/manifest.json",
            "1.0.0",
            "popular",
        )])
        .expect("the store takes a replacement");

    let replaced = store.read_addons().expect("the Addons read back");
    assert_eq!(
        replaced
            .iter()
            .map(|addon| addon.id().as_str())
            .collect::<Vec<_>>(),
        vec!["org.example.second"],
        "the Addon that was not written again is not there any more"
    );
    store
        .write_addons(&[])
        .expect("the store takes an empty list");
    assert_eq!(store.read_addons(), Ok(Vec::new()));
}

#[test]
fn a_stored_manifest_that_is_unusable_is_reported_and_not_a_panic() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_addons(&[addon(
            "org.example.first",
            "https://first.example.com/manifest.json",
            "1.0.0",
            "top",
        )])
        .expect("the store takes an Addon");
    Connection::open(&path)
        .expect("the database opens")
        .execute("UPDATE profile_addons SET manifest = 'not json at all'", [])
        .expect("the stored manifest is made unusable");

    let read = store.read_addons();

    let error = read.expect_err("an unusable stored manifest is a read failure, not a crash");
    assert!(
        matches!(error, StoreError::Read { .. }),
        "it is reported as a read failure: {error:?}"
    );
    assert!(
        !error.to_string().contains("first.example.com"),
        "an Addon's URL is not repeated into a message that may be logged: {error:?}"
    );
}

#[test]
fn a_stored_addon_url_that_is_not_a_url_is_reported_and_not_a_panic() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_addons(&[addon(
            "org.example.first",
            "https://first.example.com/manifest.json",
            "1.0.0",
            "top",
        )])
        .expect("the store takes an Addon");
    Connection::open(&path)
        .expect("the database opens")
        .execute("UPDATE profile_addons SET url = 'not a url'", [])
        .expect("the stored URL is made unusable");

    let read = store.read_addons();

    assert!(
        matches!(read, Err(StoreError::Read { .. })),
        "an unusable stored URL is a read failure, not a crash: {read:?}"
    );
}

#[test]
fn a_stored_addon_id_that_is_not_an_id_is_reported_and_not_a_panic() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    store
        .write_addons(&[addon(
            "org.example.first",
            "https://first.example.com/manifest.json",
            "1.0.0",
            "top",
        )])
        .expect("the store takes an Addon");
    Connection::open(&path)
        .expect("the database opens")
        .execute(
            "UPDATE profile_addons SET manifest = replace(manifest, 'org.example.first', 'not an id')",
            [],
        )
        .expect("the stored id is made unusable");

    let read = store.read_addons();

    assert!(
        matches!(read, Err(StoreError::Read { .. })),
        "an id the parser would refuse is refused however it arrives: {read:?}"
    );
}

#[test]
fn enabled_and_disabled_addons_round_trip_with_their_order() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    let first = addon(
        "org.example.first",
        "https://first.example.com/manifest.json",
        "1.0.0",
        "top",
    )
    .with_enabled(false);
    let second = addon(
        "org.example.second",
        "https://second.example.com/manifest.json",
        "2.0.0",
        "popular",
    );

    store
        .write_addons(&[first.clone(), second.clone()])
        .expect("the store writes enabled and disabled Addons");

    drop(store);
    let reopened = SqliteStore::open(&path).expect("the store reopens");
    let read = reopened.read_addons().expect("the Addons read back");

    assert_eq!(read, vec![first, second]);
    assert!(!read[0].is_enabled());
    assert!(read[1].is_enabled());
}

#[test]
fn the_arm_enabled_preference_round_trips_and_defaults_to_on() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    assert!(store.read_preferences().expect("reads").arm_enabled());

    let mut written = Preferences::new();
    written.set_arm_enabled(false);
    store.write_preferences(&written).expect("writes");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopens");
    assert!(!reopened.read_preferences().expect("reads").arm_enabled());
}

#[test]
fn the_show_addon_text_preference_round_trips_and_defaults_to_off() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    assert!(!store.read_preferences().expect("reads").show_addon_text());

    let mut written = Preferences::new();
    written.set_show_addon_text(true);
    store.write_preferences(&written).expect("writes");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopens");
    assert!(reopened
        .read_preferences()
        .expect("reads")
        .show_addon_text());
}

#[test]
fn arm_misses_round_trip_replace_and_remove() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    assert!(store.read_arm_misses().expect("reads").is_empty());

    let first = ArmMiss {
        r#type: "series".to_owned(),
        source_id: "kitsu:99999".to_owned(),
        missed_at: 1_000,
    };
    store.write_arm_miss(&first).expect("writes");

    let updated = ArmMiss {
        r#type: "series".to_owned(),
        source_id: "kitsu:99999".to_owned(),
        missed_at: 5_000,
    };
    store.write_arm_miss(&updated).expect("replaces");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopens");
    assert_eq!(reopened.read_arm_misses().expect("reads"), vec![updated]);

    reopened
        .remove_arm_miss("series", "kitsu:99999")
        .expect("removes");
    assert!(reopened.read_arm_misses().expect("reads").is_empty());
}

/// An import naming the local profile alone, as every one does for now.
fn local_replacement(
    preferences: Preferences,
    addons: Vec<Addon>,
    title_links: Vec<TitleLink>,
) -> Replacement {
    Replacement {
        device: Some(preferences.clone()),
        cleared: Vec::new(),
        record: None,
        profiles: vec![ProfileData {
            profile: ProfileId::local(),
            preferences,
            addons,
            watch: Vec::new(),
        }],
        title_links,
    }
}

#[test]
fn an_imports_replacement_is_taken_whole() {
    let store = store();
    let link = |source: &str, tmdb_id| TitleLink {
        r#type: "movie".to_owned(),
        source_id: source.to_owned(),
        tmdb_id,
        tmdb_season: None,
    };
    store.write_title_link(&link("tt0000001", 1)).unwrap();
    let old = addon(
        "org.example.old",
        "https://old.example.org/manifest.json",
        "1",
        "top",
    );
    store.write_addons(std::slice::from_ref(&old)).unwrap();
    let new = addon(
        "org.example.new",
        "https://new.example.org/manifest.json",
        "1",
        "top",
    );

    store
        .replace_owner_data(&local_replacement(
            featured_preferences(featured("org.example.new", "movie", "top")),
            vec![new.clone()],
            vec![link("tt0000001", 9), link("tt0000002", 2)],
        ))
        .unwrap();

    assert_eq!(store.read_addons().unwrap(), vec![new]);
    assert!(store
        .read_preferences()
        .unwrap()
        .featured_catalog()
        .is_some());
    assert_eq!(
        store.read_title_links().unwrap(),
        vec![link("tt0000001", 1), link("tt0000002", 2)],
        "a link is added and never overwritten"
    );
}

#[test]
fn an_imports_replacement_that_fails_midway_changes_nothing() {
    let store = store();
    let old = addon(
        "org.example.old",
        "https://old.example.org/manifest.json",
        "1",
        "top",
    );
    store.write_addons(std::slice::from_ref(&old)).unwrap();
    let twice = addon(
        "org.example.new",
        "https://new.example.org/manifest.json",
        "1",
        "top",
    );

    // The preferences are written first, then the second Addon row refuses.
    let refused = store.replace_owner_data(&local_replacement(
        featured_preferences(featured("org.example.new", "movie", "top")),
        vec![twice.clone(), twice],
        Vec::new(),
    ));

    assert!(refused.is_err());
    assert_eq!(store.read_addons().unwrap(), vec![old]);
    assert_eq!(store.read_preferences().unwrap(), Preferences::new());
}

#[test]
fn the_title_row_preferences_round_trip_and_default_to_on() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    let fresh = store.read_preferences().expect("reads");
    assert!(fresh.show_cast() && fresh.show_more_like_this());

    let mut written = Preferences::new();
    written.set_show_cast(false);
    store.write_preferences(&written).expect("writes");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopens");
    let read = reopened.read_preferences().expect("reads");
    assert!(!read.show_cast() && read.show_more_like_this());
}

fn of(list: Vec<Synced>) -> SyncedList {
    SyncedList {
        account: "user-1".to_owned(),
        list,
    }
}

fn synced(id: &str, url: &str) -> Synced {
    Synced {
        id: AddonId::parse(id).expect("an Addon id"),
        url: ManifestUrl::parse(url).expect("a manifest URL"),
    }
}

#[test]
fn the_list_at_the_last_sync_survives_a_restart_and_none_is_not_empty() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    assert_eq!(store.read_synced_addons(), Ok(None));

    let list = of(vec![
        synced("b", "https://b.example.org/manifest.json"),
        synced("a", "https://a.example.org/manifest.json"),
    ]);
    store.write_synced_addons(Some(&list)).expect("writes");
    drop(store);
    let store = SqliteStore::open(&path).expect("reopens");
    assert_eq!(store.read_synced_addons(), Ok(Some(list.clone())));

    store
        .write_synced_addons(Some(&of(Vec::new())))
        .expect("writes");
    assert_eq!(store.read_synced_addons(), Ok(Some(of(Vec::new()))));
    store.write_synced_addons(None).expect("writes");
    assert_eq!(store.read_synced_addons(), Ok(None));
}

#[test]
fn an_unreadable_list_is_refused_without_repeating_an_address() {
    let (_directory, path) = store_on_disk();
    let store = SqliteStore::open(&path).expect("the store opens");
    Connection::open(&path)
        .expect("the database opens")
        .execute(
            "INSERT INTO profile_addon_sync (profile, account, list)
             VALUES ('local', 'user-1', '[{\"id\":\"a\",\"url\":\"ftp://secret.example.org\"}]')",
            [],
        )
        .expect("a row that drifted");

    let refused = store.read_synced_addons().expect_err("unusable");

    assert!(!format!("{refused} {refused:?}").contains("secret"));
}
