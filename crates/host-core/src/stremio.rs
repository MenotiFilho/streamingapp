//! The seam Stremio's account API is reached through (#30), and the fake tests
//! drive it with.
//!
//! The account API is JSON over POST, which [`crate::Fetcher`] — GET-only, and
//! meant for Addons — is not, so this is a seam of its own rather than a widening
//! of that one. It speaks in the shapes the Host needs: sign in and get an
//! `authKey` back, read library items, write library items. The documents are
//! kept as [`serde_json::Value`]: they belong to Stremio, carry fields this Host
//! has no use for, and must be written back with those fields intact.
//!
//! A Host built without one of these never calls Stremio, which is what "sync is
//! off by default and nothing depends on it" means in types.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Mutex;

use serde_json::Value;

use crate::profile::ProfileId;
use crate::secret::Pin;

/// One entry in the account's `datastoreMeta` index: the library item's `_id`
/// and the server's mtime in milliseconds since the Unix epoch.
///
/// The index is the diff: a cached document whose mtime still matches needs no
/// `datastoreGet` at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryMeta {
    pub id: String,
    pub mtime: i64,
}

/// Where the Host talks to Stremio's account service.
pub trait StremioApi: Send + Sync + 'static {
    /// Sign in, and get the `authKey` the account's later requests carry.
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError>;

    /// Library items — every one when `ids` is `None`, else those with these
    /// `_id`s (a Title's id is its library item's).
    fn library(&self, auth_key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError>;

    /// The account's `libraryItem` index: one `_id` and mtime per document,
    /// including tombstones. This is what makes a later read a diff.
    fn library_meta(&self, auth_key: &str) -> Result<Vec<LibraryMeta>, SyncError>;

    /// Write library items, each replacing the item with its `_id`.
    fn put_library(&self, auth_key: &str, items: &[Value]) -> Result<(), SyncError>;

    /// Ask for a code the owner approves on Stremio's page (ADR-0059 §1).
    fn create_code(&self) -> Result<SignInCode, SyncError>;

    /// Whether the code was approved. Stremio gives one answer for "not yet"
    /// and for a dead code, so both are [`CodeRead::NotYet`].
    fn read_code(&self, code: &str) -> Result<CodeRead, SyncError>;

    /// Who the key is for, and whether that profile may change Addons.
    fn user(&self, auth_key: &str) -> Result<AccountUser, SyncError>;

    /// The account's Addon list, each entry as it came (ADR-0060).
    fn addon_collection(&self, auth_key: &str) -> Result<Vec<Value>, SyncError>;

    /// Replace the account's whole Addon list.
    fn set_addon_collection(&self, auth_key: &str, entries: &[Value]) -> Result<(), SyncError>;

    /// The account's profiles, as any of its keys may read them. A Stremio
    /// that knows none refuses, so a caller keeps the list it has.
    fn profiles(&self, _auth_key: &str) -> Result<ProfileList, SyncError> {
        Err(SyncError::Refused {
            detail: "profiles are not offered".to_owned(),
        })
    }

    /// Enter a profile, with the main profile's key and `pin` where it has one.
    fn authenticate_profile(
        &self,
        _main_key: &str,
        _profile_id: ProfileId,
        _pin: Option<&Pin>,
    ) -> Result<ProfileSession, ProfileAuthError> {
        Err(ProfileAuthError::Refused)
    }
}

/// The account's profiles, as one read found them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileList {
    /// The main profile: the asking key's `parent_id`, else its own `_id`.
    pub main: ProfileId,
    /// Whose key asked.
    pub key_of: ProfileId,
    /// The account's own picture as Stremio wrote it, where its own key asked.
    pub account_avatar: Option<String>,
    pub profiles: Vec<ListedProfile>,
}

impl ProfileList {
    /// An additional profile's key lists profiles but cannot enter any: only
    /// main's switches.
    pub fn asked_by_additional_profile(&self) -> bool {
        self.key_of != self.main
    }
}

/// One entry of the list. Stremio may leave out any of it; `None` is unsaid.
#[derive(Clone, PartialEq, Eq)]
pub struct ListedProfile {
    pub id: ProfileId,
    pub name: Option<String>,
    /// Read it through [`ListedProfile::asks_pin`].
    pub has_pin: Option<bool>,
    pub can_manage_addons: Option<bool>,
    /// The address of the picture, where the profile has one.
    pub picture: Option<String>,
}

impl ListedProfile {
    /// Unsaid counts as having one: a profile is not opened on a guess.
    pub fn asks_pin(&self) -> bool {
        self.has_pin != Some(false)
    }
}

// The name is about a person.
impl fmt::Debug for ListedProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListedProfile")
            .field("id", &self.id)
            .field("has_pin", &self.has_pin)
            .field("can_manage_addons", &self.can_manage_addons)
            .finish_non_exhaustive()
    }
}

/// A profile entered: its own key, and whose it is.
#[derive(Clone, PartialEq, Eq)]
pub struct ProfileSession {
    pub auth_key: String,
    pub user: AccountUser,
}

impl fmt::Debug for ProfileSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProfileSession")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// Why a profile was not entered. It carries nothing Stremio said, which might
/// repeat the PIN or the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProfileAuthError {
    /// Stremio answered, with something other than the profile's key.
    #[error("Stremio did not let this profile in")]
    Refused,
    #[error("Stremio could not be reached")]
    Unreachable,
}

/// A profile of [`FixtureStremio`]'s account.
#[derive(Clone)]
pub struct FixtureProfile {
    listed: ListedProfile,
    pin: Option<Pin>,
}

impl FixtureProfile {
    /// Unnamed, without a PIN, allowed to manage Addons.
    pub fn new(id: &str) -> Self {
        let mut profile = Self::unsaid(id);
        profile.listed.has_pin = Some(false);
        profile.listed.can_manage_addons = Some(true);
        profile
    }

    /// An entry that carries nothing but its id.
    pub fn unsaid(id: &str) -> Self {
        Self {
            listed: ListedProfile {
                id: ProfileId::parse(id).expect("a fixture's profile id"),
                name: None,
                has_pin: None,
                can_manage_addons: None,
                picture: None,
            },
            pin: None,
        }
    }

    pub fn named(mut self, name: &str) -> Self {
        self.listed.name = Some(name.to_owned());
        self
    }

    pub fn pin(mut self, pin: &str) -> Self {
        self.listed.has_pin = Some(true);
        self.pin = Some(Pin::new(pin));
        self
    }

    pub fn pictured(mut self, address: &str) -> Self {
        self.listed.picture = Some(address.to_owned());
        self
    }

    pub fn read_only(mut self) -> Self {
        self.listed.can_manage_addons = Some(false);
        self
    }
}

/// The fixture's profiles, their data and the keys entering them gave out.
#[derive(Default)]
struct Profiles {
    listed: Vec<FixtureProfile>,
    /// Data of the additional profiles; main's is the account's own.
    libraries: HashMap<ProfileId, Vec<Value>>,
    addons: HashMap<ProfileId, Vec<Value>>,
    /// Each key given out, and whose it is.
    keys: Vec<(String, ProfileId)>,
    given: usize,
    revoked: HashSet<String>,
    main_key_dead: bool,
    offline: bool,
}

/// What the Host needs of `getUser`. Only the first two decide anything; the
/// rest is what Settings shows, as it came and each of them optional.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountUser {
    /// The user's `_id`: never the e-mail or an address.
    pub id: String,
    pub can_manage_addons: bool,
    pub email: Option<String>,
    pub avatar: Option<String>,
    /// `premiumPrefs.userProfiles[<_id>].name`.
    pub profile_name: Option<String>,
    /// The key is for a profile under another account (`parent_id`).
    pub additional_profile: bool,
    /// That account's main `_id`.
    pub main_id: Option<String>,
}

impl fmt::Debug for AccountUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountUser")
            .field("id", &self.id)
            .field("can_manage_addons", &self.can_manage_addons)
            .field("additional_profile", &self.additional_profile)
            .finish_non_exhaustive()
    }
}

/// A code Stremio issued, and the page where it is approved.
///
/// A secret while it lives: whoever holds it can ask for the key (ADR-0059 §2).
#[derive(Clone, PartialEq, Eq)]
pub struct SignInCode {
    pub code: String,
    pub link: String,
}

impl fmt::Debug for SignInCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SignInCode([REDACTED])")
    }
}

/// What reading a code answered.
#[derive(Clone, PartialEq, Eq)]
pub enum CodeRead {
    /// The `authKey` the account's later requests carry.
    Approved(String),
    NotYet,
}

impl fmt::Debug for CodeRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Approved(_) => "Approved([REDACTED])",
            Self::NotYet => "NotYet",
        })
    }
}

/// Why Stremio did not do what was asked of it, in the Host's own terms.
///
/// The detail never carries what was sent: a password or an `authKey` in an error
/// message would be a credential in a place a client reads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SyncError {
    #[error("Stremio could not be reached: {detail}")]
    Unreachable { detail: String },
    #[error("Stremio refused the request: {detail}")]
    Refused { detail: String },
    #[error("Stremio answered with something that is not what was asked for: {detail}")]
    Malformed { detail: String },
}

/// A [`StremioApi`] that answers from what it was given, and records what it was
/// asked.
///
/// A real call is never made from a test: an account that was not set up refuses
/// the sign-in, and `calls` is what proves a Host with sync off asked nothing.
#[derive(Default)]
pub struct FixtureStremio {
    profiles: Mutex<Profiles>,
    account: Option<(String, String, String)>,
    library: Mutex<Vec<Value>>,
    failing: Mutex<bool>,
    expired: Mutex<bool>,
    calls: Mutex<Vec<String>>,
    keys_seen: Mutex<Vec<String>>,
    library_ids: Mutex<Vec<Option<Vec<String>>>>,
    codes: Mutex<CodeScript>,
    addons: Mutex<AddonList>,
    no_addons: Mutex<bool>,
    user: Mutex<Option<String>>,
    read_only: Mutex<bool>,
    described: Mutex<Described>,
    user_refusal: Mutex<Option<String>>,
    refusing_writes: Mutex<bool>,
}

// It holds a password, keys and PINs.
impl fmt::Debug for FixtureStremio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FixtureStremio").finish_non_exhaustive()
    }
}

/// What [`FixtureStremio`]'s `getUser` says of the person.
#[derive(Default)]
struct Described {
    email: Option<String>,
    avatar: Option<String>,
    profile_name: Option<String>,
    additional_profile: bool,
}

impl fmt::Debug for Described {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Described([REDACTED])")
    }
}

/// How [`FixtureStremio`] answers sign-in by code.
#[derive(Debug, Default)]
struct CodeScript {
    created: usize,
    reads: Vec<String>,
    /// The read, counted from 1, at which the code is approved; `None` never.
    approve_on: Option<usize>,
    unreachable_reads: usize,
}

/// The fixture's Addon list: entries hold addresses, so `Debug` counts them.
#[derive(Default)]
struct AddonList(Vec<Value>);

impl std::fmt::Debug for AddonList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AddonList({} entries)", self.0.len())
    }
}

impl FixtureStremio {
    pub fn new() -> Self {
        Self::default()
    }

    /// An account that signs in with `email` and `password`, and hands back
    /// `auth_key`.
    pub fn with_account(mut self, email: &str, password: &str, auth_key: &str) -> Self {
        self.account = Some((email.to_owned(), password.to_owned(), auth_key.to_owned()));
        self
    }

    /// Library items the account already holds.
    pub fn holding(self, items: Vec<Value>) -> Self {
        *self.library.lock().expect("the fixture is not poisoned") = items;
        self
    }

    /// Make every call with a key fail, as a Stremio that is down.
    pub fn failing_library(&self) -> &Self {
        *self.failing.lock().expect("the fixture is not poisoned") = true;
        self
    }

    /// Make every library call answer the API's expired-session refusal.
    pub fn expiring_session(&self) -> &Self {
        *self.expired.lock().expect("the fixture is not poisoned") = true;
        self
    }

    /// Replace the account's items, as another Stremio client would between two
    /// reads. The mtimes in the documents are the index's mtimes.
    pub fn replace_library(&self, items: Vec<Value>) {
        *self.library.lock().expect("the fixture is not poisoned") = items;
    }

    /// Every call made, by name, in order.
    pub fn calls(&self) -> Vec<String> {
        self.calls
            .lock()
            .expect("the fixture is not poisoned")
            .clone()
    }

    /// The library items as they stand now — what a later read would give.
    pub fn stored(&self) -> Vec<Value> {
        self.library
            .lock()
            .expect("the fixture is not poisoned")
            .clone()
    }

    /// Every `authKey` a call carried.
    pub fn keys_seen(&self) -> Vec<String> {
        self.keys_seen
            .lock()
            .expect("the fixture is not poisoned")
            .clone()
    }

    /// The ids each `library` call asked for, in order; `None` is the full read.
    pub fn library_ids(&self) -> Vec<Option<Vec<String>>> {
        self.library_ids
            .lock()
            .expect("the fixture is not poisoned")
            .clone()
    }

    /// Approve on the `nth` read of a code, counted from 1; never, by default.
    pub fn approving_on(self, nth: usize) -> Self {
        self.codes().approve_on = Some(nth);
        self
    }

    /// Make the first `reads` reads of a code fail, as a network that is down.
    pub fn unreachable_for(self, reads: usize) -> Self {
        self.codes().unreachable_reads = reads;
        self
    }

    /// The code of each read, in order.
    pub fn codes_read(&self) -> Vec<String> {
        self.codes().reads.clone()
    }

    fn codes(&self) -> std::sync::MutexGuard<'_, CodeScript> {
        self.codes.lock().expect("the fixture is not poisoned")
    }

    /// Addon entries the account already holds.
    pub fn holding_addons(self, entries: Vec<Value>) -> Self {
        self.addons.lock().expect("the fixture is not poisoned").0 = entries;
        self
    }

    /// Answer the Addon list with nothing, whatever it holds.
    pub fn answering_no_addons(&self) -> &Self {
        *self.no_addons.lock().expect("the fixture is not poisoned") = true;
        self
    }

    /// Answer `getUser` with this id; `user-1` by default.
    pub fn as_user(&self, id: &str) -> &Self {
        *self.user.lock().expect("the fixture is not poisoned") = Some(id.to_owned());
        self
    }

    /// Answer `getUser` with these words about the person; none by default.
    pub fn describing_user(
        &self,
        email: Option<&str>,
        avatar: Option<&str>,
        profile_name: Option<&str>,
        additional_profile: bool,
    ) -> &Self {
        *self.described.lock().expect("the fixture is not poisoned") = Described {
            email: email.map(str::to_owned),
            avatar: avatar.map(str::to_owned),
            profile_name: profile_name.map(str::to_owned),
            additional_profile,
        };
        self
    }

    /// Refuse `getUser` in these words.
    pub fn refusing_user(&self, detail: &str) -> &Self {
        *self
            .user_refusal
            .lock()
            .expect("the fixture is not poisoned") = Some(detail.to_owned());
        self
    }

    /// A profile that may not change Addons.
    pub fn read_only(&self) -> &Self {
        *self.read_only.lock().expect("the fixture is not poisoned") = true;
        self
    }

    /// Refuse, or stop refusing, every write of the Addon list.
    pub fn refusing_addon_writes(&self, refuse: bool) -> &Self {
        *self
            .refusing_writes
            .lock()
            .expect("the fixture is not poisoned") = refuse;
        self
    }

    /// Replace the account's Addon entries, as another client would.
    pub fn replace_addons(&self, entries: Vec<Value>) {
        self.addons.lock().expect("the fixture is not poisoned").0 = entries;
    }

    /// The Addon entries as they stand now.
    pub fn stored_addons(&self) -> Vec<Value> {
        self.addons
            .lock()
            .expect("the fixture is not poisoned")
            .0
            .clone()
    }

    fn additional_user(&self, profile: ProfileId) -> AccountUser {
        let profiles = self.account_profiles();
        let listed = profiles
            .listed
            .iter()
            .map(|held| &held.listed)
            .find(|listed| listed.id == profile);
        AccountUser {
            id: profile.as_str().to_owned(),
            can_manage_addons: listed
                .and_then(|listed| listed.can_manage_addons)
                .unwrap_or(true),
            email: None,
            avatar: None,
            profile_name: listed.and_then(|listed| listed.name.clone()),
            additional_profile: true,
            main_id: Some(self.main_id()),
        }
    }

    /// The account's profiles. The first is main: its id is the account's, and
    /// its Library and Addons are the ones `holding` gave.
    pub fn with_profiles(self, profiles: Vec<FixtureProfile>) -> Self {
        if let Some(main) = profiles.first() {
            self.as_user(main.listed.id.as_str());
        }
        self.set_profiles(profiles);
        self
    }

    /// Change the list, as Stremio's app would between two reads. A profile's
    /// data and keys stay.
    pub fn set_profiles(&self, profiles: Vec<FixtureProfile>) {
        self.account_profiles().listed = profiles;
    }

    /// Library items an additional profile holds.
    pub fn holding_for(&self, profile: ProfileId, items: Vec<Value>) -> &Self {
        self.account_profiles().libraries.insert(profile, items);
        self
    }

    /// Addon entries an additional profile holds.
    pub fn holding_addons_for(&self, profile: ProfileId, entries: Vec<Value>) -> &Self {
        self.account_profiles().addons.insert(profile, entries);
        self
    }

    /// [`FixtureStremio::stored`] for an additional profile.
    pub fn stored_of(&self, profile: ProfileId) -> Vec<Value> {
        let profiles = self.account_profiles();
        profiles
            .libraries
            .get(&profile)
            .cloned()
            .unwrap_or_default()
    }

    /// [`FixtureStremio::stored_addons`] for an additional profile.
    pub fn stored_addons_of(&self, profile: ProfileId) -> Vec<Value> {
        let profiles = self.account_profiles();
        profiles.addons.get(&profile).cloned().unwrap_or_default()
    }

    /// Refuse the signed-in key, and any other of main's; other profiles' keys
    /// still work.
    pub fn killing_main_key(&self) -> &Self {
        self.account_profiles().main_key_dead = true;
        self
    }

    /// Refuse the keys a profile has been given so far.
    pub fn revoking_keys_of(&self, profile: ProfileId) -> &Self {
        let mut profiles = self.account_profiles();
        let theirs: Vec<String> = profiles
            .keys
            .iter()
            .filter(|(_, whose)| *whose == profile)
            .map(|(key, _)| key.clone())
            .collect();
        profiles.revoked.extend(theirs);
        drop(profiles);
        self
    }

    /// Lose, or recover, the network: every call is then unreachable.
    pub fn offline(&self, offline: bool) -> &Self {
        self.account_profiles().offline = offline;
        self
    }

    fn account_profiles(&self) -> std::sync::MutexGuard<'_, Profiles> {
        self.profiles.lock().expect("the fixture is not poisoned")
    }

    fn online(&self) -> Result<(), SyncError> {
        if self.account_profiles().offline {
            return Err(SyncError::Unreachable {
                detail: "the fixture is offline".to_owned(),
            });
        }
        Ok(())
    }

    fn main_id(&self) -> String {
        self.user
            .lock()
            .expect("the fixture is not poisoned")
            .clone()
            .unwrap_or_else(|| "user-1".to_owned())
    }

    /// The additional profile a key is for, `None` being main; refused when it
    /// is nobody's, or dead.
    fn owner(&self, auth_key: &str) -> Result<Option<ProfileId>, SyncError> {
        let refused = || SyncError::Refused {
            detail: "Session does not exist".to_owned(),
        };
        let main = self.main_id();
        let profiles = self.account_profiles();
        if profiles.revoked.contains(auth_key) {
            return Err(refused());
        }
        let given = profiles.keys.iter().find(|(key, _)| key == auth_key);
        let whose = match given {
            Some((_, profile)) if profile.as_str() != main => return Ok(Some(*profile)),
            Some(_) => None::<ProfileId>,
            None => match &self.account {
                Some((_, _, key)) if key == auth_key => None,
                _ => return Err(refused()),
            },
        };
        match profiles.main_key_dead {
            true => Err(refused()),
            false => Ok(whose),
        }
    }

    fn record(&self, call: &str) {
        self.calls
            .lock()
            .expect("the fixture is not poisoned")
            .push(call.to_owned());
    }

    fn check(&self, auth_key: &str) -> Result<Option<ProfileId>, SyncError> {
        self.keys_seen
            .lock()
            .expect("the fixture is not poisoned")
            .push(auth_key.to_owned());
        self.online()?;
        if *self.failing.lock().expect("the fixture is not poisoned") {
            return Err(SyncError::Unreachable {
                detail: "the fixture is failing every library call".to_owned(),
            });
        }
        if *self.expired.lock().expect("the fixture is not poisoned") {
            return Err(SyncError::Refused {
                detail: "Session does not exist".to_owned(),
            });
        }
        self.owner(auth_key)
    }

    /// Run `with` over the Library of the profile a key is for.
    fn library_of<T>(
        &self,
        whose: Option<ProfileId>,
        with: impl FnOnce(&mut Vec<Value>) -> T,
    ) -> T {
        match whose {
            None => with(&mut self.library.lock().expect("the fixture is not poisoned")),
            Some(profile) => with(
                self.account_profiles()
                    .libraries
                    .entry(profile)
                    .or_default(),
            ),
        }
    }
}

impl StremioApi for FixtureStremio {
    fn login(&self, email: &str, password: &str) -> Result<String, SyncError> {
        self.record("login");
        self.online()?;
        match &self.account {
            Some((known, secret, key)) if known == email && secret == password => Ok(key.clone()),
            _ => Err(SyncError::Refused {
                detail: "Wrong passphrase".to_owned(),
            }),
        }
    }

    fn library(&self, auth_key: &str, ids: Option<&[String]>) -> Result<Vec<Value>, SyncError> {
        self.record("library");
        self.library_ids
            .lock()
            .expect("the fixture is not poisoned")
            .push(ids.map(|ids| ids.to_vec()));
        let whose = self.check(auth_key)?;
        let held = self.library_of(whose, |held| held.clone());
        Ok(held
            .iter()
            .filter(|item| {
                ids.is_none_or(|ids| {
                    item.get("_id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| ids.iter().any(|wanted| wanted == id))
                })
            })
            .cloned()
            .collect())
    }

    fn library_meta(&self, auth_key: &str) -> Result<Vec<LibraryMeta>, SyncError> {
        self.record("library_meta");
        let whose = self.check(auth_key)?;
        let held = self.library_of(whose, |held| held.clone());
        Ok(held
            .iter()
            .filter_map(|item| {
                let id = item.get("_id").and_then(Value::as_str)?;
                let mtime = item
                    .get("_mtime")
                    .and_then(Value::as_str)
                    .and_then(crate::sync::millis_from_iso)
                    .unwrap_or(0);
                Some(LibraryMeta {
                    id: id.to_owned(),
                    mtime,
                })
            })
            .collect())
    }

    fn put_library(&self, auth_key: &str, items: &[Value]) -> Result<(), SyncError> {
        self.record("put_library");
        let whose = self.check(auth_key)?;
        self.library_of(whose, |held| {
            for item in items {
                let id = item.get("_id").and_then(Value::as_str);
                held.retain(|have| have.get("_id").and_then(Value::as_str) != id);
                held.push(item.clone());
            }
        });
        Ok(())
    }

    fn create_code(&self) -> Result<SignInCode, SyncError> {
        self.record("create_code");
        self.online()?;
        let mut codes = self.codes();
        codes.created += 1;
        let code = format!("CD{:02}", codes.created);
        Ok(SignInCode {
            link: format!("https://link.example.org/{code}"),
            code,
        })
    }

    fn read_code(&self, code: &str) -> Result<CodeRead, SyncError> {
        self.record("read_code");
        self.online()?;
        let mut codes = self.codes();
        codes.reads.push(code.to_owned());
        let nth = codes.reads.len();
        if nth <= codes.unreachable_reads {
            return Err(SyncError::Unreachable {
                detail: "the fixture is unreachable".to_owned(),
            });
        }
        match &self.account {
            Some((_, _, key)) if codes.approve_on.is_some_and(|approve| nth >= approve) => {
                Ok(CodeRead::Approved(key.clone()))
            }
            _ => Ok(CodeRead::NotYet),
        }
    }

    fn user(&self, auth_key: &str) -> Result<AccountUser, SyncError> {
        self.record("user");
        let whose = self.check(auth_key)?;
        let refusal = self
            .user_refusal
            .lock()
            .expect("the fixture is not poisoned")
            .clone();
        if let Some(detail) = refusal {
            return Err(SyncError::Refused { detail });
        }
        if let Some(profile) = whose {
            return Ok(self.additional_user(profile));
        }
        let described = self.described.lock().expect("the fixture is not poisoned");
        Ok(AccountUser {
            id: self.main_id(),
            can_manage_addons: !*self.read_only.lock().expect("the fixture is not poisoned"),
            email: described.email.clone(),
            avatar: described.avatar.clone(),
            profile_name: described.profile_name.clone(),
            additional_profile: described.additional_profile,
            main_id: None,
        })
    }

    fn addon_collection(&self, auth_key: &str) -> Result<Vec<Value>, SyncError> {
        self.record("addon_collection");
        let whose = self.check(auth_key)?;
        if *self.no_addons.lock().expect("the fixture is not poisoned") {
            return Ok(Vec::new());
        }
        Ok(match whose {
            None => self.stored_addons(),
            Some(profile) => self.stored_addons_of(profile),
        })
    }

    fn set_addon_collection(&self, auth_key: &str, entries: &[Value]) -> Result<(), SyncError> {
        self.record("set_addon_collection");
        let whose = self.check(auth_key)?;
        if *self
            .refusing_writes
            .lock()
            .expect("the fixture is not poisoned")
        {
            return Err(SyncError::Refused {
                detail: "the fixture is refusing".to_owned(),
            });
        }
        match whose {
            None => self.replace_addons(entries.to_vec()),
            Some(profile) => {
                self.holding_addons_for(profile, entries.to_vec());
            }
        }
        Ok(())
    }

    fn profiles(&self, auth_key: &str) -> Result<ProfileList, SyncError> {
        self.record("profiles");
        let whose = self.check(auth_key)?;
        let main = ProfileId::parse(&self.main_id()).expect("a fixture's user id");
        let listed = &self.account_profiles().listed;
        let account_avatar = match whose {
            None => self
                .described
                .lock()
                .expect("the fixture is not poisoned")
                .avatar
                .clone(),
            Some(_) => None,
        };
        Ok(ProfileList {
            main,
            key_of: whose.unwrap_or(main),
            account_avatar,
            profiles: listed.iter().map(|held| held.listed.clone()).collect(),
        })
    }

    fn authenticate_profile(
        &self,
        main_key: &str,
        profile_id: ProfileId,
        pin: Option<&Pin>,
    ) -> Result<ProfileSession, ProfileAuthError> {
        self.record("authenticate_profile");
        match self.check(main_key) {
            Ok(None) => {}
            // An additional profile's key enters nothing.
            Ok(Some(_)) => return Err(ProfileAuthError::Refused),
            Err(SyncError::Unreachable { .. }) => return Err(ProfileAuthError::Unreachable),
            Err(_) => return Err(ProfileAuthError::Refused),
        }
        let main = self.main_id();
        let mut profiles = self.account_profiles();
        let wanted = profiles
            .listed
            .iter()
            .find(|held| held.listed.id == profile_id)
            .ok_or(ProfileAuthError::Refused)?;
        if wanted.pin.is_some() && wanted.pin.as_ref() != pin {
            return Err(ProfileAuthError::Refused);
        }
        let name = wanted.listed.name.clone();
        let can_manage_addons = wanted.listed.can_manage_addons.unwrap_or(true);
        profiles.given += 1;
        let auth_key = format!("fixture-profile-key-{}", profiles.given);
        profiles.keys.push((auth_key.clone(), profile_id));
        drop(profiles);
        let additional_profile = profile_id.as_str() != main;
        let user = if additional_profile {
            self.additional_user(profile_id)
        } else {
            AccountUser {
                id: main,
                can_manage_addons,
                email: None,
                avatar: None,
                profile_name: name,
                additional_profile,
                main_id: None,
            }
        };
        Ok(ProfileSession { auth_key, user })
    }
}
