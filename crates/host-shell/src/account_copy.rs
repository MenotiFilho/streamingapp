//! The account's Addon list as it was before this Host's first write to it, in
//! the data directory and readable by the owner alone (ADR-0060 §4). One per
//! Account profile, named by the `_id` Stremio gives its key.

use std::io;
use std::path::PathBuf;

use crate::private_file::write_private;

pub struct DirectoryCopies(pub PathBuf);

impl host_core::AccountCopies for DirectoryCopies {
    fn keep_once(&self, account: &str, list: &[u8]) -> io::Result<()> {
        let to = self.0.join(file_name(account)?);
        if to.try_exists()? {
            return Ok(());
        }
        write_private(&to, list)
    }
}

/// The id is Stremio's text, so it is spelt in hex: it cannot name another
/// place.
fn file_name(account: &str) -> io::Result<String> {
    if account.is_empty() || account.len() > 64 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let hex: String = account.bytes().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("account-addons-{hex}.json"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use host_core::AccountCopies;

    use super::*;

    fn directory(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("account-copy-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn a_copy_is_kept_once_for_each_account() {
        let directory = directory("once");
        let copies = DirectoryCopies(directory.clone());

        copies.keep_once("ab", b"first").unwrap();
        copies.keep_once("ab", b"second").unwrap();
        copies.keep_once("../c", b"other").unwrap();

        let read = |name: &str| fs::read(directory.join(name)).unwrap();
        assert_eq!(read("account-addons-6162.json"), b"first");
        assert_eq!(read("account-addons-2e2e2f63.json"), b"other");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
        fs::remove_dir_all(directory).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_copy_is_its_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let directory = directory("private");

        DirectoryCopies(directory.clone())
            .keep_once("a", b"x")
            .unwrap();

        let mode = fs::metadata(directory.join("account-addons-61.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        fs::remove_dir_all(directory).unwrap();
    }
}
