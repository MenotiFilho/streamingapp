//! When Watch progress is read from the account beyond start and sign-in: a
//! Title that was opened, and the app coming back to the front (#554,
//! ADR-0061 §4).

use std::collections::HashMap;

use super::account::{account_ids, is_of_title, orders_for, Reach};
use super::Host;
use crate::background::SyncJob;
use crate::request::TitleRef;
use crate::sync::RemoteItem;

/// How often one Title, or everything, is asked about.
const AGAIN_AFTER_MILLIS: u64 = 60_000;

/// When each pull was last started, whether or not the account answered. Only
/// the last minute's is kept.
#[derive(Debug, Default)]
pub(super) struct Pulled {
    all: Option<i64>,
    titles: HashMap<(String, String), i64>,
}

impl Pulled {
    /// Either side of `now`: a clock set back must not stop the pulls.
    fn recently(at: i64, now: i64) -> bool {
        at.abs_diff(now) < AGAIN_AFTER_MILLIS
    }

    fn all_due(&self, now: i64) -> bool {
        !self.all.is_some_and(|at| Self::recently(at, now))
    }

    fn title_due(&self, title: &TitleRef, now: i64) -> bool {
        let key = (title.r#type.clone(), title.id.clone());
        self.all_due(now)
            && !self
                .titles
                .get(&key)
                .is_some_and(|at| Self::recently(*at, now))
    }

    fn title(&mut self, title: TitleRef, now: i64) {
        self.titles.retain(|_, at| Self::recently(*at, now));
        self.titles.insert((title.r#type, title.id), now);
    }
}

impl Host {
    /// The app is in front again: everything is owed a pull, when it is due.
    /// The windowed Host says so through [`crate::HostDoor::came_back`].
    pub fn came_back(&mut self) {
        self.background
            .lock()
            .expect("the background queue is not poisoned")
            .came_back();
    }

    /// The next pull worth making. With no account nothing is, and nothing is
    /// remembered as asked.
    pub(crate) fn take_pull(&mut self) -> Option<SyncJob> {
        let queue = self.background.clone();
        let locked = || queue.lock().expect("the background queue is not poisoned");
        if !locked().owes_a_pull() {
            return None;
        }
        // Read with the queue free: the secret store can be slow, and the
        // window's own thread takes this lock in `came_back`.
        let held = self.account().is_some();
        let mut queue = locked();
        let now = self.clock.now_millis();
        let epoch = self.account_epoch;

        // Start's and a sign-in's are always made; coming back's only when due.
        let asked = queue.take_pull();
        let returned = queue.take_return();
        if let Some(job) = asked {
            if held {
                self.pulled.all = Some(now);
            }
            return Some(job);
        }
        if returned && held && self.pulled.all_due(now) {
            self.pulled.all = Some(now);
            return Some(SyncJob::Pull { epoch });
        }
        while let Some(title) = queue.take_title_pull() {
            if held && self.pulled.title_due(&title, now) {
                self.pulled.title(title.clone(), now);
                return Some(SyncJob::TitlePull { epoch, title });
            }
        }
        None
    }

    fn commit_title_pull(
        &mut self,
        epoch: u64,
        start: &super::account::Start,
        parsed: &[RemoteItem],
        orders: &HashMap<String, Vec<String>>,
    ) -> bool {
        if self.account_epoch != epoch {
            return false;
        }
        let mut moved = self.merge_pulled(start, parsed, orders);
        moved |= start.view.moved();
        if moved {
            self.revision += 1;
        }
        moved
    }
}

/// Read one Title's items and merge them, answering whether anything moved. It
/// writes nothing, so it does not wait for whatever is writing to the account.
pub(super) fn run_title_pull(host: &mut impl Reach, epoch: u64, title: &TitleRef) -> bool {
    let Some(start) = host.reach(|host| host.begin_sync(epoch)) else {
        return false;
    };
    let (r#type, title) = (title.r#type.as_str(), title.id.as_str());
    let mut ids = account_ids(&start, r#type, title);
    if ids.is_empty() {
        ids.push(title.to_owned());
    }
    let Ok(items) = start.stremio.library(&start.key, Some(&ids)) else {
        return false;
    };
    let parsed: Vec<RemoteItem> = items
        .into_iter()
        .filter_map(|raw| RemoteItem::parse(raw).ok())
        .filter(|item| is_of_title(item, r#type, &ids))
        .collect();
    let orders = orders_for(&start, &parsed);

    host.reach(|host| host.commit_title_pull(epoch, &start, &parsed, &orders))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_minutes_titles_are_remembered() {
        let title = |id: &str| TitleRef {
            r#type: "movie".to_owned(),
            id: id.to_owned(),
        };
        let mut pulled = Pulled::default();
        pulled.title(title("tt1"), 0);
        pulled.title(title("tt2"), 30_000);

        pulled.title(title("tt3"), 60_000);

        assert_eq!(pulled.titles.len(), 2);
        assert!(pulled.title_due(&title("tt1"), 60_000));
        assert!(!pulled.title_due(&title("tt2"), 60_000));
    }
}
