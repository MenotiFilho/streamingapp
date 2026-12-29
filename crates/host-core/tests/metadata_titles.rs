//! Ticket #529 acceptance tests: with an Addon as the Metadata source, a Title
//! is that Addon's record under TMDB's identity, with TMDB behind it
//! (ADR-0054). A URL the fetcher was not given panics, so a test that serves no
//! TMDB address proves TMDB is not asked.

use std::sync::Arc;

use host_core::{
    Action, AddonProvider, Answer, FetchError, FixtureClock, FixtureFetcher, FixturePlayer,
    FixtureRevisions, Host, InMemorySecretStore, InMemoryStore, SecretBackend, SeriesStatus, Store,
    Title, TitleCard, TitleKey, TitleSource, TitleStub, VideoRef, WatchProgress, ACTION_VERSION,
};
use serde_json::{json, Value};

const SOURCE_URL: &str = "https://source.example/manifest.json";
const SOURCE: &str = "org.example.source";
const CARDS_URL: &str = "https://cards.example/manifest.json";
const CARDS: &str = "org.example.cards";

const SOURCE_SERIES: &str = "https://source.example/meta/series/tmdb%3A1396.json";
const SOURCE_SERIES_TT: &str = "https://source.example/meta/series/tt0903747.json";
const SOURCE_MOVIE: &str = "https://source.example/meta/movie/tmdb%3A603.json";
const CARDS_SERIES_TT: &str = "https://cards.example/meta/series/tt0903747.json";
const SOURCE_MOVIE_TT: &str = "https://source.example/meta/movie/tt0133093.json";
const CARDS_MOVIE_TT: &str = "https://cards.example/meta/movie/tt0133093.json";
const STREAM_E1: &str = "https://source.example/stream/series/tmdb%3A1396%3A1%3A1.json";
const STREAM_E2: &str = "https://source.example/stream/series/tmdb%3A1396%3A1%3A2.json";

const TMDB_KEY: &str = "0123456789abcdef0123456789abcdef";
const TMDB_MOVIE: &str =
    "https://api.themoviedb.org/3/movie/603?append_to_response=images&include_image_language=en,null&api_key=0123456789abcdef0123456789abcdef";
const TMDB_FIND_MOVIE: &str = "https://api.themoviedb.org/3/find/tt0133093?external_source=imdb_id&api_key=0123456789abcdef0123456789abcdef";
const TMDB_TV: &str = concat!(
    "https://api.themoviedb.org/3/tv/1396?append_to_response=images,",
    "season/0,season/1,season/2,season/3,season/4,season/5,season/6,season/7,",
    "season/8,season/9,season/10,season/11,season/12,season/13,season/14,season/15,",
    "season/16,season/17,season/18",
    "&include_image_language=en,null",
    "&api_key=0123456789abcdef0123456789abcdef",
);
const TMDB_MOVIE_BODY: &str = include_str!("fixtures/tmdb-movie-details.json");
const TMDB_FIND_MOVIE_BODY: &str = include_str!("fixtures/tmdb-find-matrix.json");
const TMDB_TV_BODY: &str = include_str!("fixtures/tmdb-tv-details-appended.json");

const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;

fn manifest(id: &str) -> String {
    json!({
        "id": id, "name": "Example", "version": "1.0.0",
        "resources": ["meta", {"name": "stream", "types": ["movie", "series"], "idPrefixes": ["tmdb:"]}],
        "types": ["movie", "series"], "idPrefixes": ["tt", "tmdb:"], "catalogs": []
    })
    .to_string()
}

fn episode(season: u32, number: u32) -> Value {
    json!({
        "id": format!("tt0903747:{season}:{number}"),
        "season": season, "episode": number,
        "title": format!("Source S{season}E{number}"),
        "overview": "An episode.", "released": "2008-01-20T00:00:00.000Z"
    })
}

fn series_body(videos: Vec<Value>, status: &str) -> String {
    json!({"meta": {
        "id": "tt0903747", "type": "series", "name": "Source Show",
        "imdb_id": "tt0903747", "_tmdbId": "1396", "status": status, "videos": videos
    }})
    .to_string()
}

/// Specials first, as an Addon may send them: the Host's order puts them last.
fn series() -> String {
    series_body(
        vec![episode(0, 1), episode(1, 1), episode(1, 2)],
        "Continuing",
    )
}

fn movie() -> String {
    json!({"meta": {
        "id": "tt0133093", "type": "movie", "name": "Source Film",
        "imdb_id": "tt0133093", "moviedb_id": 603,
        "videos": [{"id": "tt0133093", "title": "Source Film"}]
    }})
    .to_string()
}

fn fetcher() -> FixtureFetcher {
    FixtureFetcher::new()
        .serving(SOURCE_URL, manifest(SOURCE))
        .serving(CARDS_URL, manifest(CARDS))
}

/// A fetcher where the source knows one film and one series by both ids.
fn knowing() -> Arc<FixtureFetcher> {
    Arc::new(
        fetcher()
            .serving(SOURCE_SERIES, series())
            .serving(SOURCE_SERIES_TT, series())
            .serving(SOURCE_MOVIE, movie())
            .serving(SOURCE_MOVIE_TT, movie()),
    )
}

struct Bench {
    store: Arc<InMemoryStore>,
    fetcher: Arc<FixtureFetcher>,
    clock: Arc<FixtureClock>,
    secrets: Arc<InMemorySecretStore>,
    host: Host,
}

fn start(
    store: Arc<InMemoryStore>,
    fetcher: Arc<FixtureFetcher>,
    clock: Arc<FixtureClock>,
    secrets: Arc<InMemorySecretStore>,
) -> Host {
    Host::new(
        store,
        fetcher.clone(),
        secrets,
        Arc::new(AddonProvider::new(fetcher)),
        Arc::new(FixturePlayer::new()),
        clock,
    )
    .expect("a Host over a store starts")
}

/// A Host with a TMDB key and both Addons, TMDB still the Metadata source.
fn bench(store: InMemoryStore, fetcher: Arc<FixtureFetcher>) -> Bench {
    let store = Arc::new(store);
    let clock = Arc::new(FixtureClock::new());
    let secrets = Arc::new(InMemorySecretStore::backed_by(SecretBackend::Keyring));
    let mut host = start(
        store.clone(),
        fetcher.clone(),
        clock.clone(),
        secrets.clone(),
    );
    send(&mut host, json!({"type": "set_tmdb_key", "key": TMDB_KEY}));
    send(&mut host, json!({"type": "add_addon", "url": SOURCE_URL}));
    send(&mut host, json!({"type": "add_addon", "url": CARDS_URL}));
    Bench {
        store,
        fetcher,
        clock,
        secrets,
        host,
    }
}

/// The same, with the source Addon chosen.
fn chosen(fetcher: Arc<FixtureFetcher>) -> Bench {
    let mut bench = bench(InMemoryStore::new(), fetcher);
    choose(&mut bench.host, Some(SOURCE));
    bench.clock.tick(1);
    bench
}

fn action(body: Value) -> Action {
    let envelope = json!({"version": ACTION_VERSION, "action": body});
    Action::parse(&envelope.to_string()).expect("the Action parses")
}

fn send(host: &mut Host, body: Value) -> host_core::Response {
    host.dispatch(action(body)).expect("the Action is taken")
}

fn choose(host: &mut Host, addon: Option<&str>) {
    send(host, json!({"type": "set_metadata_source", "addon": addon}));
}

fn answered(response: &host_core::Response) -> Title {
    match &response.answer {
        Some(Answer::Title(title)) => title.as_ref().clone(),
        other => panic!("expected a Title, got {other:?}"),
    }
}

fn open_action(addon: &str, r#type: &str, id: &str) -> Value {
    json!({"type": "open_title", "addon": addon, "title": {"type": r#type, "id": id}})
}

fn open(host: &mut Host, r#type: &str, id: &str) -> Title {
    answered(&send(host, open_action(CARDS, r#type, id)))
}

fn asked(fetcher: &FixtureFetcher, url: &str) -> usize {
    fetcher.asked().iter().filter(|asked| *asked == url).count()
}

fn ids(title: &Title) -> Vec<&str> {
    title.videos.iter().map(|video| video.id.as_str()).collect()
}

fn progress(video: &str, watched: bool) -> WatchProgress {
    WatchProgress {
        video: VideoRef::parse("series", video).expect("a Video"),
        title: TitleStub::parse(&TitleCard {
            addon: None,
            id: "tmdb:1396".to_owned(),
            r#type: "series".to_owned(),
            name: "Show".to_owned(),
            poster: None,
            background: None,
            logo: None,
        })
        .expect("a Title"),
        position: Some(90.0),
        duration: Some(100.0),
        watched,
        stream_addon: None,
        binge_group: None,
        dismissed: false,
        updated_at: FixtureClock::TODAY,
    }
}

// --- One Title, whatever opened it ------------------------------------------

#[test]
fn a_series_is_one_title_from_discover_a_tt_card_and_continue_watching() {
    let mut bench = chosen(knowing());

    // A card of the source's own Catalog, then another Addon's `tt` card, then
    // the Continue watching card, which names the TMDB identity.
    let discovered = answered(&send(
        &mut bench.host,
        open_action(SOURCE, "series", "tmdb:1396"),
    ));
    let carded = open(&mut bench.host, "series", "tt0903747");
    let resumed = answered(&send(
        &mut bench.host,
        json!({"type": "open_discovered_title", "key": {"kind": "tmdb", "id": 1396}, "kind": "series"}),
    ));

    assert_eq!(discovered, carded);
    assert_eq!(discovered, resumed);
    assert_eq!(discovered.name, "Source Show");
    assert_eq!(discovered.id, "tmdb:1396");
    assert_eq!(discovered.key, TitleKey::Tmdb { id: 1396 });
    assert_eq!(discovered.addon, None);
    assert_eq!(
        ids(&discovered),
        ["tmdb:1396:1:1", "tmdb:1396:1:2", "tmdb:1396:0:1"]
    );
    assert_eq!(
        asked(&bench.fetcher, SOURCE_SERIES_TT),
        0,
        "the link was kept"
    );
}

#[test]
fn a_tt_card_is_linked_by_the_sources_answer_without_find() {
    let mut bench = chosen(knowing());

    let carded = open(&mut bench.host, "series", "tt0903747");

    assert_eq!(carded.id, "tmdb:1396");
    assert_eq!(asked(&bench.fetcher, SOURCE_SERIES_TT), 1);
    assert_eq!(
        asked(&bench.fetcher, SOURCE_SERIES),
        0,
        "the answer that linked it is the record"
    );
    let discovered = answered(&send(
        &mut bench.host,
        open_action(SOURCE, "series", "tmdb:1396"),
    ));
    assert_eq!(discovered, carded);
}

#[test]
fn a_film_is_one_title_and_is_played_by_its_own_id() {
    let mut bench = chosen(knowing());

    let carded = open(&mut bench.host, "movie", "tt0133093");
    let discovered = answered(&send(
        &mut bench.host,
        open_action(SOURCE, "movie", "tmdb:603"),
    ));

    assert_eq!(carded, discovered);
    assert_eq!(carded.id, "tmdb:603");
    assert_eq!(carded.name, "Source Film");
    assert!(carded.videos.is_empty());
}

#[test]
fn a_copy_from_the_source_keeps_a_word_an_older_host_reads() {
    let mut bench = chosen(knowing());
    open(&mut bench.host, "series", "tt0903747");

    let kept = bench.store.persisted_titles();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].source, TitleSource::Both);
    assert_eq!(kept[0].status, Some(SeriesStatus::Running));
}

#[test]
fn the_source_may_also_be_the_cards_addon_and_a_title_tmdb_lacks_takes_the_ladder() {
    let unknown = json!({"meta": {"id": "tt0133093", "type": "movie", "name": "Only here"}});
    let fetcher = Arc::new(
        fetcher()
            .serving(SOURCE_MOVIE_TT, unknown.to_string())
            .serving(TMDB_FIND_MOVIE, r#"{"movie_results":[],"tv_results":[]}"#),
    );
    let mut bench = chosen(fetcher);

    let title = answered(&send(
        &mut bench.host,
        open_action(SOURCE, "movie", "tt0133093"),
    ));

    assert_eq!(title.name, "Only here");
    assert_eq!(asked(&bench.fetcher, TMDB_FIND_MOVIE), 1);
    assert!(matches!(title.key, TitleKey::Addon { .. }));
}

#[test]
fn a_title_the_source_knows_needs_no_tmdb_record() {
    let mut bench = chosen(knowing());

    let title = answered(&send(
        &mut bench.host,
        open_action(SOURCE, "series", "tmdb:1396"),
    ));

    assert_eq!(title.name, "Source Show");
}

#[test]
fn a_title_neither_source_knows_falls_to_the_cards_addon_under_tmdbs_identity() {
    let card = json!({"meta": {"id": "tt0133093", "type": "movie", "name": "Card's"}});
    let fetcher = Arc::new(
        fetcher()
            .serving(SOURCE_MOVIE_TT, r#"{"meta":null}"#)
            .serving(SOURCE_MOVIE, r#"{"meta":null}"#)
            .serving(TMDB_FIND_MOVIE, TMDB_FIND_MOVIE_BODY)
            .failing(TMDB_MOVIE, FetchError::Status { status: 404 })
            .serving(CARDS_MOVIE_TT, card.to_string()),
    );
    let mut bench = chosen(fetcher);

    let title = open(&mut bench.host, "movie", "tt0133093");

    assert_eq!(title.name, "Card's");
    assert_eq!(title.id, "tmdb:603");
}

#[test]
fn an_anime_id_is_mapped_by_arm_and_read_from_the_source() {
    let arm = "https://arm.haglund.dev/api/v2/ids?source=kitsu&id=7442";
    let fetcher = Arc::new(
        fetcher()
            .serving(
                arm,
                r#"{"kitsu":7442,"themoviedb":1396,"themoviedb-season":1,"media":"TV"}"#,
            )
            .serving(SOURCE_SERIES, series()),
    );
    let mut bench = chosen(fetcher);

    let title = open(&mut bench.host, "series", "kitsu:7442");

    assert_eq!(title.name, "Source Show");
    assert_eq!(title.id, "tmdb:1396");
}

// --- TMDB behind it ----------------------------------------------------------

/// Open the film with the source answering `body`, and say what came of it.
fn fallen_back(body: Result<String, FetchError>) -> (Title, Bench) {
    let fetcher = fetcher().serving(TMDB_MOVIE, TMDB_MOVIE_BODY);
    let fetcher = match body {
        Ok(body) => fetcher.serving(SOURCE_MOVIE, body),
        Err(error) => fetcher.failing(SOURCE_MOVIE, error),
    };
    let mut bench = chosen(Arc::new(fetcher));
    let title = open(&mut bench.host, "movie", "tmdb:603");
    (title, bench)
}

#[test]
fn a_source_that_cannot_answer_is_tmdb() {
    let too_large = format!("{}{}", " ".repeat(4 * 1024 * 1024), movie());
    let another = movie().replace("603", "604");
    let cases = [
        ("failing", Err(FetchError::Status { status: 503 })),
        ("no meta", Ok("{}".to_owned())),
        ("an empty meta", Ok(r#"{"meta":{}}"#.to_owned())),
        ("not JSON", Ok("<html>".to_owned())),
        ("too large", Ok(too_large)),
        ("another record", Ok(another)),
    ];
    for (label, body) in cases {
        let (title, bench) = fallen_back(body);
        assert_eq!(title.name, "The Matrix", "{label}");
        assert_eq!(asked(&bench.fetcher, SOURCE_MOVIE), 1, "{label}");
        assert_eq!(asked(&bench.fetcher, TMDB_MOVIE), 1, "{label}");
    }
}

#[test]
fn a_series_with_no_videos_is_tmdbs() {
    let fetcher = Arc::new(
        fetcher()
            .serving(SOURCE_SERIES, series_body(Vec::new(), "Ended"))
            .serving(TMDB_TV, TMDB_TV_BODY),
    );
    let mut bench = chosen(fetcher);

    let title = open(&mut bench.host, "series", "tmdb:1396");

    assert_eq!(title.name, "Breaking Bad");
}

#[test]
fn a_record_only_the_source_names_keys_the_addons_copy_read_ahead() {
    // No `/find` address is served: the source's answer is the whole link.
    let nothing_to_show = series_body(Vec::new(), "Ended");
    let fetcher = Arc::new(
        fetcher()
            .serving(SOURCE_SERIES_TT, nothing_to_show.clone())
            .serving(SOURCE_SERIES, nothing_to_show)
            .serving(CARDS_SERIES_TT, series())
            .failing(TMDB_TV, FetchError::Status { status: 404 }),
    );
    let mut bench = chosen(fetcher);

    send(
        &mut bench.host,
        json!({
            "type": "look_hint",
            "addon": CARDS,
            "title": {"type": "series", "id": "tt0903747"},
        }),
    );
    bench.host.drain();

    let kept = bench.store.persisted_titles();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].title.key, TitleKey::Tmdb { id: 1396 });
    assert_eq!(kept[0].title.id, "tt0903747");
    assert_eq!(kept[0].source, TitleSource::Addon);
}

#[test]
fn an_absent_or_disabled_source_is_tmdb() {
    for switch_off in [
        json!({"type": "remove_addon", "id": SOURCE}),
        json!({"type": "set_addon_enabled", "addon": SOURCE, "enabled": false}),
    ] {
        let fetcher = Arc::new(fetcher().serving(TMDB_MOVIE, TMDB_MOVIE_BODY));
        let mut bench = chosen(fetcher);
        send(&mut bench.host, switch_off);

        let title = open(&mut bench.host, "movie", "tmdb:603");

        assert_eq!(title.name, "The Matrix");
    }
}

#[test]
fn a_fallback_copy_asks_the_source_again_after_an_hour() {
    let (_, mut bench) = fallen_back(Err(FetchError::Status { status: 503 }));

    open(&mut bench.host, "movie", "tmdb:603");
    bench.host.drain();
    assert_eq!(asked(&bench.fetcher, SOURCE_MOVIE), 1, "still fresh");

    bench.clock.tick(HOUR);
    bench.fetcher.update(SOURCE_MOVIE, Ok(movie()));
    open(&mut bench.host, "movie", "tmdb:603");
    bench.host.drain();

    assert_eq!(asked(&bench.fetcher, SOURCE_MOVIE), 2);
    assert_eq!(
        open(&mut bench.host, "movie", "tmdb:603").name,
        "Source Film"
    );
}

// --- Switching ---------------------------------------------------------------

/// Open the film, and answer what the next open draws and is revised to.
fn reopened(host: &mut Host) -> (String, Vec<String>) {
    let revisions = Arc::new(FixtureRevisions::new());
    let response = host
        .dispatch_asking(
            action(open_action(CARDS, "movie", "tmdb:603")),
            Some(revisions.clone()),
        )
        .expect("the Title opens");
    host.drain();
    let revised = revisions
        .revised()
        .into_iter()
        .map(|answer| match answer {
            Answer::Revision(title) => title.name,
            other => panic!("expected a revision, got {other:?}"),
        })
        .collect();
    (answered(&response).name, revised)
}

fn switching() -> Arc<FixtureFetcher> {
    Arc::new(
        fetcher()
            .serving(TMDB_MOVIE, TMDB_MOVIE_BODY)
            .serving(SOURCE_MOVIE, movie()),
    )
}

#[test]
fn switching_the_source_leaves_the_copy_stale_and_asks_nothing_until_it_is_opened() {
    let mut bench = bench(InMemoryStore::new(), switching());
    open(&mut bench.host, "movie", "tmdb:603");
    bench.clock.tick(1);
    let before = bench.fetcher.asked().len();

    choose(&mut bench.host, Some(SOURCE));
    bench.host.drain();
    assert_eq!(
        bench.fetcher.asked().len(),
        before,
        "a switch reads nothing"
    );
    assert_eq!(
        bench.store.persisted_titles().len(),
        1,
        "nothing is deleted"
    );

    bench.clock.tick(1);
    assert_eq!(
        reopened(&mut bench.host),
        ("The Matrix".to_owned(), vec!["Source Film".to_owned()])
    );
    bench.clock.tick(1);
    assert_eq!(
        reopened(&mut bench.host),
        ("Source Film".to_owned(), vec![])
    );

    choose(&mut bench.host, None);
    bench.clock.tick(1);
    assert_eq!(
        reopened(&mut bench.host),
        ("Source Film".to_owned(), vec!["The Matrix".to_owned()])
    );
}

#[test]
fn a_switch_is_still_known_after_a_restart() {
    let mut bench = bench(InMemoryStore::new(), switching());
    open(&mut bench.host, "movie", "tmdb:603");
    bench.clock.tick(1);
    choose(&mut bench.host, Some(SOURCE));
    bench.clock.tick(1);

    let mut host = start(
        bench.store.clone(),
        bench.fetcher.clone(),
        bench.clock.clone(),
        bench.secrets.clone(),
    );

    assert_eq!(
        reopened(&mut host),
        ("The Matrix".to_owned(), vec!["Source Film".to_owned()])
    );
}

#[test]
fn the_sources_addon_coming_going_or_changing_leaves_its_copies_stale() {
    let changed = manifest(SOURCE).replace("1.0.0", "2.0.0");
    let cases: [(&str, Vec<Value>); 3] = [
        (
            "disabled",
            vec![json!({"type": "set_addon_enabled", "addon": SOURCE, "enabled": false})],
        ),
        (
            "removed",
            vec![json!({"type": "remove_addon", "id": SOURCE})],
        ),
        (
            "replaced",
            vec![json!({"type": "add_addon", "url": SOURCE_URL})],
        ),
    ];
    for (label, actions) in cases {
        let mut bench = chosen(switching());
        open(&mut bench.host, "movie", "tmdb:603");
        bench.clock.tick(1);
        bench.fetcher.update(SOURCE_URL, Ok(changed.clone()));
        for body in actions {
            send(&mut bench.host, body);
        }
        bench.clock.tick(1);

        let revisions = Arc::new(FixtureRevisions::new());
        let response = bench
            .host
            .dispatch_asking(
                action(open_action(CARDS, "movie", "tmdb:603")),
                Some(revisions),
            )
            .expect("the Title opens");
        assert_eq!(answered(&response).name, "Source Film", "{label}");
        let asked_before = bench.fetcher.asked().len();
        bench.host.drain();
        assert!(bench.fetcher.asked().len() > asked_before, "{label}");
    }
}

/// A Data file taken in, the copy of before let go.
fn import(bench: &mut Bench, file: &host_core::Exported) {
    bench
        .host
        .import_data(file.as_bytes(), |_| Ok(()))
        .expect("the file is taken");
    bench.clock.tick(1);
}

/// The film as the next Host over the same store draws and revises it.
fn reopened_after_a_restart(bench: &Bench) -> (String, Vec<String>) {
    reopened(&mut start(
        bench.store.clone(),
        bench.fetcher.clone(),
        bench.clock.clone(),
        bench.secrets.clone(),
    ))
}

#[test]
fn a_data_file_brings_the_source_and_leaves_the_copies_of_the_other_stale() {
    let stale = ("The Matrix".to_owned(), vec!["Source Film".to_owned()]);
    let file = chosen(switching())
        .host
        .export_data(None)
        .expect("a file is written")
        .0;
    let mut bench = bench(InMemoryStore::new(), switching());
    open(&mut bench.host, "movie", "tmdb:603");
    bench.clock.tick(1);

    import(&mut bench, &file);

    assert_eq!(reopened_after_a_restart(&bench), stale);
}

#[test]
fn a_data_file_of_the_same_source_forgets_no_earlier_switch() {
    let stale = ("The Matrix".to_owned(), vec!["Source Film".to_owned()]);
    let mut bench = bench(InMemoryStore::new(), switching());
    open(&mut bench.host, "movie", "tmdb:603");
    bench.clock.tick(1);
    choose(&mut bench.host, Some(SOURCE));
    let file = bench.host.export_data(None).expect("a file is written").0;

    import(&mut bench, &file);

    assert_eq!(reopened_after_a_restart(&bench), stale);
}

// --- Watch progress and episodes ---------------------------------------------

#[test]
fn progress_made_under_one_source_is_found_under_the_other() {
    let fetcher = Arc::new(
        fetcher()
            .serving(TMDB_TV, TMDB_TV_BODY)
            .serving(SOURCE_SERIES, series()),
    );
    let store = InMemoryStore::new().holding_watch(vec![progress("tmdb:1396:1:1", true)]);
    let mut bench = bench(store, fetcher);
    bench.host.drain();
    let under_tmdb = open(&mut bench.host, "series", "tmdb:1396");

    choose(&mut bench.host, Some(SOURCE));
    bench.clock.tick(DAY);
    open(&mut bench.host, "series", "tmdb:1396");
    bench.host.drain();
    let under_source = open(&mut bench.host, "series", "tmdb:1396");

    assert_eq!(under_source.name, "Source Show");
    for video in ["tmdb:1396:1:1", "tmdb:1396:1:2"] {
        assert!(ids(&under_tmdb).contains(&video));
        assert!(ids(&under_source).contains(&video));
    }
    let row = bench.host.snapshot().continue_watching;
    assert_eq!(row.len(), 1);
    assert_eq!(row[0].video.id, "tmdb:1396:1:2");
    assert!(row[0].up_next);
}

fn stream(episode: u32) -> String {
    json!({"streams": [{"name": "1080p", "url": format!("https://stream.example/{episode}.mkv")}]})
        .to_string()
}

#[test]
fn next_and_previous_episode_step_through_the_kept_copy() {
    let fetcher = Arc::new(
        fetcher()
            .serving(SOURCE_SERIES, series())
            .serving(STREAM_E1, stream(1))
            .serving(STREAM_E2, stream(2)),
    );
    let mut bench = chosen(fetcher);
    open(&mut bench.host, "series", "tmdb:1396");
    send(
        &mut bench.host,
        json!({
            "type": "play_stream",
            "video": {"type": "series", "id": "tmdb:1396:1:1"},
            "addon": SOURCE,
            "title": {"id": "tmdb:1396", "type": "series", "name": "Source Show"},
            "stream": {"name": "1080p", "playback": {"kind": "direct", "url": "https://stream.example/1.mkv"}},
        }),
    );

    send(&mut bench.host, json!({"type": "next_episode"}));
    send(&mut bench.host, json!({"type": "previous_episode"}));

    assert_eq!(asked(&bench.fetcher, SOURCE_SERIES), 1);
    assert!(asked(&bench.fetcher, STREAM_E2) > 0);
}

#[test]
fn the_end_of_the_kept_list_is_checked_with_the_source() {
    let fetcher = Arc::new(
        fetcher()
            .serving(
                SOURCE_SERIES,
                series_body(vec![episode(1, 1)], "Continuing"),
            )
            .serving(STREAM_E2, stream(2)),
    );
    let mut bench = chosen(fetcher);
    open(&mut bench.host, "series", "tmdb:1396");
    bench.fetcher.update(SOURCE_SERIES, Ok(series()));
    send(
        &mut bench.host,
        json!({
            "type": "play_stream",
            "video": {"type": "series", "id": "tmdb:1396:1:1"},
            "addon": SOURCE,
            "title": {"id": "tmdb:1396", "type": "series", "name": "Source Show"},
            "stream": {"name": "1080p", "playback": {"kind": "direct", "url": "https://stream.example/1.mkv"}},
        }),
    );

    send(&mut bench.host, json!({"type": "next_episode"}));

    assert_eq!(asked(&bench.fetcher, SOURCE_SERIES), 2);
    assert!(asked(&bench.fetcher, STREAM_E2) > 0);
}

// --- Reading ahead -----------------------------------------------------------

#[test]
fn a_continuing_series_is_stale_after_a_day() {
    let mut bench = chosen(knowing());
    open(&mut bench.host, "series", "tmdb:1396");

    bench.clock.tick(DAY);
    open(&mut bench.host, "series", "tmdb:1396");
    bench.host.drain();

    assert_eq!(asked(&bench.fetcher, SOURCE_SERIES), 2);
}

#[test]
fn a_caught_up_series_reads_the_whole_meta_again() {
    let store = InMemoryStore::new().holding_watch(vec![progress("tmdb:1396:1:2", true)]);
    let mut bench = bench(store, knowing());
    choose(&mut bench.host, Some(SOURCE));
    bench.clock.tick(1);
    open(&mut bench.host, "series", "tmdb:1396");

    bench.clock.tick(8 * DAY);
    bench.host.drain();

    assert_eq!(asked(&bench.fetcher, SOURCE_SERIES), 2);
}

#[test]
fn a_look_hint_reads_ahead_from_the_source() {
    let mut bench = chosen(knowing());

    send(
        &mut bench.host,
        json!({"type": "look_hint", "addon": null, "title": {"type": "series", "id": "tmdb:1396"}}),
    );
    bench.host.drain();

    assert_eq!(asked(&bench.fetcher, SOURCE_SERIES), 1);
}

#[test]
fn legacy_progress_is_linked_by_the_source_without_find() {
    let mut legacy = progress("tt0903747:1:1", false);
    legacy.title = TitleStub::parse(&TitleCard {
        addon: None,
        id: "tt0903747".to_owned(),
        r#type: "series".to_owned(),
        name: "Show".to_owned(),
        poster: None,
        background: None,
        logo: None,
    })
    .expect("a Title");
    let mut bench = chosen(knowing());
    let store = Arc::new(InMemoryStore::new().holding_watch(vec![legacy]));
    store
        .write_preferences(&bench.store.persisted())
        .expect("preferences are written");
    store
        .write_addons(&bench.store.read_addons().expect("addons are read"))
        .expect("addons are written");
    bench.host = start(
        store,
        bench.fetcher.clone(),
        bench.clock.clone(),
        bench.secrets.clone(),
    );

    bench.host.migrate_watch();

    assert_eq!(
        bench.host.snapshot().continue_watching[0].video.id,
        "tmdb:1396:1:1"
    );
}
