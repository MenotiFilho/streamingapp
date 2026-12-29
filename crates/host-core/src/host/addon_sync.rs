//! Keeping the Addons in step with the Stremio account (ADR-0060).
//!
//! The same three steps as account sync: take under the lock, reach the account
//! and the Addons with it released, then commit under the lock. It can delete
//! the owner's Addons from their account, so where anything is in doubt it does
//! nothing and says so.
//!
//! The order is: merge; fetch every manifest needed; keep the copy; read the
//! account again; apply the Host's steps; write the account; remember. The
//! Host's steps come before the write because they only copy the account into
//! the Host, so a Host that dies between the two merges to the same result.
//! Writing first would leave the account ahead of a Host the owner may edit
//! meanwhile, and the next merge would undo that edit.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{json, Value};

use super::account::Reach;
use super::{profiles, Host};
use crate::account_copy::AccountCopies;
use crate::action::ActionError;
use crate::addon::{Addon, AddonId, Manifest, ManifestUrl};
use crate::addon_sync::{
    carry_out, forget_stale, merge_addons, AccountAccess, AccountEntry, AccountList, AddonMerge,
    FirstSync, NoAccountList, Notice, NoticeReason, Plan, Preview, Step, SyncInput, Synced,
    SyncedList,
};
use crate::fetcher::Fetcher;
use crate::profile::ProfileId;
use crate::response::{Answer, Response};
use crate::snapshot::AddonSyncSnapshot;
use crate::state::Change;
use crate::stremio::{AccountUser, StremioApi, SyncError};

/// How often opening Addons in Settings may pull.
const OPENED_EVERY_MS: i64 = 60_000;

/// How many times a merge is redone because the account's list moved.
const MOVED_RETRIES: usize = 3;

// What a client is told. Fixed words: nothing Stremio or an Addon said, which
// may hold an address.
const UNREACHABLE: &str = "Stremio could not be reached.";
const REFUSED: &str = "Stremio refused the request. Signing in again may help.";
const MALFORMED: &str = "Stremio answered with something the Host could not read.";
const NO_ADDONS: &str = "The account answered with no Addons, so nothing was changed.";
const EMPTIED: &str = "The account's Addon list would be left empty, so nothing was changed.";
const STORE: &str = "The Host could not read or save what it keeps for the sync.";
const NO_COPY: &str = "A copy of the account's list could not be kept, so nothing was changed.";
const MOVED: &str = "The account's Addon list kept changing. The Host will try again later.";
const WITHHELD: &str = "An Addon's manifest could not be read, so nothing was sent to the account.";
const NOT_WRITTEN: &str = "The account did not take the Addon list.";

/// What one profile was last told, kept while another is in front.
#[derive(Default, Clone)]
struct Told {
    choice_owed: bool,
    failure: Option<&'static str>,
    last_synced: Option<i64>,
    notices: Vec<Notice>,
}

/// Where keeping in step stands for the profile in front. None of it outlives
/// the run.
#[derive(Default)]
pub(crate) struct Runtime {
    /// Moves when the permission or the account does: what was planned before
    /// is dropped.
    generation: u64,
    queued: bool,
    /// A read of the account's list is owed: a profile's first, or the one a
    /// profile that may not manage Addons takes at each opening.
    read_due: bool,
    in_flight: bool,
    choice_owed: bool,
    /// The choice made, and the Addons the client was shown as removable.
    chosen: Option<(FirstSync, Vec<AddonId>)>,
    failure: Option<&'static str>,
    last_synced: Option<i64>,
    notices: Vec<Notice>,
    opened_at: Option<i64>,
    left: HashMap<ProfileId, Told>,
}

impl Runtime {
    pub(super) fn reset(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            left: std::mem::take(&mut self.left),
            ..Self::default()
        };
    }

    /// Set aside what `profile` was told, before another comes in front.
    pub(super) fn leave(&mut self, profile: Option<ProfileId>) {
        if let Some(profile) = profile {
            let told = Told {
                choice_owed: self.choice_owed,
                failure: self.failure,
                last_synced: self.last_synced,
                notices: std::mem::take(&mut self.notices),
            };
            self.left.insert(profile, told);
        }
    }

    pub(super) fn come_back(&mut self, profile: ProfileId) {
        if let Some(told) = self.left.remove(&profile) {
            self.choice_owed = told.choice_owed;
            self.failure = told.failure;
            self.last_synced = told.last_synced;
            self.notices = told.notices;
        }
    }

    /// The account was signed out of: nothing told about it stands.
    pub(super) fn forget(&mut self) {
        self.left.clear();
    }
}

/// One sync, with everything it takes off the lock. No `Debug`: it holds the
/// account's key.
pub(crate) struct AddonJob {
    generation: u64,
    account_epoch: u64,
    /// Whose Addons these are, and whose key `key` is.
    profile: ProfileId,
    stremio: Arc<dyn StremioApi>,
    key: String,
    fetcher: Arc<dyn Fetcher>,
    copies: Option<Arc<dyn AccountCopies>>,
    chosen: Option<(FirstSync, Vec<AddonId>)>,
    /// Take the account's list and write nothing, whatever the permission.
    read_only: Option<Take>,
}

/// Why the account's list is taken without the permission.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Take {
    /// The profile's first use: what it already holds stays.
    First,
    /// The profile may not manage Addons: its list is the account's.
    Restricted,
}

/// What turning it on reads before answering.
pub(crate) struct PreviewRead {
    job: AddonJob,
    read: Result<(AccountUser, AccountList), &'static str>,
}

impl AddonJob {
    /// Ask who the account is and what it holds. Nothing is sent.
    pub(crate) fn read(self) -> PreviewRead {
        let read = self
            .stremio
            .user(&self.key)
            .map_err(|error| why(&error))
            .and_then(|user| Ok((user, self.account_list()?)));
        PreviewRead { job: self, read }
    }

    fn account_list(&self) -> Result<AccountList, &'static str> {
        AccountList::read(self.stremio.addon_collection(&self.key)).map_err(|none| match none {
            NoAccountList::Empty => NO_ADDONS,
            NoAccountList::Failed(error) => why(&error),
        })
    }
}

fn why(error: &SyncError) -> &'static str {
    match error {
        SyncError::Unreachable { .. } => UNREACHABLE,
        SyncError::Refused { .. } => REFUSED,
        SyncError::Malformed { .. } => MALFORMED,
    }
}

fn access(user: &AccountUser) -> AccountAccess {
    if user.can_manage_addons {
        AccountAccess::Writable
    } else {
        AccountAccess::ReadOnly
    }
}

/// An Addon being added, its manifest to be fetched with no lock held.
pub(crate) struct ManifestJob {
    account_epoch: u64,
    url: ManifestUrl,
    fetcher: Arc<dyn Fetcher>,
}

impl ManifestJob {
    pub(crate) fn fetch(self) -> FetchedAddon {
        let addon = fetch_addon(self.fetcher.as_ref(), &self.url)
            .map(|(_, manifest)| Addon::new(self.url, manifest));
        FetchedAddon {
            account_epoch: self.account_epoch,
            addon,
        }
    }
}

/// What [`ManifestJob::fetch`] found, and under which account it was asked.
pub(crate) struct FetchedAddon {
    account_epoch: u64,
    addon: Result<Addon, ActionError>,
}

impl Host {
    pub(crate) fn plan_add_addon(&self, url: ManifestUrl) -> Result<ManifestJob, ActionError> {
        self.may_manage_addons()?;
        Ok(ManifestJob {
            account_epoch: self.account_epoch,
            url,
            fetcher: self.fetcher.clone(),
        })
    }

    /// Whether the Open profile may not add, remove or reorder Addons, or write
    /// them to the account. Main always may: the account is its own, and a list
    /// that leaves the word out is read as yes (`listed`).
    pub(super) fn addons_restricted(&self) -> bool {
        self.profiles.open.is_some_and(|open| {
            self.profiles
                .list
                .iter()
                .any(|it| it.id == open && !it.main && !it.can_manage_addons)
        })
    }

    pub(super) fn may_manage_addons(&self) -> Result<(), ActionError> {
        match self.addons_restricted() {
            true => Err(ActionError::AddonsNotAllowed),
            false => Ok(()),
        }
    }

    /// Refuse a dialog drawn for another profile than the Open one: what it
    /// says would be written for the wrong account. A client that names none
    /// is taken at its word only where there is no other to mistake.
    pub(super) fn drawn_for(&self, profile: Option<ProfileId>) -> Result<(), ActionError> {
        let open = self.profiles.open.filter(|id| *id != ProfileId::local());
        let stale = match profile {
            Some(profile) => Some(profile) != open,
            None => open.is_some() && self.profiles.list.len() >= 2,
        };
        match stale {
            true => Err(ActionError::ProfileChanged),
            false => Ok(()),
        }
    }

    /// Owe the profile in front the read an opening brings, where one is due.
    pub(super) fn queue_addon_read(&mut self) {
        let signed_in = self.stremio.is_some() && self.state.protection().stremio_held;
        let open = self.profiles.open.filter(|id| *id != ProfileId::local());
        let (true, Some(open)) = (signed_in, open) else {
            return;
        };
        if self.addons_restricted() {
            self.addon_sync.read_due = true;
        } else if !self.profiles.addons_read.contains(&open) {
            // Kept in step, it needs no first read. Otherwise it is due until
            // one works, and only adds to what is here by then.
            if !self.state.preferences().addon_sync() {
                self.addon_sync.read_due = true;
            } else if self.profiles.owner_known {
                self.mark_addons_read(open);
            }
        }
    }

    /// Record that this profile's Addons need no first read.
    pub(super) fn mark_addons_read(&mut self, profile: ProfileId) {
        if self.profiles.addons_read.contains(&profile) {
            return;
        }
        let mut next = self.profiles.clone();
        next.addons_read.insert(profile);
        match self.store.write_profiles(&next) {
            Ok(()) => self.profiles = next,
            // Unwritten, it is only asked again.
            Err(error) => tracing::warn!(%error, "that the Addons were read was not kept"),
        }
    }

    /// Add the Addon to the list as it stands now, not as it stood when it was
    /// asked for. One asked for under an account that has changed since is not
    /// added: the list is another's.
    pub(crate) fn finish_add_addon(
        &mut self,
        fetched: FetchedAddon,
    ) -> Result<Response, ActionError> {
        let addon = fetched.addon?;
        if fetched.account_epoch != self.account_epoch {
            return Err(ActionError::Fetch {
                detail: "the account changed; it was not added, add it again".to_owned(),
            });
        }
        self.may_manage_addons()?;
        self.commit(Change::AddAddon(Box::new(addon)), None)
    }
}

/// Fetch and judge the manifest at `url`, as adding an Addon does; the body is
/// what the account keeps.
pub(super) fn fetch_addon(
    fetcher: &dyn Fetcher,
    url: &ManifestUrl,
) -> Result<(String, Manifest), ActionError> {
    let body = fetcher
        .fetch(url.as_str())
        .map_err(|error| ActionError::Fetch {
            detail: error.to_string(),
        })?;
    let manifest = Manifest::parse(&body).map_err(|error| ActionError::Manifest {
        detail: error.to_string(),
    })?;
    Ok((body, manifest))
}

/// How one sync ended.
enum End {
    Done(Vec<Notice>),
    /// The account's list was taken without the permission.
    Taken(Vec<Notice>),
    /// A first sync, and nothing moves until the owner chooses.
    Choice,
    /// The Addons changed here while the network was asked.
    Again,
    /// The permission or the account is not the one it began under.
    Dropped,
    Failed(&'static str, Vec<Notice>),
}

fn failed(why: &'static str) -> End {
    End::Failed(why, Vec::new())
}

/// What the Host holds as a merge begins.
struct Held {
    addons: Vec<Addon>,
    /// The last sync's list, where it was with this account.
    last: Option<Vec<Synced>>,
}

fn merge<'a>(
    held: &'a Held,
    account: &'a AccountList,
    access: AccountAccess,
    choice: Option<FirstSync>,
) -> AddonMerge {
    let with = |choice| {
        merge_addons(SyncInput {
            last: held.last.as_deref(),
            host: &held.addons,
            account,
            access,
            choice,
        })
    };
    match with(choice) {
        // The two hold the same Addons, as after a first read: there is
        // nothing to ask.
        AddonMerge::NeedsChoice(preview)
            if preview.coming_in.is_empty()
                && preview.going_out.is_empty()
                && preview.only_here.is_empty() =>
        {
            // By id alone: an address that differs would be taken unasked.
            match with(Some(FirstSync::Join)) {
                AddonMerge::Merged(plan) if plan.steps.is_empty() => AddonMerge::Merged(plan),
                _ => AddonMerge::NeedsChoice(preview),
            }
        }
        outcome => outcome,
    }
}

/// What the Host's commit found.
enum Commit {
    Applied,
    Ended(End),
}

/// Run one sync, and answer whether what a client sees moved.
pub(crate) fn run(mut host: impl Reach, job: AddonJob) -> bool {
    let identified = profiles::identify(&mut host, false);
    let end = match (host.reach(|host| host.profiles.owner_known), job.read_only) {
        (true, None) => attempt(&mut host, &job),
        (true, Some(take)) => take_list(&mut host, &job, take),
        (false, _) => failed(UNREACHABLE),
    };
    host.reach(|host| host.finish_addon_sync(&job, end)) || identified
}

/// Bring the account's list to a profile without its permission: nothing is
/// sent, and a list that could not be read moves nothing.
fn take_list(host: &mut impl Reach, job: &AddonJob, take: Take) -> End {
    let held = match host.reach(|host| host.take_inputs(job, take)) {
        Ok(Some(held)) => held,
        Ok(None) => return End::Dropped,
        Err(why) => return failed(why),
    };
    let account = match job.account_list() {
        Ok(account) => account,
        Err(why) => return failed(why),
    };
    let mut plan = match merge(
        &held,
        &account,
        AccountAccess::ReadOnly,
        Some(FirstSync::UseAccount),
    ) {
        AddonMerge::NeedsChoice(_) => return End::Choice,
        AddonMerge::Merged(plan) => plan,
    };
    // With no list to say what the account dropped, nothing the Host holds is
    // erased: it is turned off instead (ADR-0063 §4).
    if held.last.is_none() {
        for step in &mut plan.steps {
            if let Step::Remove(id) = step {
                *step = Step::Disable(id.clone());
            }
        }
    }
    let mut notices = plan.notices.clone();
    let mut added = Vec::new();
    for step in plan.steps.clone() {
        let Step::Add { id, name, url } = step else {
            continue;
        };
        // The entry carries the manifest too: an Addon that is down is not
        // left out of a list taken once.
        let manifest = fetch_addon(job.fetcher.as_ref(), &url)
            .ok()
            .map(|(_, manifest)| manifest)
            .filter(|manifest| manifest.id == id)
            .or_else(|| filed(&account, &id));
        match manifest {
            Some(manifest) => added.push(Addon::new(url, manifest)),
            None => {
                plan.add_failed(&id);
                notices.push(Notice {
                    id: Some(id),
                    name,
                    reason: NoticeReason::NotFetched,
                });
            }
        }
    }
    match host.reach(|host| host.commit_take(job, take, plan, &added)) {
        Commit::Applied => End::Taken(notices),
        Commit::Ended(end) => end,
    }
}

/// The manifest the account's entry holds for `id`.
fn filed(account: &AccountList, id: &AddonId) -> Option<Manifest> {
    account
        .entries()
        .iter()
        .filter_map(|entry| Manifest::parse(&entry.get("manifest")?.to_string()).ok())
        .find(|manifest| &manifest.id == id)
}

fn attempt(host: &mut impl Reach, job: &AddonJob) -> End {
    let user = match job.stremio.user(&job.key) {
        Ok(user) => user,
        Err(error) => return failed(why(&error)),
    };
    for _ in 0..=MOVED_RETRIES {
        let held = match host.reach(|host| host.addon_sync_inputs(job, &user.id)) {
            Ok(Some(held)) => held,
            Ok(None) => return End::Dropped,
            Err(why) => return failed(why),
        };
        let account = match job.account_list() {
            Ok(account) => account,
            Err(why) => return failed(why),
        };
        // The lists may have changed since the preview: never remove what the
        // owner was not shown.
        if let (None, Some((FirstSync::UseAccount, shown))) = (&held.last, &job.chosen) {
            if let AddonMerge::NeedsChoice(preview) = merge(&held, &account, access(&user), None) {
                if preview.only_here.iter().any(|it| !shown.contains(&it.id)) {
                    return End::Choice;
                }
            }
        }
        let choice = job.chosen.as_ref().map(|(choice, _)| *choice);
        let mut plan = match merge(&held, &account, access(&user), choice) {
            AddonMerge::NeedsChoice(_) => return End::Choice,
            AddonMerge::Merged(plan) => plan,
        };
        let mut notices = plan.notices.clone();
        let mut not_fetched = |id: &AddonId, name: String| {
            notices.push(Notice {
                id: Some(id.clone()),
                name,
                reason: NoticeReason::NotFetched,
            });
        };

        let mut added = Vec::new();
        for step in plan.steps.clone() {
            let Step::Add { id, name, url } = step else {
                continue;
            };
            match fetch_addon(job.fetcher.as_ref(), &url) {
                Ok((_, manifest)) if manifest.id == id => added.push(Addon::new(url, manifest)),
                _ => {
                    plan.add_failed(&id);
                    not_fetched(&id, name);
                }
            }
        }

        let mut withheld = false;
        let mut write = plan.account.as_ref().map(|next| {
            let mut entries = Vec::new();
            for entry in next {
                match entry {
                    AccountEntry::Kept(value) => entries.push(value.clone()),
                    AccountEntry::New(new) => {
                        let raw = fetch_addon(job.fetcher.as_ref(), &new.url)
                            .ok()
                            .filter(|(_, manifest)| manifest.id == new.id)
                            .and_then(|(body, _)| serde_json::from_str::<Value>(&body).ok());
                        match raw {
                            Some(raw) => entries.push(new.entry(raw)),
                            None => {
                                withheld = true;
                                let name = held
                                    .addons
                                    .iter()
                                    .find(|addon| addon.id() == &new.id)
                                    .map(|addon| addon.manifest().name.clone())
                                    .unwrap_or_else(|| new.id.to_string());
                                not_fetched(&new.id, name);
                            }
                        }
                    }
                }
            }
            entries
        });
        if withheld {
            write = None;
        }
        if let Some(entries) = &write {
            if entries.is_empty() {
                return End::Failed(EMPTIED, notices);
            }
            let copy = json!({ "addons": account.entries() }).to_string();
            let kept = job
                .copies
                .as_ref()
                .is_some_and(|copies| copies.keep_once(&user.id, copy.as_bytes()).is_ok());
            if !kept {
                return End::Failed(NO_COPY, notices);
            }
            match job.account_list() {
                Ok(again) if again == account => {}
                Ok(_) => continue,
                Err(why) => return End::Failed(why, notices),
            }
        }

        let unwritten = write.is_some() || withheld;
        let remember = SyncedList {
            account: user.id.clone(),
            list: plan.remember.clone(),
        };
        let commit = host.reach(|host| {
            let now = unwritten.then_some(&account);
            host.commit_addon_sync(job, &held, &plan.steps, &added, &remember, now)
        });
        match commit {
            Commit::Applied => {}
            Commit::Ended(End::Failed(why, _)) => return End::Failed(why, notices),
            Commit::Ended(end) => return end,
        }
        if withheld {
            return End::Failed(WITHHELD, notices);
        }
        if let Some(entries) = write {
            if !host.reach(|host| host.addon_job_stands(job)) {
                return End::Dropped;
            }
            if job
                .stremio
                .set_addon_collection(&job.key, &entries)
                .is_err()
            {
                return End::Failed(NOT_WRITTEN, notices);
            }
            let stored = host.reach(|host| {
                host.addon_job_stands(job)
                    .then(|| host.store.write_synced_addons(Some(&remember)))
            });
            match stored {
                None => return End::Dropped,
                Some(Err(_)) => return End::Failed(STORE, notices),
                Some(Ok(())) => {}
            }
        }
        return End::Done(notices);
    }
    failed(MOVED)
}

impl Host {
    /// Owe the account a sync, where one may run.
    pub(crate) fn queue_addon_sync(&mut self) {
        let may = self.stremio.is_some()
            && self.state.preferences().addon_sync()
            && self.state.protection().stremio_held
            && (!self.addon_sync.choice_owed || self.addon_sync.chosen.is_some());
        if may {
            self.addon_sync.queued = true;
        }
    }

    pub(crate) fn take_addon_sync(&mut self) -> Option<AddonJob> {
        // Queued before a choice came to be owed is as good as not queued.
        let owed = self.addon_sync.choice_owed && self.addon_sync.chosen.is_none();
        let queued = std::mem::take(&mut self.addon_sync.queued);
        let read_due = std::mem::take(&mut self.addon_sync.read_due);
        let restricted = self.addons_restricted();
        let job = if restricted && (queued || read_due) {
            self.read_job(Take::Restricted)
        } else if queued && !owed && self.state.preferences().addon_sync() {
            self.addon_job()
        } else if read_due && !self.state.preferences().addon_sync() {
            self.read_job(Take::First)
        } else {
            None
        }?;
        self.addon_sync.in_flight = true;
        Some(job)
    }

    fn addon_job(&self) -> Option<AddonJob> {
        if !self.state.preferences().addon_sync() {
            return None;
        }
        self.job_for(None)
    }

    fn read_job(&self, take: Take) -> Option<AddonJob> {
        self.job_for(Some(take))
    }

    fn job_for(&self, read_only: Option<Take>) -> Option<AddonJob> {
        let (stremio, key) = self.account()?;
        Some(AddonJob {
            generation: self.addon_sync.generation,
            account_epoch: self.account_epoch,
            profile: self.profiles.open?,
            stremio,
            key,
            fetcher: self.fetcher.clone(),
            copies: self.account_copies.clone(),
            chosen: self.addon_sync.chosen.clone(),
            read_only,
        })
    }

    /// Turn the permission on, and plan the read that says whether there is a
    /// choice to make.
    pub(crate) fn plan_addon_sync_on(
        &mut self,
        profile: Option<ProfileId>,
    ) -> Result<AddonJob, ActionError> {
        let refused = || ActionError::Sync {
            detail: "Sign in to Stremio first.".to_owned(),
        };
        if self.account().is_none() {
            return Err(refused());
        }
        self.drawn_for(profile)?;
        self.may_manage_addons()?;
        if !self.state.preferences().addon_sync() {
            self.commit(Change::SetAddonSync(true), None)?;
        }
        self.addon_job().ok_or_else(refused)
    }

    /// Answer what the first sync would move, or queue a sync where there is
    /// nothing to ask.
    pub(crate) fn finish_addon_preview(&mut self, read: PreviewRead) -> Response {
        let PreviewRead { job, read } = read;
        let mut answer = None;
        if self.addon_job_stands(&job) {
            match read.and_then(|(user, account)| self.preview_of(&job, &user, &account)) {
                Ok(preview) => {
                    self.addon_sync.failure = None;
                    self.addon_sync.choice_owed = preview.is_some();
                    self.queue_addon_sync();
                    answer = preview.map(Answer::AddonSyncPreview);
                }
                Err(why) => self.addon_sync.failure = Some(why),
            }
        }
        self.revision += 1;
        Response::changed(vec![self.snapshot()], answer)
    }

    fn preview_of(
        &mut self,
        job: &AddonJob,
        user: &AccountUser,
        account: &AccountList,
    ) -> Result<Option<Preview>, &'static str> {
        let Some(held) = self.addon_sync_inputs(job, &user.id)? else {
            return Ok(None);
        };
        Ok(match merge(&held, account, access(user), None) {
            AddonMerge::NeedsChoice(preview) => Some(preview),
            AddonMerge::Merged(_) => None,
        })
    }

    /// Take the choice owed; `false` where none is.
    pub(super) fn choose_addon_sync(&mut self, choice: FirstSync, shown: Vec<AddonId>) -> bool {
        let owed = self.state.preferences().addon_sync() && self.addon_sync.choice_owed;
        if owed {
            self.addon_sync.chosen = Some((choice, shown));
        }
        owed
    }

    /// Whether opening Addons in Settings pulls now: at most once a minute.
    pub(super) fn addons_opened(&mut self) -> bool {
        let now = self.clock.now_millis();
        let due = self
            .addon_sync
            .opened_at
            .is_none_or(|at| now - at >= OPENED_EVERY_MS);
        if due && self.state.preferences().addon_sync() {
            self.addon_sync.opened_at = Some(now);
            return true;
        }
        false
    }

    pub(super) fn addon_sync_snapshot(&self) -> AddonSyncSnapshot {
        let runtime = &self.addon_sync;
        AddonSyncSnapshot {
            on: self.state.preferences().addon_sync(),
            choice_owed: runtime.choice_owed,
            running: runtime.queued || runtime.read_due || runtime.in_flight,
            failure: runtime.failure.map(str::to_owned),
            last_synced: runtime.last_synced,
            notices: runtime.notices.clone(),
        }
    }

    fn addon_job_stands(&self, job: &AddonJob) -> bool {
        job.generation == self.addon_sync.generation
            && job.account_epoch == self.account_epoch
            && self.profiles.open == Some(job.profile)
            && match job.read_only {
                None => self.state.preferences().addon_sync() && !self.addons_restricted(),
                Some(take) => self.addons_restricted() == (take == Take::Restricted),
            }
    }

    fn addon_sync_inputs(
        &self,
        job: &AddonJob,
        account: &str,
    ) -> Result<Option<Held>, &'static str> {
        if !self.addon_job_stands(job) {
            return Ok(None);
        }
        let last = self.store.read_synced_addons().map_err(|_| STORE)?;
        Ok(Some(Held {
            addons: self.state.addons().to_vec(),
            last: last
                .filter(|last| last.account == account)
                .map(|last| last.list),
        }))
    }

    /// The profile's Addons as they are. One that may not manage them merges
    /// over the list last taken, so that only what the account dropped goes.
    fn take_inputs(&self, job: &AddonJob, take: Take) -> Result<Option<Held>, &'static str> {
        if !self.addon_job_stands(job) {
            return Ok(None);
        }
        let last = match take {
            Take::First => None,
            Take::Restricted => self
                .store
                .read_synced_addons()
                .map_err(|_| STORE)?
                .filter(|last| last.account == job.profile.as_str())
                .map(|last| last.list),
        };
        Ok(Some(Held {
            addons: self.state.addons().to_vec(),
            last,
        }))
    }

    fn commit_take(&mut self, job: &AddonJob, take: Take, plan: Plan, added: &[Addon]) -> Commit {
        if !self.addon_job_stands(job) {
            return Commit::Ended(End::Dropped);
        }
        let mut steps = plan.steps;
        // A first read only adds: what is here stays as it is, where it is.
        if take == Take::First {
            steps.retain(|step| matches!(step, Step::Add { id, .. } if !self.state.has_addon(id)));
        }
        let next = carry_out(&steps, added, self.state.addons());
        if next != self.state.addons() && self.commit(Change::SyncAddons(next), None).is_err() {
            return Commit::Ended(failed(STORE));
        }
        if take == Take::Restricted {
            let taken = SyncedList {
                account: job.profile.as_str().to_owned(),
                list: plan.remember,
            };
            if self.store.write_synced_addons(Some(&taken)).is_err() {
                return Commit::Ended(failed(STORE));
            }
        }
        self.mark_addons_read(job.profile);
        Commit::Applied
    }

    /// Carry out the Host's steps as one change, and keep the list: the plan's
    /// own where the account needs no write, and otherwise only the last one
    /// without what neither side holds.
    fn commit_addon_sync(
        &mut self,
        job: &AddonJob,
        held: &Held,
        steps: &[Step],
        added: &[Addon],
        remember: &SyncedList,
        unwritten: Option<&AccountList>,
    ) -> Commit {
        if !self.addon_job_stands(job) {
            return Commit::Ended(End::Dropped);
        }
        let merged_over = |addons: &[Addon]| -> Vec<(AddonId, ManifestUrl)> {
            addons
                .iter()
                .map(|addon| (addon.id().clone(), addon.manifest_url().clone()))
                .collect()
        };
        if merged_over(self.state.addons()) != merged_over(&held.addons) {
            return Commit::Ended(End::Again);
        }
        let next = carry_out(steps, added, self.state.addons());
        if next != self.state.addons() && self.commit(Change::SyncAddons(next), None).is_err() {
            return Commit::Ended(failed(STORE));
        }
        let kept = match unwritten {
            None => self.store.write_synced_addons(Some(remember)),
            Some(account) => match &held.last {
                Some(last) => self.store.write_synced_addons(Some(&SyncedList {
                    account: remember.account.clone(),
                    list: forget_stale(last, self.state.addons(), account),
                })),
                None => Ok(()),
            },
        };
        match kept {
            Ok(()) => Commit::Applied,
            Err(_) => Commit::Ended(failed(STORE)),
        }
    }

    fn finish_addon_sync(&mut self, job: &AddonJob, end: End) -> bool {
        if job.generation != self.addon_sync.generation {
            return false;
        }
        // Over, whatever became of it: a right lost mid-sync ends it too.
        self.addon_sync.in_flight = false;
        if !self.addon_job_stands(job) {
            // Only what the profile in front was shown as running has moved.
            let shown = self.profiles.open == Some(job.profile);
            self.revision += u64::from(shown);
            return shown;
        }
        // A choice made while a sync without one ran is not this one's to take,
        // and one that runs again is still to be carried out.
        if job.chosen.is_some() && !matches!(end, End::Again) {
            self.addon_sync.chosen = None;
        }
        match end {
            End::Again => {
                self.addon_sync.queued = true;
                return false;
            }
            End::Taken(notices) => {
                self.addon_sync.failure = None;
                self.addon_sync.notices = notices;
            }
            End::Dropped => return false,
            End::Choice => {
                self.addon_sync.choice_owed = true;
                self.addon_sync.failure = None;
            }
            End::Done(notices) => {
                tracing::info!(
                    addons = self.state.addons().len(),
                    notices = notices.len(),
                    "the Addons are in step with the account"
                );
                self.addon_sync.choice_owed = false;
                self.addon_sync.failure = None;
                self.addon_sync.last_synced = Some(self.clock.now_millis());
                self.addon_sync.notices = notices;
            }
            // A first read is tried again at the next opening, and nobody was
            // asked for it: there is nothing to tell.
            End::Failed(why, _) if job.read_only == Some(Take::First) => {
                tracing::warn!(why, "the account's Addons were not read");
            }
            End::Failed(why, notices) => {
                tracing::warn!(why, "the Addons could not be kept in step");
                // A choice that did not go through is owed again.
                self.addon_sync.choice_owed |= job.chosen.is_some();
                self.addon_sync.failure = Some(why);
                self.addon_sync.notices = notices;
            }
        }
        self.revision += 1;
        true
    }
}
