//! Subtitles are added on a thread of their own.
//!
//! mpv's `sub-add` returns only once the subtitle's server has answered or
//! `network-timeout` has passed, and the Host tells its Player under its change
//! lock (#582). One thread adds them one at a time, so the Tracks land in the
//! order the Addons gave them, and counts the ones mpv gave up on.
//!
//! A `loadfile` or a `stop` aborts the add under way; [`only_for`] makes the
//! ones still waiting do nothing.
//!
//! [`only_for`]: crate::telling::only_for

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use libmpv2::Mpv;

use crate::telling::only_for;

/// One subtitle to add to the file mpv numbers `entry`.
struct Add {
    entry: i64,
    command: (&'static str, Vec<String>),
}

/// The adds mpv gave up on, for the file it numbers `entry`.
#[derive(Default)]
struct Failures {
    entry: i64,
    count: usize,
}

/// The thread, and what it has to say.
pub(crate) struct Adding {
    queue: Option<Sender<Add>>,
    /// Only the last file's failures are kept.
    failed: Arc<Mutex<Failures>>,
    thread: Option<JoinHandle<()>>,
}

impl Adding {
    pub(crate) fn start(mpv: Arc<Mpv>) -> Self {
        let (queue, adds) = mpsc::channel::<Add>();
        let failed = Arc::new(Mutex::new(Failures::default()));
        let counted = failed.clone();
        let thread = thread::spawn(move || {
            for Add { entry, command } in adds {
                let (name, arguments) = only_for(entry, command);
                let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
                if mpv.command(name, &arguments).is_err() {
                    let mut failed = counted.lock().expect("nothing panics while counting");
                    if failed.entry != entry {
                        *failed = Failures { entry, count: 0 };
                    }
                    failed.count += 1;
                }
            }
        });
        Self {
            queue: Some(queue),
            failed,
            thread: Some(thread),
        }
    }

    pub(crate) fn add(&self, entry: i64, command: (&'static str, Vec<String>)) {
        if let Some(queue) = &self.queue {
            // The thread outlives the queue, so it is there to receive.
            let _ = queue.send(Add { entry, command });
        }
    }

    /// How many adds to the file `entry` mpv gave up on.
    pub(crate) fn failed(&self, entry: i64) -> usize {
        let failed = self.failed.lock().expect("nothing panics while counting");
        if failed.entry == entry {
            failed.count
        } else {
            0
        }
    }

    /// Wait for the thread. The caller has told mpv to quit, which aborts the
    /// add under way and refuses the rest.
    ///
    /// Joined although a DNS lookup cannot be aborted: a detached thread would
    /// keep mpv alive past the window it draws in (`wid`).
    pub(crate) fn finish(&mut self) {
        self.queue = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
