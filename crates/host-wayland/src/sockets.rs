//! The two sockets the proxy answers on, in a directory of its own.
//!
//! Two, because GTK and mpv are the same process and nothing in their messages
//! says which of them is talking: which door they came through does.

use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

/// What the directories are called, before the process's id.
const PREFIX: &str = "streamingapp-wayland-";
const HOST: &str = "host";
const PLAYER: &str = "player";

pub struct Sockets {
    directory: PathBuf,
    pub host: UnixListener,
    pub player: UnixListener,
}

impl Sockets {
    /// Open both under `runtime`, for the owner alone, having cleared away what
    /// a Host that was killed left there.
    pub fn open(runtime: &Path) -> io::Result<Self> {
        sweep(runtime);

        let directory = runtime.join(format!("{PREFIX}{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&directory)?;
        let listen = |name: &str| {
            let listener = UnixListener::bind(directory.join(name))?;
            listener.set_nonblocking(true)?;
            Ok::<_, io::Error>(listener)
        };
        match (listen(HOST), listen(PLAYER)) {
            (Ok(host), Ok(player)) => Ok(Self {
                directory,
                host,
                player,
            }),
            (Err(error), _) | (_, Err(error)) => {
                let _ = fs::remove_dir_all(&directory);
                Err(error)
            }
        }
    }

    /// What `WAYLAND_DISPLAY` says to reach each: a whole path, which both GTK
    /// and mpv take, so no runtime directory has to agree.
    pub fn host_display(&self) -> PathBuf {
        self.directory.join(HOST)
    }

    pub fn player_display(&self) -> PathBuf {
        self.directory.join(PLAYER)
    }
}

impl Drop for Sockets {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

/// Remove the directories nobody answers in any more. A process does not get to
/// tidy up when it is killed, or when GTK ends it.
fn sweep(runtime: &Path) {
    let Ok(entries) = fs::read_dir(runtime) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(PREFIX);
        if ours && UnixStream::connect(entry.path().join(HOST)).is_err() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn both_doors_answer_and_only_the_owner_reaches_them() {
        let runtime = tempfile::tempdir().unwrap();

        let sockets = Sockets::open(runtime.path()).unwrap();

        assert!(UnixStream::connect(sockets.host_display()).is_ok());
        assert!(UnixStream::connect(sockets.player_display()).is_ok());
        let mode = fs::metadata(&sockets.directory)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn they_are_gone_when_the_host_is_done_with_them() {
        let runtime = tempfile::tempdir().unwrap();

        drop(Sockets::open(runtime.path()).unwrap());

        assert_eq!(fs::read_dir(runtime.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_killed_hosts_leftovers_are_cleared_and_a_living_hosts_are_not() {
        let runtime = tempfile::tempdir().unwrap();
        let dead = runtime.path().join(format!("{PREFIX}1"));
        let living = runtime.path().join(format!("{PREFIX}2"));
        let other = runtime.path().join("somebody-elses");
        for directory in [&dead, &living, &other] {
            fs::create_dir(directory).unwrap();
        }
        drop(UnixListener::bind(dead.join(HOST)).unwrap());
        let _listening = UnixListener::bind(living.join(HOST)).unwrap();

        let _sockets = Sockets::open(runtime.path()).unwrap();

        assert!(!dead.exists());
        assert!(living.exists());
        assert!(other.exists());
    }
}
