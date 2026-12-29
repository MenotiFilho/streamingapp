# Each TV is a Host of its own, drawn in one of two modes

> **Amended 2026-12-28.** Preferences and Addons are a TV's for each Account
> profile, not one set per TV (Consequences). With no profile open, the Receiver's
> idle screen says to choose one from a Remote (§3)
> ([ADR-0063](0063-account-profiles-are-chosen-in-the-host.md)).

Decision date: 2026-12-24 (map [#544](https://github.com/MenotiFilho/streamingapp/issues/544)).

The owner wants the app on Android TV and on Fire OS sticks, many of which have
1 GB of memory. A phone should be able to do everything else, so that a weak
stick only plays. The facts are in
[android-tv-facts.md](../research/android-tv-facts.md).

## 1. The TV runs the whole Host

The Android app is a Host: it holds the Addons, Watch progress and the account,
answers the Action surface, and serves the Remote client. A phone opens the page
the TV serves and pairs with it, exactly as with a computer. No computer has to
be on.

The TV still asks the Addons and TMDB when a Remote browses, because the Host is
who speaks to them. Those answers are text. Artwork goes from its own server to
the phone and never through the TV.

## 2. Two modes

- **Full mode**: the window's client on the TV, used with the physical remote.
- **Receiver mode**: no browsing interface at all. While idle it shows how to pair
  and that it is ready; while playing it shows the video and the few controls the
  physical remote needs. Everything else is done from a Remote client.

The mode is a preference of that Host's, changed from the TV or a Remote, and
takes effect without a restart. On first start the TV asks, and suggests Receiver
mode under 2 GB of memory. In Receiver mode no WebView is ever created.

## 3. The Receiver's idle screen

It shows the TV's name, the QR code and Pairing code, and that it is ready. After
a minute it dims and drifts slowly, against burn-in. It does not keep the screen
on: the system's screensaver starts as usual. Only playback holds it off.

## 4. What the physical remote does during playback

OK or Play/Pause holds and resumes. Left and Right seek, faster while held. Up or
Down opens audio and subtitles. Back closes the panel, and with none open asks
before leaving. Autoplay's countdown and **Still watching?** are drawn on the TV
too, since the phone may not be at hand.

## Rejected, with reasons

- **The TV as a screen for a Host on the computer.** The computer would have to be
  on, and a second protocol would carry playback between them.
- **Two apps**, one per mode. Two installs and two sets of data for one choice.
- **Browsing in a lighter interface on the stick.** It is a third client to keep
  equal to the others, for a job the phone already does.

## Consequences

- Each TV has its own preferences, Addons and paired Devices. What brings them
  together is the Stremio account
  ([ADR-0060](0060-addons-are-kept-in-step-with-the-account.md),
  [ADR-0061](0061-the-library-is-written-to-the-account.md)).
- A Remote reaches one Host per address. Choosing among several in one page is not
  built.
- From Android 10 the system does not let an app in the background open itself, so
  a Remote cannot wake the app on a sleeping TV. Fire OS 7 has no such rule.
