//! Where the account's Addon list, as it was before this Host's first write to
//! it, is kept (ADR-0060 §4). The app shell knows the directory.

use std::collections::HashMap;
use std::io;
use std::sync::Mutex;

pub trait AccountCopies: Send + Sync + 'static {
    /// Keep `list` for the Account profile with this `_id`, readable by its owner
    /// alone. A copy already kept for it stays as it is, and is success.
    fn keep_once(&self, account: &str, list: &[u8]) -> io::Result<()>;
}

/// The seam's in-memory implementation. A copy holds addresses, so `Debug` is
/// not derived.
#[derive(Default)]
pub struct InMemoryAccountCopies {
    kept: Mutex<HashMap<String, Vec<u8>>>,
    failing: Mutex<bool>,
}

impl InMemoryAccountCopies {
    pub fn new() -> Self {
        Self::default()
    }

    /// Refuse to keep anything.
    pub fn failing(&self) -> &Self {
        *self.failing.lock().expect("the fixture is not poisoned") = true;
        self
    }

    pub fn kept(&self, account: &str) -> Option<Vec<u8>> {
        let kept = self.kept.lock().expect("the fixture is not poisoned");
        kept.get(account).cloned()
    }
}

impl AccountCopies for InMemoryAccountCopies {
    fn keep_once(&self, account: &str, list: &[u8]) -> io::Result<()> {
        if *self.failing.lock().expect("the fixture is not poisoned") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut kept = self.kept.lock().expect("the fixture is not poisoned");
        kept.entry(account.to_owned())
            .or_insert_with(|| list.to_vec());
        Ok(())
    }
}
