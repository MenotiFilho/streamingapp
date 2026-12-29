//! The Data file on disk (ADR-0055): the shell reads and writes it, and the
//! Host decides what is in it. Its commands are the window's own and not
//! Actions, so no Remote reaches them. The page names no path: the system's
//! dialog is opened here, and what it answers stays here.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use host_core::{
    DataFile, DataFileError, DataSummary, ExportReport, ExportSession, Pin, PinQuestion, ProfileId,
    MAX_DATA_FILE_BYTES,
};
use host_shell::{write_private, HostHandle};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

use crate::paths;

/// The copy of the state before the last import, in the data directory.
const PREVIOUS_FILE: &str = "previous-data.json";

/// The file last summarised, held as its bytes: what is imported is what the
/// owner was told of, even if the disk has changed since.
#[derive(Clone, Default)]
pub struct Chosen(Arc<Mutex<Option<Arc<Vec<u8>>>>>);

impl Chosen {
    fn choose(&self, from: &Path) -> Result<DataSummary, DataFileError> {
        self.forget();
        let bytes = read(from)?;
        let summary = DataFile::parse(&bytes)?.summary();
        *self.slot() = Some(Arc::new(bytes));
        Ok(summary)
    }

    fn held(&self) -> Option<Arc<Vec<u8>>> {
        self.slot().clone()
    }

    fn forget(&self) {
        *self.slot() = None;
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Option<Arc<Vec<u8>>>> {
        self.0.lock().expect("nothing panics while holding it")
    }
}

/// The export with the sign-in being asked about: the Host's account of the
/// PINs accepted, never the PINs. Out of its place while one is checked, so that
/// one is checked at a time.
pub struct Exporting<T = ExportSession>(Arc<Mutex<Held<T>>>);

struct Held<T> {
    /// Told apart, so that what was let go of is not put back.
    number: u64,
    session: Option<T>,
}

impl<T> Clone for Exporting<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Exporting<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Held {
            number: 0,
            session: None,
        })))
    }
}

impl<T> Exporting<T> {
    fn begin(&self, session: Option<T>) {
        let mut held = self.slot();
        held.number += 1;
        held.session = session;
    }

    fn take(&self) -> Result<(u64, T), DataFileError> {
        let mut held = self.slot();
        let session = held.session.take().ok_or(DataFileError::CheckRunning)?;
        Ok((held.number, session))
    }

    fn put_back(&self, number: u64, session: T) {
        let mut held = self.slot();
        if held.number == number {
            held.session = Some(session);
        }
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Held<T>> {
        self.0.lock().expect("nothing panics while holding it")
    }
}

/// Begin an export with the sign-in, and answer the PINs to ask.
#[tauri::command]
pub async fn begin_export(
    app: AppHandle,
    exporting: State<'_, Exporting>,
) -> Result<Vec<PinQuestion>, DataFileError> {
    let exporting = exporting.inner().clone();
    blocking(move || {
        exporting.begin(None);
        let session = app.state::<HostHandle>().begin_export()?;
        let questions = session.questions().to_vec();
        exporting.begin(Some(session));
        Ok(questions)
    })
    .await
}

/// Ask Stremio about one profile's PIN, once.
#[tauri::command]
pub async fn check_export_pin(
    app: AppHandle,
    exporting: State<'_, Exporting>,
    profile: ProfileId,
    pin: Pin,
) -> Result<(), DataFileError> {
    let exporting = exporting.inner().clone();
    blocking(move || {
        let (number, mut session) = exporting.take()?;
        let checked = app
            .state::<HostHandle>()
            .check_export_pin(&mut session, profile, pin);
        exporting.put_back(number, session);
        checked
    })
    .await
}

/// Let go of the export being asked about.
#[tauri::command]
pub fn forget_export(exporting: State<'_, Exporting>) {
    exporting.begin(None);
}

/// Ask where to save the Data file and write it there, answering what it left
/// out. `None` where the dialog was closed without choosing.
#[tauri::command]
pub async fn export_data(
    app: AppHandle,
    exporting: State<'_, Exporting>,
    with_credentials: bool,
    date: String,
) -> Result<Option<ExportReport>, DataFileError> {
    let exporting = exporting.inner().clone();
    blocking(move || {
        let dialog = dialog(&app).set_file_name(suggested_name(&date));
        let Some(to) = chosen_path(dialog.blocking_save_file())? else {
            return Ok(None);
        };
        // Taken for this one file, whatever becomes of it.
        let session = match with_credentials {
            true => Some(exporting.take()?.1),
            false => None,
        };
        export(&app, &to, session.as_ref()).map(Some)
    })
    .await
}

/// Ask for a Data file and tell what it carries. `None` where the dialog was
/// closed without choosing.
#[tauri::command]
pub async fn choose_data_file(
    app: AppHandle,
    chosen: State<'_, Chosen>,
) -> Result<Option<DataSummary>, DataFileError> {
    let chosen = chosen.inner().clone();
    blocking(
        move || match chosen_path(dialog(&app).blocking_pick_file())? {
            Some(from) => chosen.choose(&from).map(Some),
            None => Ok(None),
        },
    )
    .await
}

/// What became of the file taken.
#[derive(serde::Serialize)]
pub struct Taken {
    /// Where the copy of the state before it was left.
    previous: String,
    /// The profiles of the file that nobody can reach until a sign-in.
    hidden: usize,
    /// The file's data sits where no account reaches it.
    apart: bool,
}

/// Take the file just summarised. A refusal keeps it, so the owner can ask
/// again.
#[tauri::command]
pub async fn import_data(
    app: AppHandle,
    chosen: State<'_, Chosen>,
) -> Result<Taken, DataFileError> {
    let chosen = chosen.inner().clone();
    blocking(move || {
        let file = chosen.held().ok_or_else(|| DataFileError::Unreadable {
            detail: "no file is chosen".to_owned(),
        })?;
        let taken = import(&app, &file)?;
        chosen.forget();
        Ok(taken)
    })
    .await
}

/// Let go of the file summarised: the owner did not take it.
#[tauri::command]
pub fn forget_data_file(chosen: State<'_, Chosen>) {
    chosen.forget();
}

/// Off the main thread, which the system's dialog needs for itself.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, DataFileError> + Send + 'static,
) -> Result<T, DataFileError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .expect("the work does not panic")
}

/// The system's file dialog, over the Host's window where the platform can.
fn dialog(app: &AppHandle) -> FileDialogBuilder<tauri::Wry> {
    let dialog = app.dialog().file().add_filter("Data file", &["json"]);
    match app.get_webview_window("main") {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    }
}

fn chosen_path(answer: Option<FilePath>) -> Result<Option<PathBuf>, DataFileError> {
    answer
        .map(FilePath::into_path)
        .transpose()
        .map_err(|_| DataFileError::Unreadable {
            detail: "it is not a file on this machine".to_owned(),
        })
}

/// The name the save dialog starts with. The date is the page's, which knows the
/// local one; anything that is not a date is left out.
fn suggested_name(date: &str) -> String {
    let dated = date.len() == 10 && date.chars().all(|c| c.is_ascii_digit() || c == '-');
    if dated {
        format!("streamingapp-data-{date}.json")
    } else {
        "streamingapp-data.json".to_owned()
    }
}

/// Write the Data file to `to`: with the sign-in where an export of it was
/// begun.
fn export(
    app: &AppHandle,
    to: &Path,
    session: Option<&ExportSession>,
) -> Result<ExportReport, DataFileError> {
    let (file, report) = app.state::<HostHandle>().export_data(session)?;
    write_private(to, file.as_bytes()).map_err(|error| DataFileError::Unwritable {
        detail: error.kind().to_string(),
    })?;
    Ok(report)
}

/// Take `file`, tell every client, and answer what became of it.
fn import(app: &AppHandle, file: &[u8]) -> Result<Taken, DataFileError> {
    let previous = paths::data_dir(app)
        .map_err(|_| DataFileError::Copy {
            detail: "there is no data directory".to_owned(),
        })?
        .join(PREVIOUS_FILE);
    let host = app.state::<HostHandle>();
    let imported = host.import_data(file, |copy| write_private(&previous, copy.as_bytes()))?;
    host.publish(&[imported.snapshot]);
    Ok(Taken {
        previous: previous.display().to_string(),
        hidden: imported.hidden,
        apart: imported.apart,
    })
}

/// The file's bytes, never more than one past the bound: enough for the Host
/// to refuse it by its size.
fn read(from: &Path) -> Result<Vec<u8>, DataFileError> {
    let mut bytes = Vec::new();
    File::open(from)
        .and_then(|file| {
            file.take(MAX_DATA_FILE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|error| DataFileError::Unreadable {
            detail: error.kind().to_string(),
        })?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// A directory of this test's own, empty.
    fn directory(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("data-file-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    /// The smallest Data file the Host takes, with one Addon or none.
    fn data_file(app_version: &str) -> String {
        format!(
            r#"{{"kind":"streamingapp/data","format":1,"appVersion":"{app_version}","exportedAt":1,
                "preferences":{{}},"addons":[],"watchProgress":[],"titleLinks":[]}}"#
        )
    }

    #[test]
    fn the_file_taken_is_the_one_summarised_whatever_the_disk_does_next() {
        let directory = directory("chosen");
        let path = directory.join("data.json");
        fs::write(&path, data_file("summarised")).unwrap();
        let chosen = Chosen::default();

        let summary = chosen.choose(&path).unwrap();
        fs::write(&path, data_file("changed since")).unwrap();
        fs::remove_file(&path).unwrap();

        assert_eq!(summary.app_version, "summarised");
        assert_eq!(
            *chosen.held().unwrap(),
            data_file("summarised").into_bytes()
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_refused_or_forgotten_choice_holds_nothing() {
        let directory = directory("refused");
        let good = directory.join("good.json");
        let bad = directory.join("bad.json");
        fs::write(&good, data_file("x")).unwrap();
        fs::write(&bad, b"not a Data file").unwrap();
        let chosen = Chosen::default();

        chosen.choose(&good).unwrap();
        assert_eq!(chosen.choose(&bad), Err(DataFileError::NotOurs));
        assert!(chosen.held().is_none());

        chosen.choose(&good).unwrap();
        chosen.forget();
        assert!(chosen.held().is_none());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_suggested_name_carries_only_a_date() {
        assert_eq!(
            suggested_name("2026-12-24"),
            "streamingapp-data-2026-12-24.json"
        );
        assert_eq!(suggested_name("../../x"), "streamingapp-data.json");
    }

    #[test]
    fn one_pin_is_checked_at_a_time_and_what_was_let_go_of_stays_gone() {
        let exporting = Exporting::<&str>::default();
        exporting.begin(Some("first"));

        let (number, session) = exporting.take().unwrap();
        assert_eq!(exporting.take(), Err(DataFileError::CheckRunning));
        exporting.put_back(number, session);
        let (number, session) = exporting.take().unwrap();
        exporting.begin(None);
        exporting.put_back(number, session);

        assert_eq!(exporting.take(), Err(DataFileError::CheckRunning));
    }
}
