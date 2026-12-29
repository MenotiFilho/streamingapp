# Signing in to Stremio by code, and what is shown of the account

> **Amended 2026-12-28.** Profiles are switched in the Host, the Snapshot names
> them, and each has its own Watch progress: §4's refusal and the rejected
> "Profiles with their own Watch progress" no longer hold. Signing out removes
> every key (§3)
> ([ADR-0063](0063-account-profiles-are-chosen-in-the-host.md)).

Decision date: 2026-12-24 (map [#544](https://github.com/MenotiFilho/streamingapp/issues/544)).
Amends [ADR-0016](0016-optional-stremio-account-sync.md) §2 and §8. The facts are in
[stremio-account-api.md](../research/stremio-account-api.md) §9.

## 1. The code is the way in, the password the fallback

A client asks the Host to start. The Host gets a code from Stremio and answers the
client that asked with the code, its link and how long it will wait. The client
draws the QR code and the code; the Remote also offers the link itself. The owner
signs in on Stremio's page, on their own phone, and the Host receives the
`authKey`. The e-mail and password form stays.

- **The Host asks every 3 s, for up to 5 minutes**, off the change lock. The limit
  is ours: Stremio gives one answer for "not approved yet" and "expired".
- **Starting again, cancelling or signing in another way** ends the wait before it.
- A client learns it worked from `stremio_held` in the Snapshot, as today.

## 2. The code is a secret while it lives

Whoever holds it can ask for the key, and it still gives the key on a second read.
So it goes only in the answer to the client that asked, never into a Snapshot, a
log line or an error, and leaves the screen when it is approved or given up.

## 3. Signing out stays local

The key may be the approving browser's own session. Signing out removes it from
the secret store and does not call `logout`, which could sign that browser out.

## 4. What is shown of the account

Settings shows the name, the avatar and which profile of the account is in use,
as an answer to the client that asks. None of it is in a Snapshot.

**Profiles are not switched in the Host.** Watch progress is one record, and would
mix two people's. Another profile is another sign-in. Stremio's language, subtitle
and player settings are not in the account, so there is nothing to bring.

## Rejected, with reasons

- **The code in the Snapshot.** It would reach every paired Device.
- **Removing the password form.** The code depends on an undocumented service.
- **Profiles with their own Watch progress.** It is a change to the Host's whole
  state, not to the account.
- **Skip gaps** (skipping intros and credits). Stremio's own client asks for them
  only with a paid plan. The owner left them out.
