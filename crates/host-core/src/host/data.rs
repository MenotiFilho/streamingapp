//! Writing and taking a Data file (ADR-0055, ADR-0063 §5).
//!
//! Two stores are written by an import and only one has transactions. So the
//! keys that will move are first set aside under slots of their own and named
//! in the record; then they move; then the store takes everything else, the
//! record with it, at once. That last write is what decides: a Host stopped
//! before it puts the old keys back at its next start.

mod export;
mod plan;

pub(crate) use export::{begin_export, check_export_pin};
pub use export::{ExportReport, ExportSession, PinQuestion};

use super::{tell_player, Host};
use crate::owner_data::{DataFile, DataFileError, Exported};
use crate::profile::{ImportJournal, ProfileRecord};
use crate::secret::{CredentialKind, SecretStore};
use crate::snapshot::Snapshot;
use crate::store::{Replacement, Store, StoreError};
use crate::watch_migrate;
use plan::Plan;

/// What came of an import.
#[derive(Debug, Clone)]
pub struct Imported {
    pub snapshot: Snapshot,
    /// How many of the file's profiles are kept and out of sight until their
    /// account signs in.
    pub hidden: usize,
    /// The data went where what is done signed out stays, apart from the
    /// account.
    pub apart: bool,
}

fn secret_error(kind: CredentialKind) -> DataFileError {
    DataFileError::Secret {
        credential: kind.label(),
    }
}

fn store_error(error: StoreError) -> DataFileError {
    DataFileError::Store {
        detail: error.to_string(),
    }
}

/// What each slot an import writes held before it.
type Before = Vec<(CredentialKind, Option<String>)>;

/// Set a slot to a value, or empty it. Nothing is written that is already so.
fn put(
    secrets: &dyn SecretStore,
    slot: CredentialKind,
    value: Option<&str>,
) -> Result<(), DataFileError> {
    let held = secrets.read(slot).map_err(|_| secret_error(slot))?;
    if held.as_deref() == value {
        return Ok(());
    }
    match value {
        Some(value) => secrets.write(slot, value),
        None => secrets.remove(slot),
    }
    .map_err(|_| secret_error(slot))
}

/// Put back what was held, trying every one.
fn restore(secrets: &dyn SecretStore, before: &Before) -> Result<(), DataFileError> {
    let mut failed = None;
    for (slot, held) in before {
        if put(secrets, *slot, held.as_deref()).is_err() {
            tracing::error!("a credential could not be put back after a failed import");
            failed = Some(slot.label());
        }
    }
    match failed {
        None => Ok(()),
        Some(credential) => Err(DataFileError::CredentialNotRestored { credential }),
    }
}

/// Remove what was set aside, and answer whether all of it went.
fn drop_backups(secrets: &dyn SecretStore, journal: &ImportJournal) -> bool {
    journal
        .slots
        .iter()
        .filter(|(slot, _)| put(secrets, slot.before_import(), None).is_err())
        .count()
        == 0
}

/// Finish what an import that was cut short left: the old keys back where its
/// data was not kept, and the backups gone either way. What cannot be done now
/// stays named in the record for the next time.
pub(super) fn recover_import(
    store: &dyn Store,
    secrets: &dyn SecretStore,
    record: &mut ProfileRecord,
) -> Result<(), StoreError> {
    let Some(journal) = record.importing.clone() else {
        return Ok(());
    };
    if !journal.committed {
        for (slot, held) in &journal.slots {
            let restored = match held {
                // No backup: it was not made, so nothing was moved.
                true => match secrets.read(slot.before_import()) {
                    Ok(Some(old)) => put(secrets, *slot, Some(&old)).is_ok(),
                    Ok(None) => true,
                    Err(_) => false,
                },
                false => put(secrets, *slot, None).is_ok(),
            };
            if !restored {
                tracing::warn!("an import cut short could not be undone yet");
                return Ok(());
            }
        }
    }
    if !drop_backups(secrets, &journal) {
        return Ok(());
    }
    let mut next = record.clone();
    next.importing = None;
    if !journal.committed {
        next.owner_known = journal.owner_known;
    }
    store.write_profiles(&next)?;
    *record = next;
    Ok(())
}

impl Host {
    /// Whether a Stream is on or on its way, which what would replace the data
    /// under it waits for.
    pub(super) fn busy(&self) -> bool {
        self.state.playback().is_live() || self.on_its_way() || self.autoplay.is_some()
    }

    /// Whether something is still being found, read or served again for a
    /// Stream.
    pub(super) fn on_its_way(&self) -> bool {
        self.play_pending() || self.advancing.is_some() || self.looking.is_some() || self.recovering
    }

    /// Take a Data file: all of it, or nothing. `keep_previous` is handed the
    /// Data file of the state about to change, without credentials, and
    /// nothing changes unless it keeps it.
    pub fn import_data(
        &mut self,
        file: &[u8],
        keep_previous: impl FnOnce(&Exported) -> std::io::Result<()>,
    ) -> Result<Imported, DataFileError> {
        let data = DataFile::parse(file)?;
        if self.busy() {
            return Err(DataFileError::Playing);
        }
        if self.closed() {
            return Err(DataFileError::NoProfileOpen);
        }
        recover_import(
            self.store.as_ref(),
            self.secrets.as_ref(),
            &mut self.profiles,
        )
        .map_err(store_error)?;
        if self.profiles.importing.is_some() {
            return Err(DataFileError::Store {
                detail: "an earlier import is unfinished".to_owned(),
            });
        }
        let previous = self.previous_copy(&data)?;
        keep_previous(&previous).map_err(|error| DataFileError::Copy {
            detail: error.kind().to_string(),
        })?;

        let plan = self.plan_import(&data)?;
        let Plan {
            replacement,
            keys,
            record,
            brought,
            switched,
            hidden,
            apart,
        } = plan;
        let counts: (usize, usize) = (
            replacement
                .profiles
                .iter()
                .map(|one| one.addons.len())
                .sum(),
            replacement.profiles.iter().map(|one| one.watch.len()).sum(),
        );
        let imported = (
            replacement.profiles.len(),
            replacement.title_links.len(),
            brought.len(),
        );
        let links = replacement.title_links.clone();
        let keys_moved = self.keep_import(replacement, keys, record.clone())?;
        self.follow_import(record, keys_moved, &brought, switched, links)?;
        tracing::info!(
            addons = counts.0,
            videos = counts.1,
            profiles = imported.0,
            title_links = imported.1,
            credentials = imported.2,
            "a Data file was imported"
        );
        Ok(Imported {
            snapshot: self.snapshot(),
            hidden,
            apart,
        })
    }

    /// Move the keys and the data as one. Answers whether a Stremio key moved.
    fn keep_import(
        &mut self,
        mut replacement: Replacement,
        keys: Vec<(CredentialKind, Option<String>)>,
        record: ProfileRecord,
    ) -> Result<bool, DataFileError> {
        // All read before any is written: a store that cannot answer has
        // nothing to undo.
        let mut moving = Vec::new();
        let mut before: Before = Vec::new();
        for (slot, value) in keys {
            let held = self.secrets.read(slot).map_err(|_| secret_error(slot))?;
            if held != value {
                moving.push((slot, value));
                before.push((slot, held));
            }
        }
        if moving.is_empty() {
            replacement.record = Some(record);
            self.store
                .replace_owner_data(&replacement)
                .map_err(store_error)?;
            return Ok(false);
        }

        let journal = ImportJournal {
            slots: before
                .iter()
                .map(|(slot, held)| (*slot, held.is_some()))
                .collect(),
            owner_known: self.profiles.owner_known,
            committed: false,
        };
        let begun = ProfileRecord {
            owner_known: false,
            importing: Some(journal.clone()),
            ..self.profiles.clone()
        };
        self.store.write_profiles(&begun).map_err(store_error)?;

        let moved = self.move_import_keys(&before, &moving).and_then(|()| {
            replacement.record = Some(ProfileRecord {
                importing: Some(ImportJournal {
                    committed: true,
                    ..journal.clone()
                }),
                ..record.clone()
            });
            self.store
                .replace_owner_data(&replacement)
                .map_err(store_error)
        });
        if let Err(error) = moved {
            // Left named in the record where it cannot be undone, for the next
            // start to try.
            if let Err(not_restored) = restore(self.secrets.as_ref(), &before) {
                self.profiles = begun;
                return Err(not_restored);
            }
            if !drop_backups(self.secrets.as_ref(), &journal)
                || self.store.write_profiles(&self.profiles).is_err()
            {
                self.profiles = begun;
            }
            return Err(error);
        }
        if drop_backups(self.secrets.as_ref(), &journal) {
            if let Err(error) = self.store.write_profiles(&record) {
                tracing::warn!(%error, "the next start ends the import's journal");
            }
        }
        Ok(moving
            .iter()
            .any(|(slot, _)| *slot != CredentialKind::TmdbKey))
    }

    fn move_import_keys(
        &self,
        before: &Before,
        moving: &[(CredentialKind, Option<String>)],
    ) -> Result<(), DataFileError> {
        for (slot, held) in before {
            if let Some(held) = held {
                put(self.secrets.as_ref(), slot.before_import(), Some(held))
                    .map_err(|_| secret_error(*slot))?;
            }
        }
        for (slot, value) in moving {
            put(self.secrets.as_ref(), *slot, value.as_deref())?;
        }
        Ok(())
    }

    /// Bring what is held in memory to what the store now says.
    fn follow_import(
        &mut self,
        record: ProfileRecord,
        keys_moved: bool,
        brought: &[CredentialKind],
        switched: Option<i64>,
        links: Vec<crate::title_link::TitleLink>,
    ) -> Result<(), DataFileError> {
        let open_before = self.profiles.open;
        self.profiles = record;
        for kind in brought {
            self.state.hold(*kind);
        }
        if keys_moved {
            self.note_main_key();
            // As a sign-in does: what was queued belongs to the account before.
            self.sign_ins += 1;
        }
        if keys_moved || open_before != self.profiles.open {
            self.drop_what_was_asked();
            self.addon_sync.leave(open_before);
            self.pulled = Default::default();
            self.shared.titles().protect_library(Vec::new());
        }

        // A Stream left ended or failed goes, as a stop would take it.
        if self.state.playback().has_stream() {
            let _ = self.player.stop();
            self.disarm_preview();
            self.let_go_held_torrent();
            self.released = false;
            self.stream += 1;
            self.cover_picture(0.0);
        }
        self.state.let_go();
        self.load_in_front().map_err(store_error)?;

        self.addon_sync.reset();
        if let Some(profile) = self.profiles.open {
            self.addon_sync.come_back(profile);
        }
        self.queue_addon_sync();
        if let Some(at) = switched {
            self.shared.titles().source_switched(at);
        }
        self.shared.title_links().adopt(links);
        self.revision += 1;
        self.unattended = 0;
        self.note_idle();
        tell_player(self.player.as_ref(), self.state.preferences());
        let preferences = self.state.preferences();
        self.tell_torrent_limits(preferences.stream_buffer(), preferences.torrent_cache());
        if keys_moved {
            if !self.profiles.owner_known {
                self.shared.background().owe_relist();
            }
            self.queue_pull();
        }
        // As at startup: the Titles behind Continue watching are read ahead.
        self.watch_migration_pending = watch_migrate::has_candidates(self.state.watch());
        let now = self.clock.now_millis();
        self.queue_watch_read_ahead(false, now);
        Ok(())
    }
}
