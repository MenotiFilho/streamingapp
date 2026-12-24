//! The three-way merge of the Addon list with the account's (ADR-0060 §3, #549).

use host_core::{
    merge_addons, AccountAccess, AccountEntry, AccountList, Addon, AddonId, AddonMerge, FirstSync,
    FixtureStremio, Manifest, ManifestUrl, NoAccountList, Notice, NoticeReason, Plan, Step,
    StremioApi, SyncError, SyncInput, Synced,
};
use serde_json::{json, Value};

fn id(name: &str) -> AddonId {
    AddonId::parse(name).expect("an id")
}

fn url(name: &str) -> String {
    format!("https://{name}.example.org/manifest.json")
}

fn manifest(name: &str) -> Value {
    json!({"id": name, "name": name.to_uppercase(), "version": "1.0.0",
           "resources": ["stream"], "types": ["movie"], "catalogs": []})
}

fn at(name: &str, address: &str) -> Addon {
    Addon::new(
        ManifestUrl::parse(address).expect("a manifest URL"),
        Manifest::parse(&manifest(name).to_string()).expect("a manifest"),
    )
}

fn addon(name: &str) -> Addon {
    at(name, &url(name))
}

fn addons(names: &[&str]) -> Vec<Addon> {
    names.iter().map(|name| addon(name)).collect()
}

fn entry_at(name: &str, address: &str) -> Value {
    json!({"manifest": manifest(name), "transportUrl": address, "transportName": "",
           "flags": {"official": false, "protected": false}, "unread": {"kept": [name]}})
}

fn entry(name: &str) -> Value {
    entry_at(name, &url(name))
}

fn protected(name: &str) -> Value {
    let mut entry = entry(name);
    entry["flags"]["protected"] = json!(true);
    entry
}

fn entries(names: &[&str]) -> Vec<Value> {
    names.iter().map(|name| entry(name)).collect()
}

fn synced_at(name: &str, address: &str) -> Synced {
    Synced {
        id: id(name),
        url: ManifestUrl::parse(address).expect("a manifest URL"),
    }
}

fn synced(names: &[&str]) -> Vec<Synced> {
    names
        .iter()
        .map(|name| synced_at(name, &url(name)))
        .collect()
}

fn list(entries: &[Value]) -> AccountList {
    AccountList::read(Ok(entries.to_vec())).expect("a list")
}

fn run(
    last: Option<&[Synced]>,
    host: &[Addon],
    account: &[Value],
    access: AccountAccess,
    choice: Option<FirstSync>,
) -> AddonMerge {
    merge_addons(SyncInput {
        last,
        host,
        account: &list(account),
        access,
        choice,
    })
}

fn plan(last: &[Synced], host: &[Addon], account: &[Value]) -> Plan {
    merged(run(
        Some(last),
        host,
        account,
        AccountAccess::Writable,
        None,
    ))
}

fn merged(outcome: AddonMerge) -> Plan {
    match outcome {
        AddonMerge::Merged(plan) => plan,
        AddonMerge::NeedsChoice(_) => panic!("asked for a choice"),
    }
}

/// Carry the steps out as the Host does: an added id takes its place or goes last.
fn apply(host: &[Addon], steps: &[Step]) -> Vec<Addon> {
    let mut next = host.to_vec();
    for step in steps {
        match step {
            Step::Add { id, url, .. } => {
                let added = at(id.as_str(), url.as_str());
                match next.iter_mut().find(|held| held.id() == id) {
                    Some(held) => *held = added.with_enabled(held.is_enabled()),
                    None => next.push(added),
                }
            }
            Step::Remove(id) => next.retain(|held| held.id() != id),
            Step::Disable(id) => next
                .iter_mut()
                .filter(|held| held.id() == id)
                .for_each(|held| held.set_enabled(false)),
            Step::Reorder(order) => {
                next.sort_by_key(|held| order.iter().position(|id| id == held.id()))
            }
        }
    }
    next
}

fn written(plan: &Plan, account: &[Value]) -> Vec<Value> {
    match &plan.account {
        None => account.to_vec(),
        Some(next) => next
            .iter()
            .map(|slot| match slot {
                AccountEntry::Kept(value) => value.clone(),
                AccountEntry::New(new) => new.entry(manifest(new.id.as_str())),
            })
            .collect(),
    }
}

fn names(host: &[Addon]) -> Vec<&str> {
    host.iter().map(|addon| addon.id().as_str()).collect()
}

fn ids(entries: &[Value]) -> Vec<&str> {
    entries
        .iter()
        .map(|entry| entry["manifest"]["id"].as_str().expect("an id"))
        .collect()
}

fn reasons(notices: &[Notice]) -> Vec<(Option<&str>, NoticeReason)> {
    notices
        .iter()
        .map(|notice| (notice.id.as_ref().map(AddonId::as_str), notice.reason))
        .collect()
}

/// Both sides after the plan, having checked that merging them again changes
/// nothing.
fn settle(
    last: &[Synced],
    host: &[Addon],
    account: &[Value],
    access: AccountAccess,
) -> (Vec<Addon>, Vec<Value>, Plan) {
    let first = merged(run(Some(last), host, account, access, None));
    let host = apply(host, &first.steps);
    let account = written(&first, account);
    let again = merged(run(Some(&first.remember), &host, &account, access, None));
    assert_eq!(again.steps, vec![], "a second merge moved the Host");
    assert!(again.account.is_none(), "a second merge wrote");
    assert_eq!(again.remember, first.remember);
    (host, account, first)
}

fn settled(last: &[Synced], host: &[Addon], account: &[Value]) -> (Vec<Addon>, Vec<Value>, Plan) {
    settle(last, host, account, AccountAccess::Writable)
}

#[test]
fn an_addon_added_here_goes_to_the_account() {
    let (host, account, _) = settled(&synced(&["a"]), &addons(&["a", "b"]), &entries(&["a"]));
    assert_eq!(names(&host), ["a", "b"]);
    assert_eq!(ids(&account), ["a", "b"]);
    assert_eq!(account[1]["transportUrl"], url("b"));
    assert_eq!(
        account[1]["flags"],
        json!({"official": false, "protected": false})
    );
    assert_eq!(account[1]["manifest"], manifest("b"));
}

#[test]
fn an_addon_added_in_the_account_comes_to_the_host() {
    let (host, _, plan) = settled(&synced(&["a"]), &addons(&["a"]), &entries(&["a", "b"]));
    assert_eq!(names(&host), ["a", "b"]);
    assert!(plan.account.is_none());
}

#[test]
fn an_addon_removed_here_leaves_the_account() {
    let (_, account, _) = settled(&synced(&["a", "b"]), &addons(&["a"]), &entries(&["a", "b"]));
    assert_eq!(ids(&account), ["a"]);
}

#[test]
fn an_addon_removed_in_the_account_leaves_the_host() {
    let (host, _, plan) = settled(&synced(&["a", "b"]), &addons(&["a", "b"]), &entries(&["a"]));
    assert_eq!(names(&host), ["a"]);
    assert_eq!(plan.steps, vec![Step::Remove(id("b"))]);
    assert!(plan.account.is_none());
}

#[test]
fn an_order_changed_here_is_the_accounts() {
    let (_, account, _) = settled(
        &synced(&["a", "b", "c"]),
        &addons(&["c", "a", "b"]),
        &entries(&["a", "b", "c"]),
    );
    assert_eq!(ids(&account), ["c", "a", "b"]);
}

#[test]
fn an_order_changed_in_the_account_is_the_hosts() {
    let (host, _, plan) = settled(
        &synced(&["a", "b", "c"]),
        &addons(&["a", "b", "c"]),
        &entries(&["b", "c", "a"]),
    );
    assert_eq!(names(&host), ["b", "c", "a"]);
    assert!(plan.account.is_none());
}

#[test]
fn an_order_changed_on_both_is_the_accounts() {
    let (host, _, plan) = settled(
        &synced(&["a", "b", "c"]),
        &addons(&["c", "a", "b"]),
        &entries(&["b", "a", "c"]),
    );
    assert_eq!(names(&host), ["b", "a", "c"]);
    assert!(plan.account.is_none());
}

#[test]
fn an_account_that_failed_or_answered_empty_is_no_list_to_merge() {
    let failed = SyncError::Unreachable {
        detail: "down".to_owned(),
    };
    assert_eq!(
        AccountList::read(Err(failed.clone())).err(),
        Some(NoAccountList::Failed(failed))
    );
    assert_eq!(
        AccountList::read(Ok(Vec::new())).err(),
        Some(NoAccountList::Empty)
    );
}

#[test]
fn a_disabled_addon_stays_in_the_account() {
    let host = vec![addon("a"), addon("b").with_enabled(false)];
    let (host, _, plan) = settled(&synced(&["a", "b"]), &host, &entries(&["a", "b"]));
    assert!(!host[1].is_enabled());
    assert_eq!(plan.steps, vec![]);
    assert!(plan.account.is_none());
}

#[test]
fn a_protected_addon_removed_here_comes_back_disabled() {
    let account = vec![entry("a"), protected("b")];
    let (host, _, plan) = settled(&synced(&["a", "b"]), &addons(&["a"]), &account);
    assert_eq!(names(&host), ["a", "b"]);
    assert!(!host[1].is_enabled());
    assert!(plan.account.is_none());
    assert_eq!(
        reasons(&plan.notices),
        [(Some("b"), NoticeReason::Protected)]
    );
}

#[test]
fn the_first_of_two_entries_with_one_id_is_used_and_both_stay() {
    let second = url("second");
    let account = vec![entry("a"), entry_at("a", &second)];
    let (host, written, plan) = settled(&[], &[], &account);
    assert_eq!(host, addons(&["a"]));
    assert_eq!(written, account);
    assert_eq!(
        reasons(&plan.notices),
        [(Some("a"), NoticeReason::RepeatedId)]
    );
}

#[test]
fn a_repeated_id_removed_here_stays_twice_in_the_account() {
    let account = vec![entry("a"), entry_at("a", &url("second")), entry("b")];
    let (host, written, _) = settled(&synced(&["a", "b"]), &addons(&["b"]), &account);
    assert_eq!(names(&host), ["b"]);
    assert_eq!(written, account);
}

#[test]
fn reordering_never_puts_the_second_entry_of_an_id_first() {
    let account = vec![entry("a"), entry_at("a", &url("second")), entry("b")];
    let (_, written, _) = settled(&synced(&["a", "b"]), &addons(&["b", "a"]), &account);
    assert_eq!(ids(&written), ["b", "a", "a"]);
    assert_eq!(written[1]["transportUrl"], url("a"));
}

#[test]
fn a_loopback_address_in_the_account_stays_there_and_is_not_taken_in() {
    for address in [
        "http://localhost:7000/manifest.json",
        "http://127.0.0.2/manifest.json",
        "http://[::1]:11470/manifest.json",
        "stremio://LOCALHOST/manifest.json",
    ] {
        let account = vec![entry_at("local", address), entry("a")];
        let (host, written, plan) = settled(&[], &[], &account);
        assert_eq!(names(&host), ["a"], "{address}");
        assert_eq!(written, account);
        assert_eq!(
            reasons(&plan.notices),
            [(Some("local"), NoticeReason::ThisMachineOnly)]
        );
        assert_eq!(plan.notices[0].name, "LOCAL");
    }
}

#[test]
fn a_private_lan_address_is_taken_in() {
    let account = vec![entry_at("a", "http://192.168.1.20:7000/manifest.json")];
    let (host, _, _) = settled(&[], &[], &account);
    assert_eq!(names(&host), ["a"]);
}

#[test]
fn a_loopback_addon_added_here_is_not_sent() {
    let local = at("local", "http://127.0.0.1:7000/manifest.json");
    let host = vec![local, addon("a")];
    let (next, _, plan) = settled(&synced(&["a"]), &host, &entries(&["a"]));
    assert_eq!(next, host);
    assert!(plan.account.is_none());
    assert_eq!(
        reasons(&plan.notices),
        [(Some("local"), NoticeReason::NotSent)]
    );
}

#[test]
fn a_read_only_profile_is_followed_and_never_written() {
    let (host, _, plan) = settle(
        &synced(&["a", "b"]),
        &addons(&["a", "mine"]),
        &entries(&["a", "b", "theirs"]),
        AccountAccess::ReadOnly,
    );
    assert_eq!(names(&host), ["a", "mine", "theirs"]);
    assert!(plan.account.is_none());
    assert_eq!(
        reasons(&plan.notices),
        [
            (Some("mine"), NoticeReason::ReadOnly),
            (Some("b"), NoticeReason::ReadOnly)
        ]
    );
}

#[test]
fn a_host_with_no_addons_takes_the_accounts() {
    let plan = merged(run(
        None,
        &[],
        &entries(&["a", "b"]),
        AccountAccess::Writable,
        None,
    ));
    assert_eq!(names(&apply(&[], &plan.steps)), ["a", "b"]);
    assert!(plan.account.is_none());
    assert_eq!(plan.remember, synced(&["a", "b"]));
}

#[test]
fn a_host_with_addons_is_asked_first_and_told_what_would_move() {
    let host = vec![
        addon("mine"),
        at("local", "http://localhost/manifest.json"),
        addon("both"),
    ];
    let outcome = run(
        None,
        &host,
        &entries(&["both", "theirs"]),
        AccountAccess::Writable,
        None,
    );
    let AddonMerge::NeedsChoice(preview) = outcome else {
        panic!("nothing was asked");
    };
    let named = |list: &[host_core::Named]| {
        list.iter()
            .map(|named| named.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(named(&preview.coming_in), ["THEIRS"]);
    assert_eq!(named(&preview.going_out), ["MINE"]);
    assert_eq!(named(&preview.only_here), ["MINE", "LOCAL"]);
}

#[test]
fn join_keeps_both_lists() {
    let host = addons(&["mine", "both"]);
    let account = entries(&["both", "theirs"]);
    let plan = merged(run(
        None,
        &host,
        &account,
        AccountAccess::Writable,
        Some(FirstSync::Join),
    ));
    let next = apply(&host, &plan.steps);
    assert_eq!(names(&next), ["mine", "both", "theirs"]);
    assert_eq!(ids(&written(&plan, &account)), ["mine", "both", "theirs"]);
}

#[test]
fn using_the_accounts_replaces_the_hosts_and_writes_nothing() {
    let host = vec![
        addon("mine"),
        addon("b"),
        at("a", &url("old")),
        at("local", "http://localhost/manifest.json"),
    ];
    let account = entries(&["a", "b"]);
    let plan = merged(run(
        None,
        &host,
        &account,
        AccountAccess::Writable,
        Some(FirstSync::UseAccount),
    ));
    assert_eq!(apply(&host, &plan.steps), addons(&["a", "b"]));
    assert!(plan.account.is_none());
    assert_eq!(plan.remember, synced(&["a", "b"]));
}

#[test]
fn an_address_changed_here_replaces_the_accounts_entry_keeping_what_is_unread() {
    let host = vec![at("a", &url("new"))];
    let (_, account, _) = settled(&synced(&["a"]), &host, &entries(&["a"]));
    assert_eq!(account.len(), 1);
    assert_eq!(account[0]["transportUrl"], url("new"));
    assert_eq!(account[0]["unread"], json!({"kept": ["a"]}));
}

#[test]
fn an_address_changed_in_the_account_or_on_both_is_the_accounts() {
    for here in [url("a"), url("mine")] {
        let account = vec![entry_at("a", &url("theirs"))];
        let (host, _, plan) = settled(&synced(&["a"]), &[at("a", &here)], &account);
        assert_eq!(host, vec![at("a", &url("theirs"))]);
        assert!(plan.account.is_none());
    }
}

#[test]
fn a_stremio_address_is_the_https_one() {
    let account = vec![entry_at("a", "stremio://a.example.org/manifest.json")];
    let (host, _, plan) = settled(&synced(&["a"]), &addons(&["a"]), &account);
    assert_eq!(host, addons(&["a"]));
    assert_eq!(plan.steps, vec![]);
    assert!(plan.account.is_none());
}

#[test]
fn entries_the_host_cannot_use_stay_where_they_are() {
    let account = vec![
        entry_at("ftp", "ftp://example.org/manifest.json"),
        entry("a"),
        entry_at("page", "https://example.org/addon"),
        entry("b"),
        json!({"transportUrl": url("anonymous"), "odd": 1}),
    ];
    let (_, written, plan) = settled(&synced(&["a"]), &addons(&["c", "a"]), &account);
    assert_eq!(written[0], account[0]);
    assert_eq!(written[1]["transportUrl"], url("c"));
    assert_eq!(written[2..], account[1..]);
    assert_eq!(
        reasons(&plan.notices),
        [
            (Some("ftp"), NoticeReason::UnusableAddress),
            (Some("page"), NoticeReason::UnusableAddress),
            (None, NoticeReason::NoUsableId),
        ]
    );
}

#[test]
fn an_addon_the_account_holds_at_an_unusable_address_is_not_removed() {
    let account = vec![entry_at("a", "http://localhost/manifest.json")];
    let (host, _, plan) = settled(&synced(&["a"]), &addons(&["a"]), &account);
    assert_eq!(names(&host), ["a"]);
    assert_eq!(plan.steps, vec![]);
}

#[test]
fn an_entry_at_the_hosts_own_address_is_that_addon_whatever_its_manifest_says() {
    let account = vec![entry_at("renamed", &url("a"))];
    let (host, _, plan) = settled(&[], &addons(&["a"]), &account);
    assert_eq!(names(&host), ["a"]);
    assert!(plan.account.is_none());
    assert_eq!(plan.steps, vec![]);
}

#[test]
fn an_addon_that_could_not_be_added_is_not_read_as_removed() {
    let account = vec![entry("a"), protected("p"), entry_at("c", &url("moved"))];
    let last = synced(&["p", "c"]);
    let host = addons(&["c"]);
    let mut plan = plan(&last, &host, &account);
    for failed in ["a", "p", "c"] {
        plan.add_failed(&id(failed));
    }
    assert_eq!(plan.remember, [synced(&["p"]), synced(&["c"])].concat());

    let again = self::plan(&plan.remember, &host, &account);
    assert!(again.account.is_none());
    let adds = again
        .steps
        .iter()
        .filter(|step| matches!(step, Step::Add { .. }));
    assert_eq!(adds.count(), 3);
    assert!(again.steps.contains(&Step::Disable(id("p"))));
}

#[test]
fn an_address_never_shows_in_a_debug_line() {
    let host = vec![at("a", "https://secret.example.org/manifest.json")];
    let account = vec![entry_at("b", "https://secret.example.org/b/manifest.json")];
    let last = [synced_at("c", "https://secret.example.org/c/manifest.json")];
    let plan = plan(&last, &host, &account);
    let shown = format!("{plan:?} {:?} {last:?}", list(&account));
    let fixture = FixtureStremio::new().holding_addons(account.clone());
    let failed = fixture.addon_collection("secret-key");
    assert!(!format!("{shown} {fixture:?} {failed:?}").contains("secret."));
}

#[test]
fn the_fixture_holds_a_list_records_fails_and_answers_empty() {
    let account = FixtureStremio::new()
        .with_account("me@example.org", "pw", "KEY")
        .holding_addons(entries(&["a"]));
    assert_eq!(account.addon_collection("KEY"), Ok(entries(&["a"])));

    account
        .set_addon_collection("KEY", &entries(&["b"]))
        .expect("written");
    assert_eq!(account.stored_addons(), entries(&["b"]));

    account.answering_no_addons();
    assert_eq!(account.addon_collection("KEY"), Ok(Vec::new()));

    account.failing_library();
    assert!(account.addon_collection("KEY").is_err());
    assert_eq!(
        account.calls(),
        [
            "addon_collection",
            "set_addon_collection",
            "addon_collection",
            "addon_collection"
        ]
    );
}

/// A small fixed generator: the lists are many, and the run is the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }

    /// Some of five ids, in any order, each at one of a few addresses.
    fn list(&mut self, addresses: u64) -> Vec<(&'static str, String)> {
        let mut pool = vec!["a", "b", "c", "d", "e"];
        let mut list = Vec::new();
        while !pool.is_empty() && self.roll(6) > 0 {
            let name = pool.remove(self.roll(pool.len() as u64) as usize);
            let address = match self.roll(addresses) {
                1 => url(&format!("{name}-other")),
                2 => format!("http://localhost/{name}/manifest.json"),
                _ => url(name),
            };
            list.push((name, address));
        }
        list
    }
}

#[test]
fn any_lists_settle_in_one_merge_and_keep_what_both_hold() {
    let mut dice = Dice(549);
    for round in 0..4000 {
        let last: Vec<Synced> = dice
            .list(2)
            .iter()
            .map(|(name, address)| synced_at(name, address))
            .collect();
        let host: Vec<Addon> = dice
            .list(3)
            .iter()
            .map(|(name, address)| at(name, address))
            .collect();
        let mut account: Vec<Value> = dice
            .list(3)
            .iter()
            .map(|(name, address)| {
                if dice.roll(5) == 0 {
                    let mut entry = entry_at(name, address);
                    entry["flags"]["protected"] = json!(true);
                    entry
                } else {
                    entry_at(name, address)
                }
            })
            .collect();
        if dice.roll(3) == 0 && !account.is_empty() {
            let twin = account[0]["manifest"]["id"].as_str().expect("an id");
            let twin = entry_at(twin, &url("twin"));
            account.push(twin);
        }
        account.push(entry_at("z", "https://example.org/unusable"));
        let access = if dice.roll(4) == 0 {
            AccountAccess::ReadOnly
        } else {
            AccountAccess::Writable
        };

        let (next, written, plan) = settle(&last, &host, &account, access);

        for held in &host {
            let in_both = account.iter().any(|entry| {
                entry["manifest"]["id"] == held.id().as_str()
                    && entry["transportUrl"]
                        .as_str()
                        .is_some_and(|url| !url.contains("localhost"))
            });
            if in_both {
                assert!(
                    next.iter().any(|addon| addon.id() == held.id()),
                    "round {round}: {} left the Host",
                    held.id()
                );
                assert!(
                    ids(&written).contains(&held.id().as_str()),
                    "round {round}: {} left the account",
                    held.id()
                );
            }
        }
        if let Some(next) = &plan.account {
            let next: Vec<Value> = written_from(next);
            assert_ne!(next, account, "round {round}: wrote what was there");
        }
        assert!(written.contains(account.last().expect("the unusable one")));
    }
}

fn written_from(slots: &[AccountEntry]) -> Vec<Value> {
    slots
        .iter()
        .map(|slot| match slot {
            AccountEntry::Kept(value) => value.clone(),
            AccountEntry::New(new) => new.entry(manifest(new.id.as_str())),
        })
        .collect()
}

#[test]
fn an_account_and_a_host_that_did_not_change_write_nothing() {
    let mut dice = Dice(60);
    for _ in 0..1000 {
        let held = dice.list(2);
        if held.is_empty() {
            continue;
        }
        let last: Vec<Synced> = held.iter().map(|(n, a)| synced_at(n, a)).collect();
        let host: Vec<Addon> = held.iter().map(|(n, a)| at(n, a)).collect();
        let account: Vec<Value> = held.iter().map(|(n, a)| entry_at(n, a)).collect();
        let plan = plan(&last, &host, &account);
        assert!(plan.account.is_none());
        assert_eq!(plan.steps, vec![]);
    }
}
