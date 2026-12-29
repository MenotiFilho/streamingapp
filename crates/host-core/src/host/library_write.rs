//! Saving a Title to the account's Library and removing it (#552, ADR-0061).
//!
//! The account's items are read and written back whole, with the change lock
//! released, and nothing is kept of the Library or queued: what the account does
//! not take now is a failure the client is told of.

use serde_json::Value;

use super::account::{account_ids, account_spelling, is_of_title, order_for, Reach, Start};
use super::{profiles, Host};
use crate::action::ActionError;
use crate::background::Owner;
use crate::progress::{TitleStub, WatchProgress};
use crate::request::TitleRef;
use crate::response::Response;
use crate::stremio::SyncError;
use crate::sync::{is_account_safe, merge, merge_for_account, RemoteItem};
use crate::tmdb;

pub(crate) enum Wish {
    Save(TitleStub),
    Remove(TitleRef),
}

impl Wish {
    fn title(&self) -> TitleRef {
        match self {
            Self::Save(stub) => TitleRef {
                r#type: stub.r#type().to_owned(),
                id: stub.id().to_owned(),
            },
            Self::Remove(title) => title.clone(),
        }
    }
}

/// A write planned under the lock, to be made without it.
pub(crate) struct LibraryJob {
    wish: Wish,
    epoch: u64,
    /// Whose it is and what it is made with, where the Host knew the owner when
    /// it was asked.
    planned: Option<(Owner, Start)>,
}

impl Host {
    pub(crate) fn plan_library(&mut self, wish: Wish) -> Result<LibraryJob, ActionError> {
        if self.account().is_none() {
            return Err(ActionError::SyncUnavailable);
        }
        let epoch = self.account_epoch;
        let planned = self.owner().zip(self.begin_sync(epoch));
        Ok(LibraryJob {
            wish,
            epoch,
            planned,
        })
    }
}

/// Make the write. A sign-out or another sign-in meanwhile drops the result,
/// whatever it was.
pub(crate) fn run(mut host: impl Reach, mut job: LibraryJob) -> Result<Response, ActionError> {
    if job.planned.is_none() {
        profiles::identify(&mut host, false);
        job.planned = host.reach(|host| host.owner().zip(host.begin_sync(job.epoch)));
    }
    let written = write(&mut host, &job);
    host.reach(|host| {
        if host.account_epoch != job.epoch {
            return Ok(Response::silent());
        }
        let items = written?;
        host.shared.library().wrote(&items);
        host.library_writes += 1;
        host.revision += 1;
        Ok(Response::changed(vec![host.snapshot()], None))
    })
}

/// Read, decide and write, answering the documents written.
fn write(host: &mut impl Reach, job: &LibraryJob) -> Result<Vec<Value>, ActionError> {
    // No owner known: nothing is written.
    let Some((owner, start)) = &job.planned else {
        return Err(ActionError::Library {
            detail: "Stremio could not be reached; nothing was written".to_owned(),
        });
    };
    let wanted = job.wish.title();
    let (r#type, title) = (wanted.r#type.as_str(), wanted.id.as_str());
    let mut ids = account_ids(start, r#type, title);
    if ids.is_empty() {
        ids.push(title.to_owned());
    }
    let failed = |error: SyncError| ActionError::Library {
        detail: error.to_string(),
    };

    let writes = start.writes();
    let _writing = writes.lock().expect("nothing panics while writing");
    let raw = start
        .stremio
        .library(&start.key, Some(&ids))
        .map_err(failed)?;
    let mut held: Vec<RemoteItem> = raw
        .iter()
        .filter_map(|raw| RemoteItem::parse(raw.clone()).ok())
        .filter(|item| is_of_title(item, r#type, &ids))
        .collect();
    // Read with the time, so that a pause after this is newer than the write.
    let read = host.reach(|host| {
        let held = host
            .stands(owner)
            .then(|| host.watch_of(start.profile))
            .flatten()?;
        Some({
            let watch: Vec<WatchProgress> = held
                .iter()
                .filter(|entry| {
                    let id = entry.title.id();
                    entry.title.r#type() == r#type
                        && (id == title || ids.iter().any(|known| known == id))
                })
                .cloned()
                .collect();
            (watch, host.clock.now_millis())
        })
    });
    // Where the account changed, [`run`] drops this; anywhere else it is told.
    let Some((watch, now)) = read else {
        return Err(ActionError::Library {
            detail: "nothing was written; try again".to_owned(),
        });
    };
    // Oldest first, the IMDb one last of a tie.
    held.sort_by_key(|item| (item.mtime(), tmdb::is_imdb_id(item.id())));

    let items: Vec<RemoteItem> = match &job.wish {
        Wish::Save(stub) => {
            if held.iter().any(RemoteItem::is_saved) {
                Vec::new()
            } else if let Some(mut item) = held.pop() {
                carry(&mut item, &watch, &ids);
                item.set_saved(true, now);
                vec![item]
            } else {
                // A new item goes under IMDb's id, or the Addon's own. One
                // already there, of another type, would be overwritten.
                let id = ids
                    .iter()
                    .find(|id| tmdb::is_imdb_id(id))
                    .map(String::as_str)
                    .or_else(|| (!title.starts_with("tmdb:")).then_some(title))
                    .filter(|id| !raw.iter().any(|raw| raw["_id"] == *id))
                    .ok_or_else(|| ActionError::UnsaveableTitle {
                        title: wanted.clone(),
                    })?;
                vec![created(start, stub, id, &watch, now)]
            }
        }
        Wish::Remove(_) => {
            held.retain(|item| !item.removed());
            let count = held.len() as i64;
            // Stamped apart, so that the one touched last still is.
            (1..)
                .zip(held)
                .map(|(place, mut item)| {
                    carry(&mut item, &watch, &ids);
                    item.set_saved(false, now - (count - place));
                    item
                })
                .collect()
        }
    };
    let items: Vec<Value> = items.into_iter().map(RemoteItem::into_value).collect();
    if !items.is_empty() {
        start
            .stremio
            .put_library(&start.key, &items)
            .map_err(failed)?;
    }
    Ok(items)
}

/// Put the Host's position on an item it is ahead of, where the item's spelling
/// of the Title is known.
fn carry(item: &mut RemoteItem, watch: &[WatchProgress], ids: &[String]) {
    let latest = watch
        .iter()
        .filter(|entry| entry.position.is_some() || entry.watched || entry.dismissed)
        .max_by_key(|entry| entry.updated_at);
    let (Some(latest), Some(spelling)) = (latest, account_spelling(item, ids)) else {
        return;
    };
    let before = item.clone();
    item.carry_progress(latest, &spelling);
    if !is_account_safe(item, Some(&before)) {
        *item = before;
    }
}

/// A new saved item, with the Host's own progress as a push would give it.
fn created(
    start: &Start,
    stub: &TitleStub,
    id: &str,
    watch: &[WatchProgress],
    now: i64,
) -> RemoteItem {
    let mut item = RemoteItem::blank(stub, id, now);
    if !watch.is_empty() {
        // Older than anything the Host holds, so that all of it is pushed.
        item.touch(0);
        let order = order_for(start, watch, id, Some(&item));
        let order = order.as_deref();
        let merged = if tmdb::is_imdb_id(id) {
            merge_for_account(watch, Some(&item), order, id, now)
        } else {
            merge(watch, Some(&item), order, now)
        };
        item = merged.remote.unwrap_or(item);
    }
    item.set_saved(true, now);
    item.watched_now_if_never(now);
    item
}
