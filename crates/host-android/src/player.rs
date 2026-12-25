//! Media3, on the other side of JNI, as the Host's [`Player`].
//!
//! The Host never waits for it: a command goes out and returns, and what
//! `observe` answers is the last report the app sent.

use std::sync::{Mutex, MutexGuard, PoisonError};

use host_core::{
    Observation, Picture, PlaybackError, PlaybackState, Player, PlayerControl, StreamUrl, Telling,
};

use crate::command::Command;
use crate::report;

/// Where a command goes: the Java side, or a test's memory of it.
pub trait Commands: Send + Sync + 'static {
    /// Deliver one command, or say in words why it could not be. The words
    /// hold nothing of the command.
    fn send(&self, command: &Command) -> Result<(), String>;
}

/// The Player of the Android app.
pub struct Media3<C> {
    commands: C,
    /// Held only to read or replace what it holds, never across a command.
    now: Mutex<Now>,
}

/// The open the app was last asked for, and what it has said of it.
#[derive(Clone)]
struct Now {
    /// The number of the last open. Reports name the one they are about.
    open: u64,
    /// Whether that open is still wanted: false after a stop.
    live: bool,
    seen: Observation,
}

impl<C: Commands> Media3<C> {
    pub fn new(commands: C) -> Self {
        Self {
            commands,
            now: Mutex::new(Now {
                open: 0,
                live: false,
                seen: Observation::idle(),
            }),
        }
    }

    /// Take what the app says it is doing. It waits for no lock but its own.
    ///
    /// A report of another open, or after a stop, is about a Stream nobody is
    /// playing; and once an open has failed, its words stand until a stop
    /// or the next.
    pub fn report(&self, report: &str) {
        let Some((open, seen)) = report::parse(report) else {
            return;
        };
        let mut now = self.now();
        if now.live && now.open == open && now.seen.failure.is_none() {
            now.seen = seen;
        }
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<C: Commands> Player for Media3<C> {
    fn picture(&self) -> Picture {
        Picture::InWindow
    }

    fn lacks(&self) -> &[PlayerControl] {
        &[PlayerControl::Autocrop, PlayerControl::SeekPreview]
    }

    fn open(&self, url: &StreamUrl, start: Option<f64>) -> Result<(), PlaybackError> {
        // Opening from now on, before the app has heard of it: its first report
        // may arrive while the command is still on its way.
        let (open, before) = {
            let mut now = self.now();
            let before = now.clone();
            now.open += 1;
            now.live = true;
            now.seen = Observation {
                state: PlaybackState::Opening,
                ..Observation::idle()
            };
            (now.open, before)
        };

        self.commands
            .send(&Command::open(open, url, start))
            .map_err(|detail| {
                // The app did not take it: what it had open is still there.
                *self.now() = before;
                PlaybackError::Open { detail }
            })
    }

    fn tell(&self, telling: Telling) -> Result<(), PlaybackError> {
        let command = Command::telling(&telling).ok_or_else(|| PlaybackError::Command {
            detail: "this device's Player has no such control".to_owned(),
        })?;
        self.commands
            .send(&command)
            .map_err(|detail| PlaybackError::Command { detail })
    }

    fn stop(&self) -> Result<(), PlaybackError> {
        let open = self.now().open;
        self.commands
            .send(&Command::stop(open))
            .map_err(|detail| PlaybackError::Command { detail })?;

        let mut now = self.now();
        now.live = false;
        now.seen = Observation::idle();
        Ok(())
    }

    fn observe(&self) -> Observation {
        self.now().seen.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use host_core::PlaybackState;
    use serde_json::{json, Value};

    use super::*;

    /// The app, remembering what it was told, and able to be gone.
    #[derive(Clone, Default)]
    struct App {
        told: Arc<Mutex<Vec<Value>>>,
        gone: Arc<Mutex<bool>>,
    }

    impl App {
        fn told(&self) -> Vec<Value> {
            self.told.lock().unwrap().clone()
        }

        fn vanish(&self) {
            *self.gone.lock().unwrap() = true;
        }
    }

    impl Commands for App {
        fn send(&self, command: &Command) -> Result<(), String> {
            if *self.gone.lock().unwrap() {
                return Err("the app did not take it".to_owned());
            }
            self.told
                .lock()
                .unwrap()
                .push(serde_json::from_str(&command.to_json()).unwrap());
            Ok(())
        }
    }

    fn player() -> (Media3<App>, App) {
        let app = App::default();
        (Media3::new(app.clone()), app)
    }

    fn url() -> StreamUrl {
        StreamUrl::parse("https://example.test/secret-token/film.mkv").unwrap()
    }

    fn playing(open: u64, position: f64) -> String {
        format!(r#"{{"open":{open},"state":"playing","position":{position}}}"#)
    }

    fn opening() -> Observation {
        Observation {
            state: PlaybackState::Opening,
            ..Observation::idle()
        }
    }

    #[test]
    fn the_picture_is_in_the_window_and_two_controls_are_missing() {
        let (player, _) = player();

        assert_eq!(player.picture(), Picture::InWindow);
        assert_eq!(
            player.lacks(),
            [PlayerControl::Autocrop, PlayerControl::SeekPreview]
        );
    }

    #[test]
    fn an_open_is_opening_at_once_and_until_the_first_report() {
        let (player, app) = player();
        assert_eq!(player.observe(), Observation::idle());

        player.open(&url(), Some(30.0)).unwrap();

        assert_eq!(player.observe(), opening());
        assert_eq!(app.told()[0]["open"], 1);
        assert_eq!(app.told()[0]["start"], 30.0);

        player.report(&playing(1, 30.0));
        assert_eq!(player.observe().position, Some(30.0));
    }

    #[test]
    fn a_report_of_an_older_open_is_dropped() {
        let (player, app) = player();
        player.open(&url(), None).unwrap();
        player.open(&url(), None).unwrap();
        assert_eq!(app.told()[1]["open"], 2);

        player.report(&playing(1, 500.0));
        player.report(&playing(3, 500.0));
        player.report("nonsense");

        assert_eq!(player.observe(), opening());
    }

    #[test]
    fn a_report_after_a_stop_is_dropped() {
        let (player, app) = player();
        player.open(&url(), None).unwrap();
        player.report(&playing(1, 5.0));

        player.stop().unwrap();
        player.report(&playing(1, 6.0));

        assert_eq!(player.observe(), Observation::idle());
        assert_eq!(app.told()[1], json!({"do": "stop", "open": 1}));
    }

    #[test]
    fn a_failures_words_stay_until_a_stop_or_the_next_open() {
        let (player, _) = player();
        player.open(&url(), None).unwrap();
        player.report(r#"{"open":1,"state":"idle","failure":"no decoder"}"#);
        let failed = Observation {
            failure: Some("no decoder".to_owned()),
            ..Observation::idle()
        };

        // What the app says of a player that has given up is not news.
        player.report(r#"{"open":1,"state":"idle"}"#);
        player.report(&playing(1, 1.0));
        assert_eq!(player.observe(), failed);

        player.open(&url(), None).unwrap();
        assert_eq!(player.observe(), opening());

        player.report(r#"{"open":2,"state":"idle","failure":"no decoder"}"#);
        player.stop().unwrap();
        assert_eq!(player.observe(), Observation::idle());
    }

    #[test]
    fn a_telling_is_delivered_and_autocrop_is_refused_without_being_sent() {
        let (player, app) = player();

        player.tell(Telling::Pause(true)).unwrap();
        let refused = player.tell(Telling::Autocrop);

        assert!(matches!(refused, Err(PlaybackError::Command { .. })));
        assert_eq!(app.told(), [json!({"do": "pause", "on": true})]);
    }

    #[test]
    fn what_cannot_be_delivered_is_refused_in_words_that_hold_no_address() {
        let (player, app) = player();
        player.open(&url(), None).unwrap();
        player.report(&playing(1, 5.0));
        app.vanish();

        let told = player.tell(Telling::Pause(true)).unwrap_err();
        let stopped = player.stop().unwrap_err();

        assert_eq!(
            told,
            PlaybackError::Command {
                detail: "the app did not take it".to_owned()
            }
        );
        assert!(matches!(stopped, PlaybackError::Command { .. }));
        // Nothing was let go, so what the app says still counts.
        player.report(&playing(1, 6.0));
        assert_eq!(player.observe().position, Some(6.0));

        let opened = player.open(&url(), None).unwrap_err();
        assert!(matches!(opened, PlaybackError::Open { .. }));
        assert!(!format!("{opened:?}{opened}").contains("secret-token"));
    }

    #[test]
    fn a_refused_open_leaves_what_was_open_as_it_was() {
        let (player, app) = player();
        player.open(&url(), None).unwrap();
        player.report(&playing(1, 5.0));
        app.vanish();

        player.open(&url(), None).unwrap_err();

        assert_eq!(player.observe().position, Some(5.0));
        player.report(&playing(1, 6.0));
        assert_eq!(player.observe().position, Some(6.0));
    }
}
