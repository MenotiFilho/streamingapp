//! Who the data the Host keeps belongs to (ADR-0063): an Account profile's id,
//! and the one record of the account's profiles the store holds.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::away::Moment;
use crate::secret::CredentialKind;

const MAX_PROFILE_ID: usize = 64;

/// The id a set of data is stored under: an Account profile's `_id`, or the one
/// local profile of a Host no account has given it to.
///
/// Held inline so that it is `Copy`, as the things that carry it are.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProfileId {
    bytes: [u8; MAX_PROFILE_ID],
    len: u8,
}

impl ProfileId {
    /// The local profile. An account's ids are hexadecimal, so none is this.
    pub fn local() -> Self {
        Self::held("local")
    }

    /// Up to 64 printable ASCII characters, none of them a space.
    pub fn parse(id: &str) -> Option<Self> {
        let plain = id.bytes().all(|byte| byte.is_ascii_graphic());
        (plain && !id.is_empty() && id.len() <= MAX_PROFILE_ID).then(|| Self::held(id))
    }

    fn held(id: &str) -> Self {
        let mut bytes = [0; MAX_PROFILE_ID];
        bytes[..id.len()].copy_from_slice(id.as_bytes());
        Self {
            bytes,
            len: id.len() as u8,
        }
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).expect("a profile id is ASCII")
    }
}

impl fmt::Debug for ProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ProfileId({})", self.as_str())
    }
}

impl TryFrom<String> for ProfileId {
    type Error = &'static str;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        Self::parse(&id).ok_or("not a profile id")
    }
}

impl From<ProfileId> for String {
    fn from(id: ProfileId) -> Self {
        id.as_str().to_owned()
    }
}

/// One profile as the account last listed it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountProfile {
    pub id: ProfileId,
    pub name: String,
    pub has_pin: bool,
    pub can_manage_addons: bool,
    pub main: bool,
}

/// What the Host keeps about the account's profiles, read and written whole.
///
/// A profile's data stays under its id whatever this says: one gone from the
/// list is hidden, not erased.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileRecord {
    /// The account's main `_id`, never an e-mail.
    pub account: Option<String>,
    /// Whether Stremio has said whose the key held is.
    pub owner_known: bool,
    /// Whether the local profile's data has gone to an Account profile.
    pub local_adopted: bool,
    pub list: Vec<AccountProfile>,
    /// The Open profile; `None` while nobody has been chosen.
    pub open: Option<ProfileId>,
    /// The profiles that have been opened on this device.
    pub used_here: BTreeSet<ProfileId>,
    /// The profiles whose Addons have been read from the account once.
    pub addons_read: BTreeSet<ProfileId>,
    /// When the TV app was left, or a client last acted since.
    pub left_at: Option<Moment>,
    /// A sign-out that has begun: finished at the next start where it was cut
    /// short.
    pub signing_out: bool,
}

impl Default for ProfileRecord {
    fn default() -> Self {
        Self {
            account: None,
            owner_known: false,
            local_adopted: false,
            list: Vec::new(),
            open: Some(ProfileId::local()),
            used_here: BTreeSet::new(),
            addons_read: BTreeSet::new(),
            left_at: None,
            signing_out: false,
        }
    }
}

impl ProfileRecord {
    /// Where the key of this profile's account calls is held: main's and the
    /// local place's is the signed-in one.
    pub(crate) fn key_of(&self, profile: ProfileId) -> CredentialKind {
        if profile == ProfileId::local() || self.account.as_deref() == Some(profile.as_str()) {
            CredentialKind::StremioAuthKey
        } else {
            CredentialKind::ProfileAuthKey(profile)
        }
    }

    /// Every profile a key of its own may be held for. The secret store cannot
    /// be listed.
    pub(crate) fn key_holders(&self) -> BTreeSet<ProfileId> {
        let mut ids: BTreeSet<ProfileId> = self.list.iter().map(|profile| profile.id).collect();
        ids.extend(self.used_here.iter().copied());
        ids.extend(self.open);
        ids.remove(&ProfileId::local());
        ids
    }

    /// Every slot a key of the account may be in: the signed-in one first.
    pub(crate) fn key_slots(&self) -> Vec<CredentialKind> {
        let profiles = self.key_holders().into_iter();
        std::iter::once(CredentialKind::StremioAuthKey)
            .chain(profiles.map(CredentialKind::ProfileAuthKey))
            .collect()
    }
}

// Counts only: names and the account id are in here.
impl fmt::Debug for ProfileRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProfileRecord")
            .field("profiles", &self.list.len())
            .field("open", &self.open.is_some())
            .finish_non_exhaustive()
    }
}
