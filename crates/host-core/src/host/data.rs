//! Writing and taking a Data file (ADR-0055).
//!
//! Two stores are written by an import and only one has transactions. The
//! credentials go first, because putting two values back is something that can
//! be done, and then the store takes everything else at once.

use super::{tell_player, Host};
use crate::owner_data::{
    new_links, newer_watch, write, DataFile, DataFileError, Exported, Holding,
};
use crate::profile::ProfileRecord;
use crate::secret::CredentialKind;
use crate::snapshot::Snapshot;
use crate::store::{ProfileData, Replacement};
use crate::watch_migrate;

/// What was held under each credential before an import wrote over it.
type Before = Vec<(CredentialKind, Option<String>)>;

fn secret_error(kind: CredentialKind) -> DataFileError {
    DataFileError::Secret {
        credential: kind.label(),
    }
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

    /// The Data file of what the Host holds. The secret store is read only
    /// when the owner asked for the credentials.
    pub fn export_data(&self, with_credentials: bool) -> Result<Exported, DataFileError> {
        if self.closed() {
            return Err(DataFileError::NoProfileOpen);
        }
        let mut credentials = Vec::new();
        if with_credentials {
            for kind in [CredentialKind::TmdbKey, CredentialKind::StremioAuthKey] {
                let held = self.secrets.read(kind).map_err(|_| secret_error(kind))?;
                credentials.extend(held.map(|value| (kind, value)));
            }
        }
        let exported = {
            let links = self.shared.title_links();
            write(Holding {
                app_version: self.version.as_deref().unwrap_or_default(),
                exported_at: self.clock.now_millis(),
                preferences: self.state.preferences(),
                addons: self.state.addons(),
                watch: self.state.watch(),
                title_links: links.as_slice(),
                credentials: &credentials,
            })?
        };
        tracing::info!(
            addons = self.state.addons().len(),
            videos = self.state.watch().len(),
            credentials = credentials.len(),
            "a Data file was written"
        );
        Ok(exported)
    }

    /// Take a Data file: all of it, or nothing. `keep_previous` is handed the
    /// Data file of the state about to change, without credentials, and
    /// nothing changes unless it keeps it.
    pub fn import_data(
        &mut self,
        file: &[u8],
        keep_previous: impl FnOnce(&Exported) -> std::io::Result<()>,
    ) -> Result<Snapshot, DataFileError> {
        let data = DataFile::parse(file)?;
        if self.busy() {
            return Err(DataFileError::Playing);
        }
        // With none open this refuses, so nothing is taken either.
        let previous = self.export_data(false)?;
        keep_previous(&previous).map_err(|error| DataFileError::Copy {
            detail: error.kind().to_string(),
        })?;

        let winners = newer_watch(self.state.watch(), &data.watch);
        let links = new_links(self.shared.title_links().as_slice(), &data.title_links);
        let mut next = self.state.clone();
        next.import(data.preferences, data.addons, &winners);
        for (kind, _) in &data.credentials {
            next.hold(*kind);
        }
        // The file's preferences replace this Host's, and not its record of when
        // the Titles it keeps became stale (ADR-0054).
        let switched = (next.metadata_source() != self.state.metadata_source())
            .then(|| self.clock.now_millis());
        if let Some(at) = switched.or_else(|| self.state.preferences().metadata_source_changed_at())
        {
            next.metadata_source_changed(at);
        }
        let imported = (next.addons().len(), winners.len());
        let replacement = Replacement {
            device: next.preferences().clone(),
            profiles: vec![ProfileData {
                profile: self.data_profile(),
                preferences: next.preferences().clone(),
                addons: next.addons().to_vec(),
                watch: winners,
            }],
            title_links: links,
        };

        // What was last synced is not what the file holds: the next sync is a
        // first one. Forgotten before anything moves, which is safe either way.
        self.store
            .write_synced_addons(None)
            .map_err(|error| DataFileError::Store {
                detail: error.to_string(),
            })?;
        // Another key may be another account's: nothing is written to it until
        // Stremio says whose it is, and that is recorded before the key is.
        let new_key = data.credentials.iter().any(|(kind, value)| {
            *kind == CredentialKind::StremioAuthKey
                && !matches!(self.secrets.read(*kind), Ok(Some(held)) if held == *value)
        });
        if new_key && self.profiles.owner_known {
            let next = ProfileRecord {
                owner_known: false,
                ..self.profiles.clone()
            };
            self.store
                .write_profiles(&next)
                .map_err(|error| DataFileError::Store {
                    detail: error.to_string(),
                })?;
            self.profiles = next;
        }
        let before = self.keep_credentials(&data.credentials)?;
        if let Err(error) = self.store.replace_owner_data(&replacement) {
            self.restore_credentials(&before)?;
            return Err(DataFileError::Store {
                detail: error.to_string(),
            });
        }
        // The file signs in again: a sign-out left unfinished would take its
        // key at the next start.
        let signs_in = data
            .credentials
            .iter()
            .any(|(kind, _)| *kind == CredentialKind::StremioAuthKey);
        if signs_in && self.profiles.signing_out {
            let kept = ProfileRecord {
                signing_out: false,
                ..self.profiles.clone()
            };
            match self.store.write_profiles(&kept) {
                Ok(()) => self.profiles = kept,
                Err(_) => tracing::warn!("the next start ends the sign-out, not the import"),
            }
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
        tracing::info!(
            addons = imported.0,
            videos = imported.1,
            title_links = replacement.title_links.len(),
            credentials = data.credentials.len(),
            "a Data file was imported"
        );
        self.state = next;
        self.addon_sync.reset();
        self.queue_addon_sync();
        if let Some(at) = switched {
            self.shared.titles().source_switched(at);
        }
        self.shared.title_links().adopt(replacement.title_links);
        self.revision += 1;
        self.unattended = 0;
        self.note_idle();
        tell_player(self.player.as_ref(), self.state.preferences());
        let preferences = self.state.preferences();
        self.tell_torrent_limits(preferences.stream_buffer(), preferences.torrent_cache());
        if new_key {
            // As a sign-in does: what was queued belongs to the account before.
            self.account_epoch += 1;
            self.sign_ins += 1;
            self.library_writes += 1;
            self.pulled = Default::default();
            self.shared
                .background()
                .clear_sync(|owner| self.stands(owner));
            self.shared.library().clear();
            self.shared.titles().protect_library(Vec::new());
            self.queue_pull();
        }
        // As at startup: the Titles behind Continue watching are read ahead.
        self.watch_migration_pending = watch_migrate::has_candidates(self.state.watch());
        let now = self.clock.now_millis();
        self.queue_watch_read_ahead(false, now);
        Ok(self.snapshot())
    }

    /// Write the file's credentials, answering what they replaced. On a
    /// failure the ones already written are put back.
    fn keep_credentials(
        &self,
        credentials: &[(CredentialKind, String)],
    ) -> Result<Before, DataFileError> {
        // All read before any is written: a store that cannot answer has
        // nothing to undo.
        let before = credentials
            .iter()
            .map(|(kind, _)| {
                let held = self.secrets.read(*kind).map_err(|_| secret_error(*kind))?;
                Ok((*kind, held))
            })
            .collect::<Result<Before, DataFileError>>()?;
        for (written, (kind, value)) in credentials.iter().enumerate() {
            if self.secrets.write(*kind, value).is_err() {
                self.restore_credentials(&before[..written])?;
                return Err(secret_error(*kind));
            }
        }
        Ok(before)
    }

    /// Put back what was held, trying every one.
    fn restore_credentials(
        &self,
        before: &[(CredentialKind, Option<String>)],
    ) -> Result<(), DataFileError> {
        let mut failed = None;
        for (kind, held) in before {
            let restored = match held {
                Some(value) => self.secrets.write(*kind, value),
                None => self.secrets.remove(*kind),
            };
            if restored.is_err() {
                tracing::error!("a credential could not be put back after a failed import");
                failed = Some(kind.label());
            }
        }
        match failed {
            None => Ok(()),
            Some(credential) => Err(DataFileError::CredentialNotRestored { credential }),
        }
    }
}
