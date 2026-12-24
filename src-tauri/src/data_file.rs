//! The Data file on disk (ADR-0055): the shell reads and writes it, and the
//! Host decides what is in it. Not IPC commands and not Actions: the window's
//! own commands are built over these three, and no Remote reaches them.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use host_core::{DataFile, DataFileError, DataSummary, MAX_DATA_FILE_BYTES};
use tauri::{AppHandle, Manager};

use crate::{ipc, paths};

/// The copy of the state before the last import, in the data directory.
const PREVIOUS_FILE: &str = "previous-data.json";

/// Write the Data file to `to`, with the credentials only when asked.
pub fn export(app: &AppHandle, to: &Path, with_credentials: bool) -> Result<(), DataFileError> {
    let file = app
        .state::<ipc::HostHandle>()
        .export_data(with_credentials)?;
    write_private(to, file.as_bytes()).map_err(|error| DataFileError::Unwritable {
        detail: error.kind().to_string(),
    })
}

/// What the file at `from` carries. Nothing is written.
pub fn summary(from: &Path) -> Result<DataSummary, DataFileError> {
    Ok(DataFile::parse(&read(from)?)?.summary())
}

/// Take the file at `from`, tell every client, and answer where the copy of
/// the state before it was left.
pub fn import(app: &AppHandle, from: &Path) -> Result<PathBuf, DataFileError> {
    let file = read(from)?;
    let previous = paths::data_dir(app)
        .map_err(|_| DataFileError::Copy {
            detail: "there is no data directory".to_owned(),
        })?
        .join(PREVIOUS_FILE);
    let snapshot = app
        .state::<ipc::HostHandle>()
        .import_data(&file, |copy| write_private(&previous, copy.as_bytes()))?;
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
fn write_private(to: &Path, bytes: &[u8]) -> io::Result<()> {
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
}
