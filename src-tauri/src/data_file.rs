//! The Data file on disk (ADR-0055): the shell reads and writes it, and the
//! Host decides what is in it. Its commands are the window's own and not
//! Actions, so no Remote reaches them. The page names no path: the system's
//! dialog is opened here, and what it answers stays here.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use host_core::{DataFile, DataFileError, DataSummary, MAX_DATA_FILE_BYTES};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

use crate::{ipc, paths};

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

/// Ask where to save the Data file and write it there. `false` where the dialog
/// was closed without choosing.
#[tauri::command]
pub async fn export_data(
    app: AppHandle,
    with_credentials: bool,
    date: String,
) -> Result<bool, DataFileError> {
    blocking(move || {
        let dialog = dialog(&app).set_file_name(suggested_name(&date));
        match chosen_path(dialog.blocking_save_file())? {
            Some(to) => export(&app, &to, with_credentials).map(|()| true),
            None => Ok(false),
        }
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

/// Take the file just summarised, and answer where the copy of the state before
/// it was left. A refusal keeps it, so the owner can ask again.
#[tauri::command]
pub async fn import_data(
    app: AppHandle,
    chosen: State<'_, Chosen>,
) -> Result<String, DataFileError> {
    let chosen = chosen.inner().clone();
    blocking(move || {
        let file = chosen.held().ok_or_else(|| DataFileError::Unreadable {
            detail: "no file is chosen".to_owned(),
        })?;
        let previous = import(&app, &file)?;
        chosen.forget();
        Ok(previous.display().to_string())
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

/// Write the Data file to `to`, with the credentials only when asked.
fn export(app: &AppHandle, to: &Path, with_credentials: bool) -> Result<(), DataFileError> {
    let file = app
        .state::<ipc::HostHandle>()
        .export_data(with_credentials)?;
    write_private(to, file.as_bytes()).map_err(|error| DataFileError::Unwritable {
        detail: error.kind().to_string(),
    })
}

/// Take `file`, tell every client, and answer where the copy of the state before
/// it was left.
fn import(app: &AppHandle, file: &[u8]) -> Result<PathBuf, DataFileError> {
    let previous = paths::data_dir(app)
        .map_err(|_| DataFileError::Copy {
            detail: "there is no data directory".to_owned(),
        })?
        .join(PREVIOUS_FILE);
    let snapshot = app
        .state::<ipc::HostHandle>()
        .import_data(file, |copy| write_private(&previous, copy.as_bytes()))?;
    ipc::publish(app, &[snapshot]);
    Ok(previous)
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

/// Put `bytes` at `to`, readable by the owner alone from the first byte, by way
/// of a file beside it: a failure leaves what was there.
pub(crate) fn write_private(to: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = to.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let temporary = to.with_file_name(format!(
        ".{}.{}.part",
        name.to_string_lossy(),
        std::process::id()
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    let written = options
        .open(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, to));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of this test's own, empty.
    fn directory(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("data-file-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn names(directory: &Path) -> Vec<String> {
        fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_written_file_replaces_the_one_before_and_leaves_nothing_beside_it() {
        let directory = directory("replaces");
        let path = directory.join("data.json");
        fs::write(&path, b"before").unwrap();

        write_private(&path, b"after").unwrap();

        assert_eq!(read(&path).unwrap(), b"after");
        assert_eq!(names(&directory), ["data.json"]);
        fs::remove_dir_all(directory).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_written_file_is_its_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let directory = directory("private");
        let path = directory.join("data.json");

        write_private(&path, b"x").unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_write_that_fails_leaves_no_file_behind() {
        let directory = directory("fails");
        // A directory is not something a file can be renamed over.
        let path = directory.join("taken");
        fs::create_dir(&path).unwrap();

        assert!(write_private(&path, b"x").is_err());

        assert_eq!(names(&directory), ["taken"]);
        fs::remove_dir_all(directory).unwrap();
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
}
