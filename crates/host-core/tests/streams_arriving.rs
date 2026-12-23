//! Streams reach the asker as each Addon answers (ADR-0050): the Response is
//! still the whole answer, and what arrived before it goes to the client's
//! sink. One Addon is held by the test until it lets it go; nothing sleeps.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use host_core::{
    Action, ActionError, Addon, AddonStreams, Answer, FixtureClock, FixtureFetcher, FixturePlayer,
    Host, InMemorySecretStore, InMemoryStore, Provider, ResourceRequest, RevisionSink, Store,
    Stream, StreamsSoFar, Subtitle, ACTION_VERSION,
};

/// A failure guard for something a correct Host reaches in microseconds.
const REACHED: Duration = Duration::from_secs(5);

/// The Addon the test holds, the one that fails, and the one that answers.
const SLOW: &str = "org.example.slow";
const FAST: &str = "org.example.fast";
const BROKEN: &str = "org.example.broken";

struct Held {
    release: Mutex<Receiver<()>>,
}

impl Provider for Held {
    fn streams(
        &self,
        addon: &Addon,
        _requested: &ResourceRequest,
    ) -> Result<Vec<Stream>, ActionError> {
        match addon.id().as_str() {
            SLOW => {
                // A Host that waits for this one before telling anything trips
                // the guard, and the test fails rather than hanging.
                let _ = self
                    .release
                    .lock()
                    .expect("the gate is not poisoned")
                    .recv_timeout(REACHED);
                Ok(vec![candidate(SLOW)])
            }
            BROKEN => Err(ActionError::Fetch {
                detail: "no answer".to_owned(),
            }),
            name => Ok(vec![candidate(name)]),
        }
    }

    fn subtitles(
        &self,
        _addon: &Addon,
        _requested: &ResourceRequest,
    ) -> Result<Vec<Subtitle>, ActionError> {
        Ok(Vec::new())
    }
}

fn candidate(addon: &str) -> Stream {
    Stream::parse(&format!(
        r#"{{"streams":[{{"name":"{addon}","url":"https://example.com/{addon}.mkv"}}]}}"#
    ))
    .expect("a candidate parses")
    .remove(0)
}

struct Told(Mutex<Sender<StreamsSoFar>>);

impl RevisionSink for Told {
    fn revise(&self, answer: Answer) {
        match answer {
            Answer::StreamsSoFar(so_far) => {
                let _ = self
                    .0
                    .lock()
                    .expect("the sink is not poisoned")
                    .send(so_far);
            }
            other => panic!("finding Streams revises nothing else: {other:?}"),
        }
    }
}

fn action(body: &serde_json::Value) -> Action {
    let envelope = format!(r#"{{"version":{ACTION_VERSION},"action":{body}}}"#);
    Action::parse(&envelope).unwrap_or_else(|error| panic!("{envelope} should parse: {error}"))
}

fn find() -> Action {
    action(&serde_json::json!({
        "type": "find_streams",
        "video": { "type": "movie", "id": "tt0133093" },
    }))
}

fn host_with(addons: &[&str]) -> (Host, Sender<()>) {
    let (release, gate) = mpsc::channel();
    let mut fetcher = FixtureFetcher::new();
    for id in addons {
        fetcher = fetcher.serving(
            &url(id),
            serde_json::json!({
                "id": id, "name": id, "version": "1.0.0",
                "resources": ["stream"], "types": ["movie"], "catalogs": [],
            })
            .to_string(),
        );
    }
    let mut host = Host::new(
        Arc::new(InMemoryStore::new()) as Arc<dyn Store>,
        Arc::new(fetcher),
        Arc::new(InMemorySecretStore::new()),
        Arc::new(Held {
            release: Mutex::new(gate),
        }),
        Arc::new(FixturePlayer::new()),
        Arc::new(FixtureClock::new()),
    )
    .expect("a Host over a store starts");
    for id in addons {
        host.dispatch(action(
            &serde_json::json!({ "type": "add_addon", "url": url(id) }),
        ))
        .expect("the Addon is configured");
    }
    (host, release)
}

fn url(id: &str) -> String {
    format!("https://{id}/manifest.json")
}

fn sink() -> (Option<Arc<dyn RevisionSink>>, Receiver<StreamsSoFar>) {
    let (sender, told) = mpsc::channel();
    (Some(Arc::new(Told(Mutex::new(sender)))), told)
}

fn ids(groups: &[AddonStreams]) -> Vec<&str> {
    groups.iter().map(|group| group.addon.as_str()).collect()
}

fn names(waiting: &[host_core::AddonId]) -> Vec<&str> {
    waiting.iter().map(host_core::AddonId::as_str).collect()
}

#[test]
fn an_addon_that_answered_is_told_while_another_is_still_being_waited_for() {
    let (mut host, release) = host_with(&[SLOW, FAST, BROKEN]);
    let (sink, told) = sink();

    thread::scope(|scope| {
        let asked = scope.spawn(|| host.dispatch_asking(find(), sink));

        let first = told.recv_timeout(REACHED).expect("who is waited for");
        assert!(first.groups.is_empty());
        assert_eq!(names(&first.waiting), vec![SLOW, FAST, BROKEN]);
        assert_eq!(first.video.id, "tt0133093");

        let mut arrived = Vec::new();
        let mut waiting = Vec::new();
        for _ in 0..2 {
            let next = told
                .recv_timeout(REACHED)
                .expect("an answer is told before the held Addon answers");
            arrived.extend(next.groups);
            waiting = names(&next.waiting)
                .into_iter()
                .map(str::to_owned)
                .collect();
        }
        arrived.sort_by(|a, b| a.addon.as_str().cmp(b.addon.as_str()));
        assert_eq!(ids(&arrived), vec![BROKEN, FAST], "each group once");
        assert!(arrived[0].failure.is_some(), "a failure is an answer");
        assert_eq!(arrived[1].streams.len(), 1);
        assert_eq!(waiting, vec![SLOW]);

        release.send(()).expect("let the held Addon answer");
        let response = asked
            .join()
            .expect("the asking thread does not panic")
            .expect("finding Streams is answered");
        let groups = response.streams().expect("the whole answer");
        assert_eq!(
            ids(groups),
            vec![SLOW, FAST, BROKEN],
            "the Response is the whole answer, in the configured order"
        );
        assert!(
            told.try_recv().is_err(),
            "the last answer is the Response, not told twice"
        );
    });
}

#[test]
fn the_response_is_the_same_whether_or_not_anyone_is_told() {
    let (mut host, release) = host_with(&[SLOW, FAST, BROKEN]);
    release.send(()).expect("the first ask is let through");
    release.send(()).expect("and the second");
    let (sink, _told) = sink();

    let silent = host.dispatch(find()).expect("answered");
    let told = host.dispatch_asking(find(), sink).expect("answered");

    assert_eq!(silent, told);
}
