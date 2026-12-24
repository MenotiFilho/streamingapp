//! The three-way merge of the Host's Addons with the account's (ADR-0060 §3):
//! the list at the last sync, the Host's and the account's in; what each side
//! should become, and what to tell the owner, out. No network, clock or lock.
//!
//! Every value here that holds an address has a `Debug` that does not show it.

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::{Host, Url};

use crate::addon::{Addon, AddonId, ManifestUrl};
use crate::stremio::SyncError;

/// One Addon as the two sides held it at the last sync.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Synced {
    pub id: AddonId,
    pub url: ManifestUrl,
}

impl fmt::Debug for Synced {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Synced").field(&self.id).finish()
    }
}

/// The last sync's list and the account it was made with: a list of another
/// account is not this one's.
#[derive(Clone, PartialEq, Eq)]
pub struct SyncedList {
    /// The user's `_id`, never an e-mail or an address.
    pub account: String,
    pub list: Vec<Synced>,
}

impl fmt::Debug for SyncedList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SyncedList({} entries)", self.list.len())
    }
}

/// The account's Addon list, as read: there is one only where the read worked and
/// held something, so neither a failure nor an empty answer can read as removals.
#[derive(Clone, PartialEq)]
pub struct AccountList(Vec<Value>);

impl AccountList {
    pub fn read(answer: Result<Vec<Value>, SyncError>) -> Result<Self, NoAccountList> {
        match answer {
            Ok(entries) if entries.is_empty() => Err(NoAccountList::Empty),
            Ok(entries) => Ok(Self(entries)),
            Err(error) => Err(NoAccountList::Failed(error)),
        }
    }

    /// The entries as they came: what a copy of the list, or a later read to
    /// see whether it moved, is compared with.
    pub fn entries(&self) -> &[Value] {
        &self.0
    }
}

impl fmt::Debug for AccountList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AccountList({} entries)", self.0.len())
    }
}

/// Why there is no list to merge: nothing is sent and nothing removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAccountList {
    Failed(SyncError),
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountAccess {
    Writable,
    /// The profile may not change Addons.
    ReadOnly,
}

/// The owner's choice at the first sync of a Host that has Addons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstSync {
    Join,
    UseAccount,
}

pub struct SyncInput<'a> {
    /// `None` before the first sync.
    pub last: Option<&'a [Synced]>,
    pub host: &'a [Addon],
    pub account: &'a AccountList,
    pub access: AccountAccess,
    /// Read only at a first sync.
    pub choice: Option<FirstSync>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AddonMerge {
    /// A first sync of a Host with Addons and no choice yet: nothing moves.
    NeedsChoice(Preview),
    Merged(Plan),
}

/// What a first sync would move, by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preview {
    /// The account's Addons this Host would take in.
    pub coming_in: Vec<Named>,
    /// The Host's Addons **Join** would send.
    pub going_out: Vec<Named>,
    /// The Host's Addons the account lacks: **Use the account's** removes them.
    pub only_here: Vec<Named>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Named {
    pub id: AddonId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// What the Host does, in this order.
    pub steps: Vec<Step>,
    /// The account's next list, or `None` to write nothing.
    pub account: Option<Vec<AccountEntry>>,
    /// The list to keep as the last sync. Keep it only once the steps are
    /// carried out and the account, if written, took the write.
    pub remember: Vec<Synced>,
    pub notices: Vec<Notice>,
    last: Vec<Synced>,
}

impl Plan {
    /// A [`Step::Add`] was not carried out: the address did not answer, or
    /// answered with another id. Without this the next merge would read the
    /// missing Addon as removed here.
    pub fn add_failed(&mut self, id: &AddonId) {
        let before = self.last.iter().find(|synced| &synced.id == id);
        match (self.remember.iter().position(|s| &s.id == id), before) {
            (Some(at), Some(before)) => self.remember[at] = before.clone(),
            (Some(at), None) => {
                self.remember.remove(at);
            }
            (None, Some(before)) => self.remember.push(before.clone()),
            (None, None) => {}
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Step {
    /// Fetch the manifest and add it. An id already configured is replaced in
    /// place and keeps whether it is enabled.
    Add {
        id: AddonId,
        name: String,
        url: ManifestUrl,
    },
    Remove(AddonId),
    Disable(AddonId),
    /// The order the configured Addons end in; an id that is not there is skipped.
    Reorder(Vec<AddonId>),
}

impl fmt::Debug for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Add { id, .. } => f.debug_tuple("Add").field(id).finish(),
            Self::Remove(id) => f.debug_tuple("Remove").field(id).finish(),
            Self::Disable(id) => f.debug_tuple("Disable").field(id).finish(),
            Self::Reorder(order) => f.debug_tuple("Reorder").field(order).finish(),
        }
    }
}

/// One entry of the account's next list.
#[derive(Clone, PartialEq)]
pub enum AccountEntry {
    /// As it came.
    Kept(Value),
    New(NewEntry),
}

impl fmt::Debug for AccountEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kept(_) => f.write_str("Kept"),
            Self::New(new) => f.debug_tuple("New").field(&new.id).finish(),
        }
    }
}

/// An entry the Host writes: it needs the manifest as the Addon serves it,
/// which the Host does not keep.
#[derive(Clone, PartialEq)]
pub struct NewEntry {
    pub id: AddonId,
    pub url: ManifestUrl,
    replaces: Option<Value>,
}

impl NewEntry {
    /// The entry to write. One that replaces another keeps what else it held.
    pub fn entry(&self, manifest: Value) -> Value {
        let mut entry = self
            .replaces
            .clone()
            .unwrap_or_else(|| json!({"flags": {"official": false, "protected": false}}));
        entry["manifest"] = manifest;
        entry["transportUrl"] = Value::from(self.url.as_str());
        entry
    }
}

/// Something to tell the owner about one Addon. Never its address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notice {
    pub id: Option<AddonId>,
    pub name: String,
    pub reason: NoticeReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeReason {
    /// The account's address answers only on the machine it runs on.
    ThisMachineOnly,
    /// The same of an address set here, which is therefore not sent.
    NotSent,
    /// The account's address is not one the Host can use.
    UnusableAddress,
    /// The account's entry has no id the Host can read.
    NoUsableId,
    /// The account has this id twice; the first is used and all stay.
    RepeatedId,
    /// Stremio protects it, so it is disabled here instead of removed.
    Protected,
    /// A change made here that the profile may not send.
    ReadOnly,
    /// Its manifest could not be fetched or judged, so it was neither taken in
    /// nor sent.
    NotFetched,
}

/// The configured Addons once the steps are carried out. `added` holds what
/// each [`Step::Add`] fetched; an Add that is not there is not carried out. An
/// id already configured is replaced in place and keeps whether it is enabled.
pub(crate) fn carry_out(steps: &[Step], added: &[Addon], addons: &[Addon]) -> Vec<Addon> {
    let mut next = addons.to_vec();
    for step in steps {
        match step {
            Step::Add { id, .. } => {
                let Some(mut addon) = added.iter().find(|a| a.id() == id).cloned() else {
                    continue;
                };
                match next.iter_mut().find(|held| held.id() == id) {
                    Some(held) => {
                        addon.set_enabled(held.is_enabled());
                        *held = addon;
                    }
                    None => next.push(addon),
                }
            }
            Step::Remove(id) => next.retain(|held| held.id() != id),
            Step::Disable(id) => {
                if let Some(held) = next.iter_mut().find(|held| held.id() == id) {
                    held.set_enabled(false);
                }
            }
            Step::Reorder(order) => next.sort_by_key(|held| {
                order
                    .iter()
                    .position(|id| id == held.id())
                    .unwrap_or(order.len())
            }),
        }
    }
    next
}

/// The last sync's list without the entries that neither side still holds at
/// that address. For when the account was not written: forgetting one can only
/// make the next merge add, never remove.
pub(crate) fn forget_stale(last: &[Synced], host: &[Addon], account: &AccountList) -> Vec<Synced> {
    let known: Vec<(&AddonId, &ManifestUrl)> = last.iter().map(|s| (&s.id, &s.url)).collect();
    let reads: Vec<Read> = account.0.iter().map(|entry| read(entry, &known)).collect();
    last.iter()
        .filter(|synced| {
            host.iter().any(|addon| {
                addon.id() == &synced.id && same(Some(addon.manifest_url()), Some(&synced.url))
            }) || reads.iter().any(|read| {
                read.id.as_ref() == Some(&synced.id)
                    && matches!(&read.address, Address::Usable(url) if same(Some(url), Some(&synced.url)))
            })
        })
        .cloned()
        .collect()
}

enum Address {
    Usable(ManifestUrl),
    ThisMachine,
    Unusable,
}

fn address(transport_url: &str) -> Address {
    let https = match transport_url.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("stremio") => format!("https://{rest}"),
        _ => transport_url.to_owned(),
    };
    if on_this_machine(&https) {
        return Address::ThisMachine;
    }
    let manifest = Url::parse(&https).is_ok_and(|url| url.path().ends_with("/manifest.json"));
    match ManifestUrl::parse(&https) {
        Ok(url) if manifest => Address::Usable(url),
        _ => Address::Unusable,
    }
}

fn on_this_machine(url: &str) -> bool {
    match Url::parse(url).ok().as_ref().and_then(Url::host) {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.');
            name.eq_ignore_ascii_case("localhost")
        }
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => {
            ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|ip| ip.is_loopback())
        }
        None => false,
    }
}

/// The same address however it is spelt.
fn same(a: Option<&ManifestUrl>, b: Option<&ManifestUrl>) -> bool {
    let spelt = |url: &ManifestUrl| {
        Url::parse(url.as_str()).map_or_else(|_| url.as_str().to_owned(), String::from)
    };
    a.map(spelt) == b.map(spelt)
}

/// One account entry as the Host reads it.
struct Read {
    id: Option<AddonId>,
    name: String,
    address: Address,
    protected: bool,
}

/// An entry at an address this Host or its last sync knows is that Addon,
/// because the account tells entries apart by address.
fn read(entry: &Value, known: &[(&AddonId, &ManifestUrl)]) -> Read {
    let address = address(entry["transportUrl"].as_str().unwrap_or_default());
    let known = match &address {
        Address::Usable(url) => known
            .iter()
            .find(|(_, held)| same(Some(held), Some(url)))
            .map(|(id, _)| (*id).clone()),
        _ => None,
    };
    let id = known.or_else(|| AddonId::parse(entry["manifest"]["id"].as_str()?).ok());
    let name = entry["manifest"]["name"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| id.as_ref().map(ToString::to_string))
        .unwrap_or_default();
    Read {
        id,
        name,
        address,
        protected: entry["flags"]["protected"].as_bool().unwrap_or(false),
    }
}

/// The account entry the Host uses for an id.
struct Used {
    at: usize,
    url: ManifestUrl,
    name: String,
    protected: bool,
}

enum Move {
    Keep,
    Drop,
    Put(ManifestUrl),
}

struct Decision {
    host: Option<ManifestUrl>,
    account: Move,
    disable: bool,
}

pub fn merge_addons(input: SyncInput<'_>) -> AddonMerge {
    let SyncInput {
        last,
        host,
        account,
        access,
        choice,
    } = input;
    let held: HashMap<&AddonId, &Addon> = host.iter().map(|addon| (addon.id(), addon)).collect();
    let known: Vec<(&AddonId, &ManifestUrl)> = host
        .iter()
        .map(|addon| (addon.id(), addon.manifest_url()))
        .chain(last.into_iter().flatten().map(|s| (&s.id, &s.url)))
        .collect();
    let reads: Vec<Read> = account.0.iter().map(|entry| read(entry, &known)).collect();

    let mut used: HashMap<AddonId, Used> = HashMap::new();
    let mut account_order = Vec::new();
    let mut count: HashMap<&AddonId, usize> = HashMap::new();
    for (at, entry) in reads.iter().enumerate() {
        let Some(id) = &entry.id else { continue };
        *count.entry(id).or_default() += 1;
        let Address::Usable(url) = &entry.address else {
            continue;
        };
        if !used.contains_key(id) {
            account_order.push(id.clone());
            used.insert(
                id.clone(),
                Used {
                    at,
                    url: url.clone(),
                    name: entry.name.clone(),
                    protected: entry.protected,
                },
            );
        }
    }
    // Held by the account only at an address the Host cannot take: not a removal.
    let untakeable = |id: &AddonId| count.contains_key(id) && !used.contains_key(id);
    let name_of = |id: &AddonId| {
        held.get(id)
            .map(|addon| addon.manifest().name.clone())
            .or_else(|| used.get(id).map(|used| used.name.clone()))
            .unwrap_or_else(|| id.to_string())
    };

    if last.is_none() && !host.is_empty() && choice.is_none() {
        let named = |id: &AddonId| Named {
            id: id.clone(),
            name: name_of(id),
        };
        let only_here: Vec<&Addon> = host
            .iter()
            .filter(|addon| !used.contains_key(addon.id()) && !untakeable(addon.id()))
            .collect();
        return AddonMerge::NeedsChoice(Preview {
            coming_in: account_order
                .iter()
                .filter(|id| !held.contains_key(id))
                .map(named)
                .collect(),
            going_out: only_here
                .iter()
                .filter(|addon| {
                    access == AccountAccess::Writable
                        && !on_this_machine(addon.manifest_url().as_str())
                })
                .map(|addon| named(addon.id()))
                .collect(),
            only_here: only_here.iter().map(|addon| named(addon.id())).collect(),
        });
    }

    let last = last.unwrap_or_default().to_vec();
    // "Use the account's" is a last sync that matches the Host: only the account
    // has changed since.
    let base: Vec<Synced> = if input.last.is_none() && choice == Some(FirstSync::UseAccount) {
        host.iter()
            .map(|addon| Synced {
                id: addon.id().clone(),
                url: addon.manifest_url().clone(),
            })
            .collect()
    } else {
        last.clone()
    };
    let based: HashMap<&AddonId, &ManifestUrl> = base.iter().map(|s| (&s.id, &s.url)).collect();

    let mut notices = Vec::new();
    let mut repeated = HashSet::new();
    for entry in &reads {
        let reason = match (&entry.address, &entry.id) {
            (Address::ThisMachine, _) => Some(NoticeReason::ThisMachineOnly),
            (Address::Unusable, _) => Some(NoticeReason::UnusableAddress),
            (Address::Usable(_), None) => Some(NoticeReason::NoUsableId),
            (Address::Usable(_), Some(_)) => None,
        };
        let twice = entry
            .id
            .as_ref()
            .is_some_and(|id| count[id] > 1 && repeated.insert(id));
        for reason in reason
            .into_iter()
            .chain(twice.then_some(NoticeReason::RepeatedId))
        {
            notices.push(Notice {
                id: entry.id.clone(),
                name: entry.name.clone(),
                reason,
            });
        }
    }

    let mut decisions: HashMap<&AddonId, Decision> = HashMap::new();
    let mut said: HashMap<&AddonId, NoticeReason> = HashMap::new();
    let every = host
        .iter()
        .map(Addon::id)
        .chain(&account_order)
        .chain(base.iter().map(|s| &s.id));
    for id in every {
        if decisions.contains_key(id) {
            continue;
        }
        let here = held.get(id).map(|addon| addon.manifest_url());
        let there = used.get(id).map(|used| &used.url);
        let before = based.get(id).copied();
        let mut decision = Decision {
            host: here.cloned(),
            account: Move::Keep,
            disable: false,
        };
        if !untakeable(id) {
            // The side that changed since the last sync wins, the account's if
            // both did.
            let account_changed = !same(there, before);
            let winner = if account_changed { there } else { here };
            match (winner, there) {
                (None, Some(url)) if used[id].protected => {
                    decision.host = Some(url.clone());
                    decision.disable = true;
                    said.insert(id, NoticeReason::Protected);
                }
                (None, there) => {
                    decision.host = None;
                    // Removed here; twice in the account, both stay.
                    if here.is_none() && there.is_some() && count[id] == 1 {
                        decision.account = Move::Drop;
                    }
                }
                (Some(url), there) => {
                    if !same(here, Some(url)) {
                        decision.host = Some(url.clone());
                    }
                    if !account_changed && !same(there, Some(url)) {
                        if on_this_machine(url.as_str()) {
                            said.insert(id, NoticeReason::NotSent);
                        } else {
                            decision.account = Move::Put(url.clone());
                        }
                    }
                }
            }
        }
        if access == AccountAccess::ReadOnly && !matches!(decision.account, Move::Keep) {
            decision.account = Move::Keep;
            said.insert(id, NoticeReason::ReadOnly);
        }
        decisions.insert(id, decision);
    }

    let stays_in_account = |id: &AddonId| match decisions[id].account {
        Move::Keep => used.contains_key(id),
        Move::Drop => false,
        Move::Put(_) => true,
    };
    let stays_here = |id: &AddonId| decisions.get(id).is_some_and(|d| d.host.is_some());

    let host_order: Vec<AddonId> = host.iter().map(|addon| addon.id().clone()).collect();
    let base_order: Vec<&AddonId> = base.iter().map(|s| &s.id).collect();
    let common =
        |id: &AddonId| held.contains_key(id) && used.contains_key(id) && based.contains_key(id);
    let reordered = |order: &[AddonId]| {
        !order
            .iter()
            .filter(|id| common(id))
            .eq(base_order.iter().copied().filter(|id| common(id)))
    };
    let (primary, secondary) = if reordered(&account_order) || !reordered(&host_order) {
        (&account_order, &host_order)
    } else {
        (&host_order, &account_order)
    };
    let kept = |id: &AddonId| stays_here(id) || stays_in_account(id);
    let mut order: Vec<AddonId> = primary.iter().filter(|id| kept(id)).cloned().collect();
    let others: Vec<&AddonId> = secondary.iter().filter(|id| kept(id)).collect();
    for (at, id) in others.iter().enumerate() {
        if !order.contains(id) {
            let to = beside(&order, &others, at);
            order.insert(to, (*id).clone());
        }
    }

    let target: Vec<AddonId> = order.iter().filter(|id| stays_here(id)).cloned().collect();
    let mut steps: Vec<Step> = host_order
        .iter()
        .filter(|id| !stays_here(id))
        .map(|id| Step::Remove(id.clone()))
        .collect();
    let mut after: Vec<AddonId> = host_order
        .iter()
        .filter(|id| stays_here(id))
        .cloned()
        .collect();
    let mut disabled = Vec::new();
    for id in &target {
        let decision = &decisions[id];
        let Some(url) = &decision.host else { continue };
        if held.get(id).map(|addon| addon.manifest_url()) != Some(url) {
            steps.push(Step::Add {
                id: id.clone(),
                name: name_of(id),
                url: url.clone(),
            });
            if !held.contains_key(id) {
                after.push(id.clone());
            }
        }
        if decision.disable {
            disabled.push(Step::Disable(id.clone()));
        }
    }
    steps.append(&mut disabled);
    if after != target {
        steps.push(Step::Reorder(target));
    }

    let write = (access == AccountAccess::Writable)
        .then(|| next_list(&account.0, &reads, &used, &decisions, &order));
    let mut remember: Vec<Synced> = match &write {
        Some(next) => next
            .iter()
            .filter_map(|(slot, entry)| {
                let Slot::Used(id) = slot else { return None };
                let url = match entry {
                    AccountEntry::New(new) => new.url.clone(),
                    AccountEntry::Kept(_) => used[id].url.clone(),
                };
                Some(Synced {
                    id: id.clone(),
                    url,
                })
            })
            .collect(),
        None => account_order
            .iter()
            .map(|id| Synced {
                id: id.clone(),
                url: used[id].url.clone(),
            })
            .collect(),
    };
    remember.extend(base.iter().filter(|s| untakeable(&s.id)).cloned());

    for id in order.iter().chain(base.iter().map(|s| &s.id)) {
        if let Some(reason) = said.remove(id) {
            notices.push(Notice {
                id: Some(id.clone()),
                name: name_of(id),
                reason,
            });
        }
    }

    let account = write
        .map(|next| next.into_iter().map(|(_, entry)| entry).collect::<Vec<_>>())
        .filter(|next| {
            !next.iter().eq(account
                .0
                .iter()
                .cloned()
                .map(AccountEntry::Kept)
                .collect::<Vec<_>>()
                .iter())
        });

    AddonMerge::Merged(Plan {
        steps,
        account,
        remember,
        notices,
        last,
    })
}

/// Where `others[at]` goes in `order`: after its nearest predecessor there, else
/// before its nearest successor, else last.
fn beside(order: &[AddonId], others: &[&AddonId], at: usize) -> usize {
    let found = |id: &&AddonId| order.iter().position(|held| held == *id);
    others[..at]
        .iter()
        .rev()
        .find_map(found)
        .map(|before| before + 1)
        .or_else(|| others[at + 1..].iter().find_map(found))
        .unwrap_or(order.len())
}

enum Slot {
    /// The entry the Host uses for this id.
    Used(AddonId),
    /// Another usable entry of an id.
    Twin(AddonId),
    Other,
}

/// The account's list with the decisions taken. Entries the Host does not use
/// keep their places, and the used ones fill the rest in `order`.
fn next_list(
    entries: &[Value],
    reads: &[Read],
    used: &HashMap<AddonId, Used>,
    decisions: &HashMap<&AddonId, Decision>,
    order: &[AddonId],
) -> Vec<(Slot, AccountEntry)> {
    let entry_of = |id: &AddonId| {
        let old = used.get(id).map(|used| entries[used.at].clone());
        match (&decisions[id].account, old) {
            (Move::Put(url), replaces) => AccountEntry::New(NewEntry {
                id: id.clone(),
                url: url.clone(),
                replaces,
            }),
            (_, old) => AccountEntry::Kept(old.unwrap_or_default()),
        }
    };
    let mut moving = order
        .iter()
        .filter(|id| used.contains_key(id) && !matches!(decisions[*id].account, Move::Drop));
    let mut next = Vec::new();
    for (at, (entry, read)) in entries.iter().zip(reads).enumerate() {
        match &read.id {
            Some(id) if used.get(id).is_some_and(|used| used.at == at) => {
                if !matches!(decisions[id].account, Move::Drop) {
                    if let Some(id) = moving.next() {
                        next.push((Slot::Used(id.clone()), entry_of(id)));
                    }
                }
            }
            id => {
                let slot = match (id, &read.address) {
                    (Some(id), Address::Usable(_)) => Slot::Twin(id.clone()),
                    _ => Slot::Other,
                };
                next.push((slot, AccountEntry::Kept(entry.clone())));
            }
        }
    }

    let position = |next: &[(Slot, AccountEntry)], wanted: &AddonId| {
        next.iter()
            .position(|(slot, _)| matches!(slot, Slot::Used(id) if id == wanted))
    };
    for (at, id) in order.iter().enumerate() {
        if used.contains_key(id) || !matches!(decisions[id].account, Move::Put(_)) {
            continue;
        }
        let to = order[..at]
            .iter()
            .rev()
            .find_map(|before| position(&next, before))
            .map(|before| before + 1)
            .or_else(|| {
                order[at + 1..]
                    .iter()
                    .find_map(|after| position(&next, after))
            })
            .unwrap_or(next.len());
        next.insert(to, (Slot::Used(id.clone()), entry_of(id)));
    }

    // A twin moved ahead of the used entry would become the one the Host uses.
    for id in order {
        let Some(mut at) = position(&next, id) else {
            continue;
        };
        while let Some(early) = next[..at]
            .iter()
            .rposition(|(slot, _)| matches!(slot, Slot::Twin(twin) if twin == id))
        {
            let twin = next.remove(early);
            next.insert(at, twin);
            at -= 1;
        }
    }
    next
}
