# Addons are kept in step with the Stremio account, by permission

> **Amended 2026-12-28.** The permission, the last synced list and the pulls are
> each Account profile's (§1, §3, §4). A profile's Addons are first read without
> the permission, and one that may not manage Addons cannot add, remove or reorder
> them in the Host
> ([ADR-0063](0063-account-profiles-are-chosen-in-the-host.md)).

Decision date: 2026-12-24 (map [#544](https://github.com/MenotiFilho/streamingapp/issues/544)).
Amends [ADR-0009](0009-blocking-fetcher-addon-identity-and-the-manifest-url.md) and
[ADR-0016](0016-optional-stremio-account-sync.md) §8.

## 1. An address may go to the account

ADR-0009 says an Addon's address never leaves the Host, because it often carries
access to a paid service. Keeping Addons in step sends it to the owner's Stremio
account, so this is a second exception, after the Data file
([ADR-0055](0055-the-owners-data-goes-out-to-a-file-of-their-own.md)). It goes to
`api.strem.io` and nowhere else: still not into a Snapshot, the wire, a log or an
error.

**It is a preference, apart from being signed in.** ADR-0016 §8 refused a switch
for sync, since holding the account *is* sync. That stays true of Watch progress.
Addons differ because something private leaves. It is off for whoever is already
signed in.

It is found where Addons are, and beside a sign-in made in Settings on a Host with
none. The Library never shows it: that screen is for Titles.

## 2. Turning it on

- A Host with no Addons takes the account's, with nothing more to ask.
- A Host that has some says what would come in and what would go out, by name, and
  offers **Join** or **Use the account's**. Nothing is sent before the choice.

## 3. A three-way merge

The Host keeps the list as it stood at the last sync, and compares both sides with
it. That tells "added here" from "removed there" without a clock.

| What happened | Result |
| --- | --- |
| Added or removed on one side | The other follows |
| Order changed on one side | That order |
| Order changed on both | The account's |
| The account could not be read, or answered an empty list | Nothing is sent and nothing removed |
| Disabled in the Host | That Host only; it stays in the account |
| Protected by Stremio, and removed here | Disabled here, kept in the account |
| Two entries with one manifest id | The Host uses the first and says so; both stay in the account |
| An address that answers only on the machine it runs on | Stays in the account, not taken in |
| The profile may not change Addons | Read only |
| An Addon to take in does not answer | The rest goes on; it is tried at the next sync |
| An Addon to send does not answer | Nothing is sent, and the owner is told which one |

The merge is a pure function, as ADR-0016 §4 has it. An entry is written back as it
came, with the fields the Host does not read.

## 4. When

It pulls at start, on signing in, and when Addons are opened in Settings. It pushes
after a change made here. Both run on the background queue, off the change lock.

Stremio has no conditional write. The Host reads the list again just before writing
and merges again if it moved. Two devices writing in the same instant can still
lose one change. Before its first write the Host keeps a copy of the account's list
in the data directory, readable by its owner alone.

## Rejected, with reasons

- **On for everyone signed in.** Addresses would leave without being asked.
- **The last writer wins, whole list.** A Host off for a month would undo a month.
- **`addAddon` and `removeAddon`.** They change every profile of the account.
- **Two active Addons with one manifest id.** It changes what identifies an Addon
  everywhere (ADR-0009), and can be decided apart.
