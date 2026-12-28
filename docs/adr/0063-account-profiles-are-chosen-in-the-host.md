# Account profiles are chosen in the Host

Decision date: 2026-12-28. Evidence:
[stremio-account-api.md](../research/stremio-account-api.md) §10.

The Host chooses among the account's profiles; managing them stays in Stremio.

## 1. What is whose

Watch progress, Addons and their sync permission, languages, subtitle
appearance, what is shown and played, and the Featured catalog are a profile's.
Paired Devices, the TMDB key, the Title cache, ARM linking, limits, mode and
Metadata source are the device's. A profile switch never marks Titles stale.

## 2. The Open profile

Signed in with two or more profiles, the Host starts with none open, and every
client, a paired Remote included, asks who is watching. The choice is the
Host's. With none open, no personal data leaves it beyond names. The list is read
again at start, on return and before anyone is asked, so a PIN added in Stremio
is asked; offline the last list holds.

Switching is refused while a Stream plays, is paused or is starting. A PIN is
asked at each choice and never kept; Stremio is expected to refuse a wrong one.
Offline, only a profile without a PIN, used here, opens.

A TV app off screen for 30 minutes, with no client acting, closes the profile
and any paused video, saving it. A shorter absence goes straight back, even if
the system ended the app. A missing or backwards clock reading means
closed. The desktop asks only at start.

## 3. Keys

The Host keeps main's key, which switching needs, and one per profile used.
Every account call uses the key of the Open profile, or of the profile that owns
a queued write; main's otherwise only lists and enters profiles.

## 4. Whose data it is

Nothing is written to the account until Stremio has said whose the key is, and a
sign-in completes only then. An upgraded install shows its data until the list is
first read, gives it to the profile signed in, and asks from the next start. A
Host never signed in keeps one local profile, which the first sign-in gives to
the profile signed in. Any sign-in that finds two or more then asks at once.
Another account starts empty. A profile gone from the list is hidden, not erased,
and a single one left opens, PIN or not: the owner asked for the question only
with two or more.

Signing out removes every key. With one profile the data stays in use. With two
or more, and no Stream playing, it is all hidden until that account signs in
again. What is then done signed out stays in a separate local place, never sent
or merged.

A profile's Addons are first read without permission to write. One that may not
manage them can only enable or disable them here.

## 5. Data file

With the sign-in, a Data file asks each PIN profile's PIN, checked online, leaves
out one not given, and carries main's key, never a profile's. Without main's PIN
it leaves the sign-in out too, and says so. A Host holding only another
profile's key exports that key, marked, and that profile. With the sign-in not
asked for, it holds the Open profile alone.

## Rejected, with reasons

- **A sign-in per profile.** Slow at a TV; the code's page offers no profile.
- **A database per profile.** No single transaction for today's data.
- **A choice per client.** One Player.

## Risks, accepted

- The API is undocumented. A wrong or empty PIN was never tried, nor a PIN on
  main: any refusal opens nothing and is not retried. Lockout is unknown.
- A sign-in code approved from another profile is untested.
- Separate Addon lists per profile are unproven. If shared, one profile's change
  reaches all.
- A PIN is a screen, not encryption: data and keys are readable on disk, main's
  key in a Data file opens main's account, and a PIN crosses the LAN unencrypted.
- An older build refuses to open the new data.
