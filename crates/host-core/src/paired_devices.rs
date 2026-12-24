//! The paired devices, as far as checking a token needs them (#458).
//!
//! The wire server checks a token on every push and every command. Asked of the
//! Host, that check waits for the Host's lock, which a change holds across its
//! network fetch. This holds the two facts the check needs behind a lock of its
//! own.

use std::sync::{Arc, RwLock};

use crate::device::{Device, DeviceId, DeviceToken, TokenDigest};

const POISONED: &str = "nothing panics while holding the paired devices";

/// Each paired Device's id and token digest. A clone is the same list.
///
/// Read-only outside this crate: the Host is the one writer, and writes it from
/// its own state. No `Debug`, so no digest reaches a log by accident.
#[derive(Clone, Default)]
pub struct PairedDevices(Arc<RwLock<Vec<(DeviceId, TokenDigest)>>>);

impl PairedDevices {
    /// The Device `token` was issued to, or nothing once it is revoked.
    pub fn id_for(&self, token: &DeviceToken) -> Option<DeviceId> {
        let digest = token.digest();
        self.0
            .read()
            .expect(POISONED)
            .iter()
            .find(|(_, held)| *held == digest)
            .map(|(id, _)| id.clone())
    }

    /// Hold what the state holds now.
    pub(crate) fn follow(&self, devices: &[Device]) {
        *self.0.write().expect(POISONED) = devices
            .iter()
            .map(|device| (device.id().clone(), device.digest().clone()))
            .collect();
    }
}
