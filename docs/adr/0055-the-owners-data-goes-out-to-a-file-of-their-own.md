# The owner's data goes out to a Data file, and it is the one exception

> **Amended 2026-12-29.** The file is format 2, not 1 (§2). A Host killed
> part-way through an import, between steps 2 and 3 too, puts the old
> credentials back at its next start, so all of the previous state stands (§2).
> A format-1 file that brings another Stremio key waits apart for that key's
> account; signing out, a newer file or a sign-in to another account leaves it in
> the signed-out place
> ([ADR-0063](0063-account-profiles-are-chosen-in-the-host.md) §4).

> **Amended 2026-12-28.** A Data file is per Account profile (§2): with the
> sign-in it asks each PIN and holds the profiles given (and no sign-in without
> main's PIN), without it the open one.
> The copy kept before an import holds every profile
> ([ADR-0063](0063-account-profiles-are-chosen-in-the-host.md)).

> **Amended 2026-12-24.** With the owner's permission Addon addresses also go to
> their Stremio account (§2;
> [ADR-0060](0060-addons-are-kept-in-step-with-the-account.md) §1).

Ticket #537.

## 1. Context

The owner wants to take what they set up in the Host to a file and bring it
back, here or on another machine. Much of it is Addon addresses, which carry
access to paid services. ADR-0009 says an address never leaves the Host, and
ADR-0016 that a credential lives only in the secret store. ADR-0002 and
ADR-0018 say every client, the Remote included, can do what the window can.

## 2. Decision

**A Data file is the one exception to all four.** Writing it is the owner's
act, to a place they choose. Addresses, and credentials when asked for, go into
that file and nowhere else: not into a Snapshot, the wire, a log line or an
error. Neither half is an Action, so the Remote can ask for no file and send
none. The window reaches them through the app shell alone.

**What it holds** (format 1, JSON): `kind`, `format`, `appVersion`,
`exportedAt`, `preferences`, `addons` (address, manifest, enabled, in order),
`watchProgress` (removals from Continue watching included), `titleLinks` and,
only when asked for, `credentials` (TMDB key, Stremio `authKey`). Paired devices
are left out, their tokens being digests of no use elsewhere; so are the Title
cache and the ARM misses, which are read again, and the logs.

**A file is judged whole before anything moves**, as untrusted input: its size,
its format number, the length of its lists, and every address, id and
preference through the parse an Action gives it. A refusal names the field and
never the value. The key is not asked of TMDB: an import works offline.

**Taking it**: preferences and Addons are replaced; Watch progress is merged,
the later write of each Video winning; Title links are added and never
overwritten; a credential replaces the held one only when the file carries it.
Before that, the state as it is goes to `previous-data.json` in the data
directory, in the same format without credentials, and only the last one is
kept. Nothing is imported while something plays. A Stream left ended or failed
is let go.

**All or nothing over two stores.** Only the database has transactions, so:

1. read every credential the file will replace;
2. write the file's credentials; if one fails, put back those already written;
3. replace the rest in one transaction (`Store::replace_owner_data`); if it
   fails, put the credentials back.

A credential goes back by writing the old value or removing the new one. If that
fails too, the refusal says which credential was not restored. A Host killed
between steps 2 and 3 keeps the new credentials with the old data; importing
again finishes it.

**On disk** the file is created readable by its owner alone (0600 on Unix), as
a temporary file beside the target and then renamed over it.

## 3. Rejected

- **Actions for export and import.** The Remote would get the addresses, or
  could replace them.
- **Database first, credentials second.** Undoing a merge takes a second
  transaction that removes exactly what was added; two credentials are simple
  to put back.
- **Copying the database file.** It carries device digests and caches, is tied
  to a schema, and holds no credential.
- **Encrypting the file.** It needs a passphrase to lose and a flow to ask for
  it. The window says the file is private instead.

## 4. Consequences

A preference added to the Host does not compile until it is put in the file or
left out on purpose. A field added to what the file holds needs a default for
files already written; a change an older Host would misread takes a new format
number.
