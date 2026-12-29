# The Marquee design system

**Decision:** ADR-0043. **Supersedes:** the design record of ADR-0030.
**Motion:** ADR-0031. **Drawing:** `docs/design/marquee/` (the mockup's generator,
see its README).

This is the client's living visual record: the palette, the type, the scales, the
focus rule, the motion, the icons, the component anatomy, the artwork rules and the
copy voice. A build ticket reads it before drawing a screen, and reads the mockup
for the screen itself. It holds no behaviour: every Action, Snapshot, focus rule,
level-stack rule and Remote flow belongs to the Host and to `CONTEXT.md`, and this
record does not move them. ADR-0043 §4 lists what the drawing asks beyond today's
behaviour; each item lands as its own ticket.

The values live in one sheet of `--mq-*` tokens, `src/kit/tokens.css`, imported
by the window and by the served Remote. Measurements below are given at the
window's **1920×1080 reference frame** and, for the Remote, at a **390×844
phone**. §4 says how the window scales them to other sizes.

## 1. The direction

The window looks like a commercial streaming app on a television. The artwork
carries every screen: a full backdrop behind the hero and the Title, a poster or
a 16:9 card for every item, and the Title's own logo wherever there is one. The
room around the artwork is near-black and quiet. The controls are pill-shaped and
the panels are glass, so the picture shows through them.

Two colours have jobs, and nothing else is coloured:

- **White is focus.** Whatever has focus turns white with ink content, or (for
  artwork) scales up and takes a white outline.
- **Lavender is the primary action at rest, progress and selection**: the button
  you are expected to press, the bar of how far you are, the chip and the check
  of what is chosen, the active destination.

What the direction refuses: a second accent colour, light mode, focus shown by
colour alone without the white, decoration drawn over the artwork other than
scrims and marks, and any control that hides its state behind hover.

## 2. Palette

| Token | Value | Role |
|---|---|---|
| `--mq-canvas` | `#0A0B0F` | the page; also ink, the content colour on white and lavender |
| `--mq-surface` | `#14161D` | panels and sheets (under glass) |
| `--mq-surface-2` | `#1E212A` | a card or still while its art loads |
| `--mq-surface-3` | `#2A2E39` | tiles inside a row (an Addon's logo, a tier box) |
| `--mq-white` | `#FFFFFF` | text, and focus |
| `--mq-accent` | `#C4A7E7` | primary action, progress, selection |
| `--mq-imdb` | `#F5C518` | the IMDb badge, nothing else |
| `--mq-ok` | `#3DD68C` | the watched check on an episode card |
| `--mq-warn` | `#FFB224` | reserved; no screen uses it yet |
| `--mq-danger` | `#FF5C66` | failure, and destructive actions |

White text comes in four strengths, set as opacity over the surface it sits on:
**full** (names, values), **muted 72%** (descriptions, secondary lines),
**faint 50%** (captions, bookkeeping), and **line 12%** for rules. **Glass** is
white at 14% behind a 50–60px background blur: secondary buttons, chips at rest,
and panels.

Measured pairs (WCAG contrast, at the values above):

| Pair | Ratio |
|---|---:|
| white on canvas | 19.7 |
| white on surface | 18.1 |
| muted white on canvas | 10.2 |
| faint white on canvas / on surface | 5.3 / 5.3 |
| lavender on canvas / on surface | 9.4 / 8.6 |
| ink on lavender | 9.4 |
| ink on white | 19.7 |
| white on glass over canvas | 13.7 |
| danger on canvas | 6.5 |
| ok on canvas | 10.5 |
| ink on the IMDb yellow | 12.1 |

Over a picture, text always sits on a scrim (see §9). Its contrast is judged over
a bright film on the panel (§12).

## 3. Type

One family, **Figtree**, in five weights: Regular 400, Medium 500, SemiBold 600,
Bold 700 and ExtraBold 800. Line height is 1.35× the size unless a role says
otherwise.

### The scale (window)

| Role | Size / weight | Used for |
|---|---|---|
| Display | 56 / 800 | Foundations only |
| Screen title | 44 / 800 | a destination's head (Discover, Library, Addons, Settings) |
| Heading | 36 / 800 | a panel's name (Streams) |
| Level title | 28–30 / 800 | a Settings part, a pushed level |
| Row head | 28 / 700 | over every row |
| Body | 22 / 500, line 34 | synopsis, descriptions |
| Control | 20 / 700 | buttons, nav labels, row names |
| Label | 17–18 / 600–700 | chips, choice-group labels, stat values |
| Caption | 15–16 / 500 | notes, dates, details |
| Overline | 14 / 800, tracking 1.2–1.6 | group labels (TORRENTIO), EPISODE 3 |
| Badge | 14 / 700, tracking 0.4 | stream marks, IMDb, UP NEXT |

The window's five smallest text tokens (label-sm, caption, caption-sm, overline,
badge) stop at **12px** however small the unit gets: under that they cannot be
read on a 1366×768 monitor (#452).

The phone's scale is in §11.

### Faces on disk

The window bundles Figtree as local `woff2` faces with its OFL notice. The served
Remote receives the same files from the Host, so a phone without them sees the
fallback, not the design. No page fetches a font from a third party.

## 4. Space, radius and depth

Spacing is on an **8px grid** (4 is allowed inside a control). With the rail, the
window's content margin is **168px**. Without it (the player, a full-screen
level) it is **64–72px**. A row's items sit 24–40px apart; that gap leaves room for
a focused card to grow without touching its neighbours.

| Radius | Where |
|---|---|
| 6 | badges |
| 8–10 | a still inside a row, a time label |
| 12–14 | tiles, tier boxes, list rows on the phone, poster cards on the phone |
| 16 | cards (poster, wide, episode) |
| 18 | list rows, stream rows, Addon rows, fields |
| 20–24 | floating panels, the dropdown menu, the up-next and confirm cards |
| 28 | the side panel and the phone's bottom sheet |
| full | buttons, chips, the search field, switches, the nav items |

### The reference frame

The window is drawn once, at 1920×1080, and scales through one unit:

```css
--mq-u: max(0.5px, calc(min(1vw, 1.7777778vh) / 19.2));
```

- At 1920×1080 `--mq-u` is exactly `1px`. A measurement of `N` on this page or in
  the mockup is written `calc(var(--mq-u) * N)`.
- It scales **linearly with the shorter side of a 16:9 frame**: the window's
  width, or its height × 16/9, whichever is less, over 1920. An ultra-wide window
  does not blow up vertical sizes, and a tall one does not blow up horizontal
  ones.
- It has a **floor of 0.5px**, a 960×540 frame, so a tiny desktop window stays
  readable, and **no ceiling**, so 4K draws at twice the size.
- Type sizes, body line height, spacing, margins, the rail's widths, radii,
  shadows, tracking and the focus outlines follow the unit. The **glass blurs**,
  the focus **scale factors** and the durations are fixed values. So is the
  window chrome's **56px band** and its 4rem clearance, which the D-pad geometry
  measures in CSS pixels.
- The **Remote does not use the unit**: its hand scale (§11) is in CSS pixels.

A decision that needs the unit as a number reads it from `marqueeUnitPx`
(`src/core/marqueeLayout.ts`, re-exported by `src/window/marquee/frame.ts`), the same formula.

### Window width

`--mq-u` scales component sizes, type, radii, spacing and margins from the
shorter side of the 16:9 frame; **horizontal container extents follow the window
width instead**, never a fixed `1920u` or `1792u` reference frame:

- **Full-bleed bands and scrims** (backdrops, player top bar, OSD and docked
  transport bands, bottom scrims) stretch from edge to edge across the window.
- **Seek bar and transport rows** span between the player margins
  (`--mq-margin-player`), with the transport cluster centred in the full row
  and volume / menus anchored to its two ends.
- **Rows and poster grids** fill the width between `--mq-margin-rail` and
  `--mq-margin-full`: horizontal rows reveal more cards as the window widens, and
  poster grids add columns (`posterGridColumns` in `src/core/marqueeLayout.ts`)
  while cards keep their `u` dimensions. The room a whole column does not fit goes
  into the gaps, so the outer cards sit on both margins.
- **Form and list containers** (Search bar, Library sign-in, Addons form and
  list, Settings panes, Pairing card, device rows, account card, facts) keep a
  readable measure (`880u` for single-column rows, forms and cards; `1060u` for
  the Addons install form) while their C7 primitives fill `100%` of the owner,
  so labels stay close to their switches and trailing controls on ultrawide
  displays; **right-anchored panels** (Streams side panel, player floating
  menus, Up next / Still watching) anchor to the trailing margin while keeping
  their own component widths in `u`.

**Depth** comes from three things, and only these: a **shadow** under what is
focused or floating (offset y 12–30, blur 2.2× the offset, black at 40–55%), the
**glass blur** of panels, and **scrims** over art. Nothing else is raised.

## 5. Focus

Focus belongs to navigation (ADR-0037, amended #392): arrow keys and gamepad
intents enter navigation modality, while `Tab`, `Shift+Tab`, `Enter`, and
keyboard Back (`Escape`/`Backspace`) stay in pointer modality without forcing
navigation decoration or Home's following mode. Under pointer modality, `Tab`
and `Shift+Tab` paint `:focus-visible` using the kit's focus treatment (and
expand the nav rail when tabbed into), while text inputs show their caret alone
and a mouse click paints no focus ring. The player's picture rings just inside
its edges, and only while the OSD is up. A click, wheel scroll, or mouse move
returns to pointer modality. Hovering never moves focus, scrolls or swaps the
hero. The one thing hovering a row does is show its side arrows (§8). It opens
the rail only from the rail's own collapsed strip (the 120px column), keeps it open while the pointer is over the open panel, and closes it
when the pointer leaves the panel; a panel drawn under a resting pointer, or a
pointer over content, never opens it, and hover holds nothing in navigation
modality. A rail item under the pointer lightens (the lavender one takes a
lavender ring).

**Choosing a destination** closes the rail and takes focus into the page: the
control it was left on, else its first one; choosing the destination already
open does the same (#447). While the page has nothing to focus yet, the chosen
item holds focus with the rail shut, and the content takes it on arrival unless
the person moved or clicked first. A click closes the rail even while the
pointer rests on it, and it opens again only after the pointer leaves the
collapsed strip and returns.

**Back at a page's root** (#491, 2026-12-23). A Level, menu or dialog closes
first, and a page takes its own step first (an open filter menu, a Settings pane
going up to its section, an Addon being moved, which Back places). With none
left, Back moves focus to the rail, on the open destination, and a second Back
opens Home and goes into its content as choosing Home does. On the rail on Home it does nothing, and it
never quits the app. Right from the rail still returns to the control the page
was left on. A page with nothing to focus leaves focus on the rail, so Back acts
from there. The rail is a step only while focus is shown: in pointer modality
(`Escape` after a mouse click) Back goes straight to Home. A held key or button
takes one step.

When focus is shown, it follows three
rules, by kind:

- **Controls** (buttons, icon buttons, chips, nav items, the search field, the
  dropdown, a category item): the fill turns **white** and the content turns ink.
  The control gets a soft shadow. This is the same whatever the control's kind at
  rest, primary lavender included.
- **Artwork** (poster, wide card, episode card): the card **scales up** (8% for a
  poster, 7% for a wide card, 6% for an episode) around its own centre. It takes a
  **4px white outline** outside its edge and a shadow. Its caption moves down by
  the growth. An episode card also shows a play mark.
- **Rows in a list or panel** (stream rows, track and option rows, Settings list
  rows, Addon rows, ranked languages): the surface lightens from 5.5% to 14% white
  and takes a **3px white outline** inside its edge. A long list stays readable
  because the row is not filled white.

**Selection is not focus.** Something chosen carries lavender: a filled chip with
a check, a lavender check on a row, the lavender pill of the active destination.
A chosen thing that also has focus is white, and keeps its check.

On the **phone** nothing is focused by a finger. A press darkens the control
(ink at 35% over a card, white at 12% behind a tab). Keyboard focus on the Remote
keeps the rules above.

## 6. Motion

The engine and the presets stand as ADR-0031 recorded them: Motion for springs and
gestures, CSS for fades and fills, and the panel (0.24s), quick (0.14s) and fade
(0.14s) presets with no bounce.

**What moves:**

- A **focused card** scales on the quick spring. Its outline and shadow fade in
  with it. A row holds still while focus walks the cards inside its margins, and
  slides on the panel spring only as far as it takes to show the next one whole
  with those margins. A page drawn or come back to places its rows at once.
- The **rail** widens and shows its labels on the panel spring when focus enters
  it, and the dim behind it fades.
- The **hero** cross-fades between titles on its beat. When it switches to
  following focus, its backdrop slides to the right and the rows slide up on the
  panel spring. Each focus change after that cross-fades the title, the facts and
  the logo.
- A **panel** (a player menu, the side panel, a dropdown menu, a confirmation)
  rises 12–16px or slides in from its edge with a fade, and its scrim fades with
  it. On the phone, sheets rise from the bottom edge.
- **Opening a Stream**: the Title's logo fills in from its leading edge as the
  Host reports progress. Its dim copy shows what is left. Without a logo, a bar
  fills under the name. While a Stream is Stalled the spinner turns.
- An **Addon row that moves** rides along the list on the panel spring while it is
  in its moving state.
- A **carousel** that is let go of, or whose arrow is pressed, glides on the panel
  spring and comes to rest with a card at the leading margin. That glide gives way
  at once to focus, a key, the wheel or a press. The glide that follows focus gives
  way to the wheel, a press or `Tab`, and the next focus move goes on from it.
  Under reduced motion neither glides: the track jumps.
- Progress fills, the volume and the seek bar stay CSS.

**What does not move:** text does not animate in or stagger, the page does not
parallax, and nothing bounces.

**Reduced motion** keeps ADR-0031's rule: transforms and layout animations are
off, and fades stay. A focused card then shows its outline and shadow without
scaling. The hero switches its mode as a fade.

## 7. Icons

**Phosphor** (MIT), one set for the window and the served Remote, on a 24 grid
drawn at any size. **Regular** weight for chrome, **fill** for transport (play,
pause, skip) and for an active destination, and **bold** for checks. Icons take
the content colour of their control: white at rest, ink on white or lavender, 60%
white for decoration. No Unicode glyph stands in for an icon.

The set, by job: house, compass, magnifying-glass, books, puzzle-piece and
gear-six for the six destinations; play, pause, skip-back, skip-forward,
counter-clockwise and clockwise arrows (−10s and +10s), stop, speaker-high,
corners-out; monitor (picture), closed-captioning, waveform, queue (streams), stack
(episodes), gauge (speed), list-numbers (chapters), pulse (details); arrow-left,
caret-down, caret-right, x, check, plus, minus, info, arrow-up, arrow-down, trash,
dots-six-vertical (drag handle), minus-circle; warning, users, hard-drive,
globe-simple, download-simple, key, lock, device-mobile, film-slate, sliders-horizontal,
arrow-clockwise; cell-signal, wifi and battery for the phone's status bar only.

## 8. Component anatomy

The mockup's Components page holds every component with its variants. The
measurements below are its own.

### Frame

- **Nav rail**: 120px of icons at rest over a left scrim, with the brand mark at
  the top and the clock at the foot. The scrim is as wide as the content margin
  (168px): canvas at 94% fading to 85% under the icons (88px), then to clear, so
  a poster scrolling past never hides them and a resting card is not darkened. Items are 56px circles 80px apart. Active is
  a lavender glyph on a lavender pill at 16%, and focus is a white circle. When
  focus enters it, it widens to 280px items with labels over a near-opaque panel,
  and dims the screen to 55%. A pointer on the 120px strip opens it too and the
  open panel holds it until the pointer leaves or clicks a destination; the strip
  passes clicks through to the content. In navigation, Left from content lands on the item of the
  destination being shown (`aria-current="page"`), not the nearest one; Right
  returns to where the content was left.
- **Settings**: a column of five categories beside the pane of the chosen one.
  Coming into the column, from the rail or from the pane, lands on the category
  being shown. In navigation, Back goes up one level at a time: a sub-level, then
  the pane's controls, then the category, then out of Settings (#448).
- **Your data** (#538, ADR-0055), a Settings category before About/Credits, has
  two sections. *Export*: what the file holds, that its Addon addresses can carry
  access to paid services and it should be kept private, a switch row (off) for
  the TMDB key and Stremio sign-in, and a primary Button M. *Import*: a line and a
  secondary Button M. Both open the system's own file dialog; closing it says
  nothing. Import then asks on a confirm card (*Import this file?*): what the file
  holds, what is replaced, what is merged and what stays, focus on **Cancel**.
  What came of either is a line under its section: lavender when done (an import
  names where the copy of the previous state is), red for a refusal, which says
  whether anything changed and what to do. A refused import stays on the card.
- **TMDB key gate**: the brand mark, the key field and Save, then a ghost Button M,
  *Import a Data file*, which opens the same dialog and card. Back cancels the
  card. A file with no key leaves the gate up and says the rest was imported.
- **Sign-in choice** (#548, ADR-0059), wherever the Stremio account is signed
  out (Settings, the Library) or its session expired (the Library): a line, then
  a primary Button M, *Sign in with a code*, beside *Use email and password*.
  Nothing is asked before the press. With a code, the **Sign-in code card** sits
  above the buttons, in the Pairing card's dress: a cell per character, the QR
  code of Stremio's page, its address and *Time left*. One button stays through
  the states and changes its words (*Cancel*, *Get a new code*, *Try again*), so
  focus does not move. Choosing the form puts it under the button and focuses
  its first field. Back closes the code or the form before anything else. A line
  over the card says each change of state, politely; the time is not announced.
  Only an `https` address is a link or a QR code. The Remote stacks the same, and
  adds *Open Stremio's page*, which opens it in a new tab.
  Signing in takes the panel away: focus that was in it goes, in Settings, to
  the section in the list (never *Sign out*), and in the Library where arriving
  puts it, with the rail shut.
- **Signed-in account** (#555, ADR-0059 §4), where Settings holds the account
  (Credentials in the window, the account section on the Remote): a round picture
  of 64 units beside the name, a line about the read, and, in the window, the line
  about syncing, with *Sign out* at the trailing edge. The name is the signed-in
  profile's, on one line with an ellipsis; with none, the e-mail; with neither,
  *Signed in*. The second line is *Signed in*, *· additional profile* after it for
  one, *Reading the account…*, *Could not read the account* or *Session ended: sign
  out, then sign in*, in the muted text, never a refusal. Its place is held from
  the start, so nothing moves when the answer comes. With no picture, or one that
  does not load, the initials of the name or e-mail. *Sign out* is always there.
- **Screen title**: the destination's name (44/800), with an optional subtitle
  that says where its Titles come from (*From TMDB*, *From your Stremio account*).
- **Row header**: the row's name (28/700) and, optionally, the Addon it comes from
  in faint text. A row on Home or Search with at least one card ends its header,
  at the trailing margin, with **See all** (a ghost Button, M, that keeps the
  header's height). It is a **pointer shortcut**: a click and `Tab` reach it, the
  arrows and the D-pad never move to it, and in navigation modality it is hidden
  unless it holds focus.

### Who's watching?

*(#598, ADR-0063.)* A full canvas screen, ahead of the destinations, after the
TMDB key gate, where the account has two or more profiles and none is open.

- **Profiles**: one tile each, a 176 circle with the profile's Stremio picture,
  its initials until that loads and where it does not, over the
  name, up to six on a line, more wrapping. A lock mark says a PIN will be asked.
  A profile with no name is *Main profile*. Focus is white with ink, a white ring
  round the picture, and grows 8%;
  the profile in use carries a lavender ring. It opens on that one, else the
  first. Its line under the tiles holds its place: *Checking…*, or the refusal.
- **PIN**: *PIN for name*, a dot for each digit and never the digit, and a keypad
  of 120×80 keys with *Erase*, *0* and *Unlock*. A keyboard or a remote's number
  keys type too. A refusal clears the dots and puts focus on *1*.
- While a choice is checked a second press and Back do nothing.
- **Switch profile**: the picture (or initials) of the profile in use, in the rail under
  the destinations, clear of the docked transport; with the rail open, its name
  beside them, cut where too long. It opens the same screen over the page, with Back. While
  something plays or is paused it only says to stop first.
- No blur. The only motion is the tile's scale and the ring of the tile being
  checked, and under reduced motion both are still.

### Hero

Two modes of one component, gated by input modality (#392). In **pointer
modality**, Home is an ordinary whole-window scrollable page: the **rotating**
hero sits at the top and scrolls away with the rows, without following focus or
hover. In **navigation modality**, focusing a row card switches to **following
focus**. **Rotating**: a 1920×880 backdrop under a left and a bottom scrim. Over
it sit the logo (at most 560×180, anchored bottom-left at the content margin),
the meta line, a three-line synopsis, **Watch now** (primary, focused) and
**Details** (secondary), and the ticks at the bottom right. **Following focus**:
the backdrop moves right (1440×810), the logo shrinks to 520×150, the actions
and the ticks go, and the rows start 156px higher, at y 480. The backdrop's
bottom scrim starts at y 240 and is solid canvas from y 500, so the art ends
before the rows. Every row comes to rest at y 480, the last one too (the rows
have the room under them for it), so nothing of the row above is left showing. A
row that rises past that rest fades out over the 64px above it and is gone at the
end of them: the rows viewport starts there, so no row is cut by a line. It is the
row's opacity that follows the scroll, not a mask over the viewport, which doubles
the frame time of a row change in WebKitGTK; nor a painted gradient, which cannot
fade over art that changes. The focused row, its heading and its focused card are
never faded. Moving the mouse or scrolling
returns Home to the page layout while keeping the visible rows aligned without a
jump.

**What it turns through** *(#512)*: up to three **Continue watching** entries that
have a backdrop and are not finished, then the first five of the Featured catalog,
no Title twice. The Host holds the first ones itself, so the hero is up before any
Addon answers; the Featured ones join at the end without moving it. On a Continue
watching title the meta line also says what the card does (*S2 E3 · 31 min left*)
and **Watch now** resumes it. With no Featured catalog there is no hero.

**The synopsis** *(#445)*: an empty description, or one that is only a rank
(*#11*, *No. 11*), is no synopsis and is never drawn. When the Title the rotating
hero is on has none, the client asks the Host for that Title, once per session,
and draws its description; never for a row's card. It fades in where it sits, so
nothing else moves. The phone's hero has no synopsis, so the Remote asks nothing.

**Turning it**: with the mouse, a tick, a drag, or the 52px round **arrows** past
each end of the ticks, which go round and are hidden in navigation modality. With
the D-pad, Left on **Watch now** goes back and Right on **Details** goes on, the
focus staying on the action; Left on the first title goes to the nav rail, and
Right on the last does nothing.

The **meta line** is the IMDb badge, the rating, then year, runtime and up
to three genres separated by dots.

### Title page

*(#450, #533)*

From the top: Back, the logo or name, the meta line, a film's tagline, the
synopsis, a film's crew, the actions, a series' seasons and episodes, the
cast, and *More like this*. What a Title does not carry takes no room. The backdrop is one window high.

- **Meta line**: the IMDb badge (from the Title's scores where it has no rating of
  its own), then certification, year, runtime, genres and the other scores, each a
  text label and value on its own scale: *Rotten Tomatoes 83%*, *Audience 85%*,
  *Metacritic 73*, *Letterboxd 4.2*, *Roger Ebert 3/4*, *Trakt 87%*, *TMDB 8.2*,
  *MyAnimeList 8.7*. It is one line, as wide as the left scrim (1328); a score
  that does not fit is left out whole, the last first. No third-party logos.
- **Tagline** (film): one line over the synopsis.
- **Crew** (film): *Directed by* and *Written by* under the synopsis, one line
  *Written and directed by* when it is the same people, three names at most.
- **Series**: no tagline and no crew, so nothing moves the seasons and episodes.
- **Cast**: one sideways row, under the actions on a film (its top in the first
  view) and under the episodes on a series, where the top of the photos shows in
  the first view and says that the page goes on. A card is a 168 portrait (276:350)
  with the name and the character; a missing or broken photo shows initials. A
  card takes focus and grows as a poster does, and opens nothing yet. The page
  scrolls down to the row as little as it takes (§6).
- **More like this** (#534): a headed row of posters under the cast, with their
  watched mark. It is the source Addon's (ADR-0054), so there is none with TMDB.
  It arrives after the page, moving nothing above it and not the focus, with no
  placeholder; empty or failed, there is no row. A card opens its Title over this
  one, and Back returns to the card.
- **Turning rows off** (#539): two switch rows under Settings → Preferences,
  **Cast** (*Actors on a Title page*) and **More like this** (*Similar Titles on a
  Title page*), both on. The Host holds them, so the Remote follows. A row that is
  off takes no room and is no stop for the D-pad, on a page already open too.
- **Synopsis**: whole where the page has room, up to twelve lines, and four on a
  series, whose episodes stay in view. A cut one is a stop between Back and the
  actions, with the row focus. A, Enter or a click opens its whole text in a
  panel over a dim, where Up and Down scroll; Back, Escape or a click beside it
  closes it onto the synopsis. One that fits is only text.
- **Actions**: on a series that was not started, the control names the episode it
  opens (*Choose stream · S1E1*; *Find Streams · S1E1* on the Remote).
- **Time left** is written one way everywhere: *31 min left*, *2 h 20 min left*.

### Cards

- **Poster** 208×312, radius 16. Optional marks: a watched check (top right, on
  an ink disc) and a progress bar along the bottom.
- **Wide card** 400×225 (Continue watching): the backdrop, or an episode still,
  with the Title's logo bottom-left over a bottom scrim, and its name there only
  where there is no logo (#540). A progress bar runs along the bottom, and an
  optional **UP NEXT** badge sits top-left. The caption under it gives the episode
  and the time left, and does not say the name again.
- **Episode card** 408×230: the still, a watched check and progress. Its caption
  gives the overline (EPISODE 3), the name, the date and the episode's own
  description in two lines.
- **More card**: the last item of a Home Catalog or Search row's track when more
  cards remain or a next page can be asked (#412), in the shape of its posters
  (208×312): surface-2, radius 16, a plus icon and **More**. It is a control, so
  focus fills it white and it doesn't scale. While a page is on its way it dims,
  reads *Reading…*, and ignores a second press; after a failure it shows a
  counter-clockwise arrow and **Try again**, keeping the cards already read. A
  press adds 20 cards in place — revealing held cards first, then asking the next
  page — and disappears when nothing is left (Continue watching has no trailing
  card). **See all** stays in the row header for the pointer and `Tab`.
  *(Amended 2026-12-20; replaced the duplicate See all card.)*
- **Card menu** (Continue watching, #457): *Remove from Continue watching*,
  *Mark as watched* and *Details*. In the window it is the dropdown menu over
  the card, on a dim, opened by a right click, the pad's Start, the Menu key or
  `Shift+F10`; Back closes it onto the card. On the Remote a long press opens
  the bottom sheet. After Remove or Mark, focus goes to the next card, else the
  previous one, else the row above.

- **Library control** (#553, ADR-0061): on the Title page it is a secondary
  Button after the actions (a full-width button on the Remote), *Save to Library*
  with an outline bookmark or *Remove from Library* with a filled one, and it
  tells a screen reader *In your Library* or *Not in your Library*. Not knowing,
  it offers Save. While the Host writes it shows a ring, *Saving…* or
  *Removing…*, is busy and takes no press, and keeps the focus. It keeps the room
  of its longest words, so nothing beside it moves. A refusal returns it to what
  it was, with the reason in a line beside it (under it on the Remote). After an
  expired session, or with no account, a press offers the sign-in over the page,
  which leaves by itself once signed in. A card's menu has the same choice: the
  menu stays up through the wait and a refusal, and closes once it is done.
  Library cards have the menu too (*Remove from Library*, *Details*); once the
  last card leaves the grid, focus goes to the chosen filter.

### Controls

- **Button**: primary (lavender), secondary (glass), ghost and danger (red), in L
  (60px) and M (48px), each with an optional leading icon.
- **Icon button**: circles of 80, 56 and 48px, with the same kinds.
- **Chip** (46px): off, or on (lavender with a check).
- **Dropdown** (46px pill): a faint label, the value and a caret. Open, it is
  lavender at 18% with a lavender outline, and its menu (radius 20, rows of 52px)
  drops under it.
- **Discover's filters**: Type, then by the Metadata source. With TMDB: **Genre**
  and **Sort**. With an Addon (ADR-0054): **Catalog**, the Addon's own names in
  its order, and **Filter**, that Catalog's genre options, led by **All** unless
  one is required; a Catalog with none has no Filter.
- **Badge**: neutral (glass), accent, IMDb and danger.
- **Switch** 60×34: lavender with an ink knob when on.
- **Search field** and **text field** (72px, radius 18 or full). A field's label
  sits above it. The search field has one clear control, its own.
- **Search as you type** (#439, both clients): the query is asked about 400 ms
  after the last keystroke, and at once on Enter, which also asks again whatever
  failed. A lone Latin letter or digit waits for Enter, and an emptied field
  returns to the opening state. Rows arrive without taking focus from the field.
- **Search results** (#449, both clients): every card has the Title's name, on
  one line, and its year under it, in the rows and in their grids. The first row
  is **Best match**: up to ten Titles whose name matches the query (exact, then
  start, then whole word, then part; then each source's own order; films before
  series), each Title once, and it opens an Addon's copy before TMDB's. It waits
  for every answer, or 1.5 s after the first. From then on its cards do not move
  and later answers only add at the end. With no match by name there is no row.
  In the window, Down from the field lands on its first card.
- **Size stepper**: minus, a track with a lavender level and a knob, plus, and the
  value. It runs from 25% to 300% in 5% steps.
- **Sync control**: −0.1 s, the value, +0.1 s and Reset.

### Carousels

Every sideways track (a Home row, a Search row, a Title's seasons and episodes, the
seasons over the player's Episodes list) is a carousel, with the same hands on it.
Seasons never wrap: they take one line, on the phone too, and it opens with the
season being watched in the middle. It keeps its own scroll, which the D-pad's
reveal moves the least it can (§6) and the Tab key as the browser does.

- **Drag** with the mouse, with inertia. The track follows the pointer from where
  it was pressed, a fling carries on, and it comes to rest with a card at the
  leading margin (or at the end of the track). A press that is mostly up or down
  is the page's. A drag never opens a card, even one it returns to where it
  began. A finger keeps the browser's own scrolling.
- **Arrows** (56, the surface at 88% with a shadow) at both sides while the pointer is over
  the row, level with the middle of the first card. One screenful a press, on a
  card. One is gone at the end it points to, both are gone in navigation
  modality, and neither is a focus stop. The left one sits past the nav rail's
  120px strip, so reaching it does not open the rail.
- **Wheel**: a plain vertical wheel scrolls the page. Shift+wheel (as either delta)
  and a sideways gesture scroll the row.

### Rows and panels

- **Stream row** 848×128: a tier box (lavender for 4K, 1080p on surface-3) and a
  play disc; the Stream playing now takes a lavender outline and a **PLAYING**
  badge. A **standard row** (*amended 2026-12-23, #438*) leads with what tells
  two Streams apart (§9): the resolution in the tier box, then *source · HDR*,
  then *audio · size* and the languages (#501), then **Cached** or **Not cached**
  and the release name.
  Otherwise it is drawn with the Addon's own text: the name as the Addon gave
  it, the details (peers, size, source) with icons and the marks the name
  declares.
- **A Stream's whole text** (#438) is one step from its row. In the window the
  focused row's is at the foot of the panel, up to five lines in a fixed room, so
  no press is needed and no row moves; under a pointer it is the row's tooltip.
  On the phone a row has a second control, *Full text*, that opens it under the
  row, because a tap on the row plays.
- **Track / option row** 372×64: a title, a detail line, and a lavender check when
  chosen.
- **List row** 880×76: an icon, a label, and either a value with a chevron or a
  switch.
- **Addon row** 880×112: logo tile, name, what it serves, version, and the
  switch. The tile holds the manifest's `logo`, whole, or the puzzle piece where
  there is none or it does not load; the phone's row does the same. It shows no origin and no reachability (ADR-0044 §1). Focused, it adds
  details, move up, move down and remove. In its moving state it is lavender with
  a drag handle and the hint *Up and down to move · OK to place*.
- **Addon sync** (#551, ADR-0060), on the Addons screen between the install form
  and the list, in both clients: a switch row, off, and under it what turning it
  on sends. The press asks for a second one, on *Send addresses and turn on*,
  with focus on **Cancel**. A first sync with Addons on both sides shows three
  lists by name (in, out, removed) under *Join both* (focused), *Use the
  account's (removes N)* in red, *Not now* and *Turn off*; Back is *Not now*.
  Once on: what it is doing, *Sync now*, and *Worth knowing*, one sentence per
  Addon with something to say, in plain text and never a warning dress. Names
  only, never an address. Signed out it is the Sign-in choice alone. Long lists
  are focusable row by row, so a D-pad reads them to the end. A disabled row
  says it stays in the account. A Host with no Addons is also offered it under
  the Stremio account in Settings.
- **Ranked row**: the position in a lavender disc, the language, and up, down and
  remove.
- **Panels**: the side panel (936×1032, radius 28) for Streams; the floating panel
  (840×540, radius 24) for the player's menus, in two columns split by a rule;
  the confirm card (640×300), whose focus starts on Cancel.
- **Streams screen**: Back at the top left, where the Title's is, and the side
  panel, which has no close of its own there. The screen stays as it is while the
  Addons are asked: only what the panel holds changes when they answer.
- **Streams arriving** (picker, player panel and Remote, #437): the list opens
  with the first Addon that has Streams, and focus goes to its first row. Later
  groups go below the ones shown, so nothing on screen moves. One line in the
  subtitle's place names the Addons still asked. Addons with nothing to play, or
  that failed, come last, once all have answered; only then can the list say it
  is empty.
- **A long Stream list** (picker, player panel and Remote) draws 60 rows, and
  60 more as focus or scroll nears the end. The Stream playing is drawn wherever
  it stands, and the counts are always the whole list's.
- **Row grid** (*See all*): a full-screen Level over the row's screen. Its head is
  Back, the row's name (as a Screen title) and where the row comes from (with the
  query, on Search). Under it, everything the row holds in the poster grid (wide
  cards with captions for Continue watching), between the full margins, so columns
  are added as the window widens. It opens on its first card, reads the next page
  as the scroll or the focus nears the end, and shares those pages with the row: a
  Home row draws the count *More* reached (20 to start), or every card read once
  its grid reads a later page. A failed page keeps the cards and offers the Addon notice. Back
  returns to the control that opened it.
- **Addon notice**: a red-tinted row with the warning icon, *X did not answer*,
  the Host's reason verbatim, and Try again.
- **Empty state**: a glyph disc, a title, one line and one action, centred.

### On-screen keyboard

*(#440, amended #509)* Two things open it on a focused text field, in the window
only: the pad's A, and the OK of a TV remote. A remote is a keyboard to the page,
so its OK is an Enter on a field the arrows reached and nothing was typed in. A
click and a real keyboard never open it. It is a sheet at the foot (dense panel,
radius 28 on top, blur), five rows of 60px keys (radius 14, glass) 96px wide with
8px between them; it rises with a floating panel's motion.

*(#570)* The Android TV app draws none of it: there OK, or a pad's A, on a text
field opens Android's own keyboard, and Left or Right past the text's end leaves
the field, a remote having no Tab.

- **Pages**: letters, *Signs* and *Accents*. On every page Backspace ends the
  digits row at the top right, the two other pages end the next two rows, and the
  last row is caret left, caret right, a wide *Space* and *Submit* (lavender, the
  primary action). It opens on *g*, and a new page keeps the cursor's place.
- **Shift** is for one letter; a second press locks it (*Caps*), a third lets go.
  It is lavender while on.
- **Focus** stays in the field, which keeps its caret and its white focus, so a
  real keyboard goes on typing into it. The key the cursor is on is white with
  ink. Rows stop at their ends, and the first and last rows are walls.
- **Pad**: A presses and B closes back onto the field. Without moving the cursor,
  X erases, Y is a space, Start submits, LT is shift, RT the next page, LB and RB
  move the caret. Each of those keys names its button in its corner. Held
  directions, X, LB, RB and A on Backspace repeat; letters do not.
- **Remote**: the arrows, OK and Back do all of it, and no pad button is named. A
  letter from a real keyboard closes it and is typed as ever.
- **The field stays in sight**: where the keyboard would cover it, the screen
  rises just enough, 24px clear.
- **A password** is never written on it: there is no preview of any field.

### Player

- **Top bar**: back, the Title and the episode, the Stream's marks (resolution,
  HDR, audio), and close.
- **Seek bar**: the elapsed time, a track with buffered and played fills, chapter
  ticks in ink, a white playhead, and the time remaining. Focused, the bar
  thickens and the frame under the playhead shows above it. *(Amended
  2026-12-23, #441.)* A held Left or Right grows its step: 10 s, 30 s, 1 min,
  5 min; a press is 10 s, and a held step stops 30 s short of the end. A hold,
  on key or pad, moves the playhead and seeks once, when it is let go. On a pad
  the triggers step by chapter.
- **Controls**: volume, the transport (−10s, play/pause, +10s), next episode, and
  the menus: picture, subtitles & audio, streams, episodes, speed, chapters,
  details and full screen. The open menu's button is white. A film has no next
  episode control; an episode keeps it. Down from the controls puts the OSD
  away at once and focus rests on the picture; a held Down stops at the controls,
  and only a fresh press puts them away. Up or Down from the picture enters them.
  *(Amended 2026-12-25, #573.)* The OSD also goes away by itself wherever focus
  is, after 3 s following the pointer and 5 s following a key or a pad. An open
  menu, the Autoplay countdown and **Still watching?** hold it up, and so does an
  ended Stream while its **Next episode** is in it.
  *(Amended 2026-12-25, #559.)* A control the Player lacks is not drawn, on the
  window or the Remote, and a menu left with none is not offered. A computer's
  Player lacks none (ADR-0057 §2).
- **Names and hover**: every icon-only control of the player, the top bar's
  included, shows its accessible name in a small chip (ink at 80%) while it has
  focus or is under the pointer: above the controls, below the top bar, and never
  for the control whose menu is open. It has no motion. Under the pointer an icon
  button gains a glass wash over its own fill, and the volume level shows its
  knob. Hover never moves focus.
- **Subtitles & audio** *(amended 2026-12-23, #442)*: Sync and Size sit in the
  Subtitles column, under the Tracks. The panel grows with them up to the top
  bar; past that the Tracks scroll, with a fade on a cut edge. The menu opens on the active
  Track, on **Off** only where subtitles are off. A Track is led by its language,
  then *hearing impaired* or *forced*; its own title is the second line where it
  says more. The preview in Settings draws what mpv draws by default.
- **Opening**: the Title's logo filling in, or its name over a bar. **Stalled**:
  the spinner, a lavender third of a ring.
- **Up next** and **Still watching?** cards sit at the bottom right.
- **Docked transport**: where the picture is not in the window (mpv has its own,
  or there is none) there is no OSD. A band at the foot of the page, 144 tall on
  surface under a rule, carries *Now playing*, the Title and where the picture
  went; play and pause; the seek track between its two clocks; Cancel or Keep
  watching while Autoplay waits; the volume with mute; and Stop. The page above
  gives up its height. The mockup does not draw it.

## 9. Artwork and marks

| Surface | Chain |
|---|---|
| Hero, Title page | backdrop, under a left and a bottom scrim → landscape poster → the name in Screen title type over canvas |
| Logo | the name in type until the logo has loaded, then the Title's logo in the same box, fitted and anchored bottom-left; never both, and never an empty box (#540). Posters, rows, bars, the Remote's player and dialogs name a Title in text |
| Poster card | poster → the name centred on surface-2. Its Title's logo is fetched after the poster, for the hero and the page it opens |
| Wide card | backdrop → episode still → surface-2; the logo over it → the name |
| Episode card and row | still → surface-2 with S#E# and the name |
| Remote | the Title's poster beside its name; the ambient background is the backdrop at 14% |

A **near-black logo** is drawn white so it reads on the dark canvas (its strongest
channel is under 60, so a deep red one keeps its colour), and one with nothing
drawn in it counts as no logo. Where a Title's own logo is missing, does not load
or is blank, metahub's for its IMDb id is tried before the name is left to stand. A logo is
never stretched, and art is cropped to cover its box from the centre, except the
hero's backdrop, anchored 10% from its top: heads sit near the top and the foot is
under a scrim, so a frame wider than the art crops mostly from below. A scrim is
canvas fading to clear: from the left at 94% for text over art, and from the bottom
at 100% where rows start.

*(Amended 2026-12-25, #573.)* Where the address says a size (TMDB), a poster card
and the Home hero's backdrop ask for the one near the pixels they are drawn on,
never more than the address gave. On a device whose Host says it is small
(ADR-0058 §3) the backdrop is 1280 on a 1080p screen, instead of the 4K original.
Any other address is used as it is.

Marks:

- **IMDb**: the yellow badge and the rating in the meta line, only when the Host
  carries a rating.
- **Watched**: a check on an ink disc, **lavender** on a poster and green
  (`--mq-ok`) on an episode card. **Progress**: a lavender bar on a 28% white
  track.
- **UP NEXT**: the accent badge on a wide card.
- **Quality and source** (*amended 2026-12-23, #438*): a stream row shows what
  was read from the Addon's words, always in this order: resolution, source
  (BluRay REMUX, REMUX, BluRay, WEB-DL, WEBRip, WEB, HDTV, DVD, CAM, TS, TC,
  SCR), HDR (Dolby Vision, HDR10+, HDR10, HLG, HDR), audio, size. The languages
  written follow on the same line (#501), compact, behind a speaker (audio),
  captions (subtitles) or a globe where the text does not say which, the
  person's own first, three of a kind and then *+N*. Nothing is
  guessed: what was not read is left out, and a Title's words are never read as
  attributes. A row is standard when a resolution or a source was read;
  otherwise, and for every Stream under the Host preference *Show the Addon's
  own text* (off by default), it is the Addon's words, verbatim. The debrid mark
  is shown where the Addon marks it. The words are never lost (§8, *A Stream's
  whole text*) and Streams are never re-ranked.
- **Failure**: the danger tint, the warning icon and the Host's reason verbatim
  (`addon_unreachable`).
- **Waiting**: the spinner only where something is Stalled; a Stream that is
  opening shows its logo filling in.

## 10. Copy voice

Two vocabularies, and they do not mix:

- **Host words stay on controls and heads**: Streams, Addons, Library, Catalog,
  Continue watching, Settings, Pairing code, Up next, Autoplay. A control never
  renames a Host concept.
- **Everything else is plain, present tense and short**: *Nothing in your Library
  yet*, *Discover needs a TMDB key*, *Up and down to move · OK to place*. No
  exclamation marks, and no second sentence that repeats the first. A head is a
  name, not a sentence.

Errors quote the Host's own words and the Action's refusal verbatim, and add at
most one line saying what the person can do. A confirmation names the thing and
states the consequence in the Host's words (*The device's token stops working
immediately. Every other paired device keeps working.*).

## 11. The Remote

The same palette, family, icons, marks and focus rules, at hand scale, on a
390×844 phone with a 16px gutter.

| Role | Value |
|---|---|
| Minimum target | 44px |
| Tab bar | 64px of items over a 34px home-indicator inset; six items of 65px, glyph 24, label 11/600–800; a solid surface, so nothing under it is read through |
| Now-playing strip | 64px, 8px from the edges, radius 16, glass; the Title's poster (36×54), name, time left, −10s and play/pause, and a lavender progress line on its bottom edge |
| Large header | 28/800 name, 13 subtitle |
| Level header | back, the name 17/800, a subtitle 12 |
| Row head | 20/800 |
| Body | 14–15, line 20 |
| Caption | 12–13 |
| Poster | 116×174, radius 12, in three columns 5px apart |
| Wide card | 264×149, radius 14 |
| Bottom sheet | radius 28, a grabber, the title 22/800 and close |

- **The Home hero** fills the top 520px: the backdrop, the logo centred, the facts,
  Watch now and Details, and the ticks. It rotates and swipes. With no focus to
  follow, it has no following mode.
- **The remote** fills the screen when the strip is pressed. It has collapse and
  stop, and *Playing on the Host*. The Title's poster (148×222) sits beside its
  name, the episode in lavender and its description. Under them come the Stream's
  marks, the seek bar, the transport (previous episode, −10s, play/pause in
  lavender at 80px, +10s, next episode), the volume box, seven menus (Subtitles,
  Picture, Streams, Episodes, Speed, Chapters, Details) that open one bottom sheet,
  and the Autoplay switch.
- **The Title page** (#535) says what the window's does (§8). The scores have a
  line of their own under the facts, wrapping to two lines at most; a score that
  does not fit is left out whole. A film has the tagline, the synopsis and the
  crew, then the **cast** (96 portraits) and **More like this** as sideways rows.
  A series keeps its episodes where they were and has both rows under them; the
  episode list is vertical and long, so its head carries *Cast ↓*, which scrolls
  to the row. A cast card is not a button. Back from a *More like this* card
  returns to the season and the scroll that were left.
- **See all** is in the row head, at the trailing edge: a ghost text control in
  lavender, *See all*, whose target is 44px tall and runs into the gutter so the
  head stays 28px. It is on every Home Catalog row, Continue watching and every
  Search row that has at least one card, and its accessible name says the row
  (*See all of Popular (Cinemeta)*). A long row name truncates and keeps it.
- **More card** ends every Home Catalog or Search row track when more cards
  remain or a next page can be asked (#413), matching the phone poster size
  (116×174, radius 12) on surface-2 with a plus icon and **More**. It follows
  the same rule as the window (`src/core/rowMore.ts`): 20 cards a press,
  revealing held cards before asking the next page, *Reading…* while busy,
  **Try again** after a failed page, and no card when nothing is left. Search's
  TMDB row loses its separate *Read on* button. *(Amended 2026-12-20.)*
- **The row grid** is a Level over the row's screen, with the level header (Back,
  the row's name, a subtitle of who it is from and the query). Posters sit in the
  same three columns as Discover. Continue watching is one column of wide cards
  filling the 358px of content (16:9-ish, radius 14), each with its caption; an
  entry whose Addon is gone is drawn and pressed like any other. It opens at the top, reads the
  next page as its end nears, and says *Reading more…*; a failure, a retry and an
  empty row use the Addon notice and the quiet note the window's grid prints.
- **Discover over an Addon** (ADR-0054): Type keeps its menu; **Catalog** and
  **Filter** are pills that open a bottom sheet, one row a choice, the chosen one
  checked and a long name wrapping. Catalog shares Type's line; Filter has its
  own.
- **Lists** use the phone's rows: stream rows 358×112, episode rows with the
  still, the description under it, and Settings and Addon rows of 60–76px. Addons
  has an **Edit** mode with remove (red minus) and drag handles.
- **Pairing** is a screen of its own: the mark, *Pair with your Host*, six code
  cells, the Host's address and Pair. A code typed or pasted in full is sent by
  itself, once; a refused one waits for an edit or a press on Pair, because
  attempts are limited. A scanned code is filled in and waits for Pair
  (ADR-0017 §3). A phone pairs under a name read off its browser and system
  (*Chrome on Android*, else *Phone*). One the Host has disconnected says so
  here until it pairs again; a first visit does not. *(#459.)*
- **The TMDB key gate** follows the same quiet, single-panel form in both
  clients when the Host holds no key (on the Remote, after pairing; never while
  the first Snapshot is still pending): the mark, *Add your TMDB key*, a short
  line saying why it is needed, the masked `TextField` (initial focus, keeping
  the draft on refusal), the primary *Save key* button, the URL to create a key,
  and the TMDB logo and attribution notice. Back, Escape, and gamepad B do
  nothing; window chrome (fullscreen, close) stays live on the desktop. All
  colours, radii, glass, and type come from existing `--mq-*` tokens.
- **Who's watching?** *(#600.)* In place of every destination, with no tab bar or
  strip, where the window would ask (§8): 104 circles of picture or initials in two columns,
  a lock on one with a PIN. The PIN has a screen of its own with a dot for each
  digit and keys of the page's own, 68px tall: no field, so the browser has
  nothing to show, keep or fill. A held key is one press, and Back waits while a
  choice is checked. **Switch profile** is the first row of Settings, naming the
  profile in use; while something plays or is paused it only says to stop first.
- **Remote devices** is a Settings leaf, not a seventh destination.
- **A device row**, in both clients, says the name and, under it, *Paired 12 Nov
  2026 · Last connected today* (*yesterday*, or a date). A device that has not
  connected shows no second half. The revoke confirmation keeps the name in its
  title and repeats that line before the consequence. *(#459.)*
- **The Pairing card** carries a QR code of the page's address, dark on a white
  tile in both clients: the one light surface, because cameras need it. Under it,
  *The phone cannot open the page?* gives the firewall command (Linux, window
  only) or, on a Windows Host, three steps to check (both clients). *(#470.)*

## 12. What is provisional, and where it is judged

Each of these may move once, with the measurement written back here:

- **The lavender on the panel.** `#C4A7E7` may read greyer or pinker on the
  Windows panel than on the mockup. One correction is allowed, judged in the
  owner's Windows walkthrough.
- **The glass.** The blur's cost in WebView2 over a playing picture, and the
  panels' opacity (88–97%). If the blur is too expensive, a panel becomes
  opaque surface; its shape stays.
- **The focus scale.** 8%, 7% and 6%, judged at ten feet on the panel.
- **The opacities over a picture.** The OSD scrims, the dims (30–60%) and the
  ambient background on the phone, judged over a bright film.
- **The reference frame.** The scaling of §4, its 0.5px floor and its lack of a
  ceiling, judged on the panel.

## 13. What this record does not decide

- **Behaviour**: Actions, Snapshots, the focus model, the level stack, the Back
  order, auto-hide and the Remote flow. ADR-0043 §4 lists what the drawing asks
  for beyond today; each item is its own ticket, reasoned against `CONTEXT.md`.
- **The tests**: the presentation locks and the behaviour suites stay governed by
  ADR-0032.
- **The release**: Marquee is the only design of the window and of the Remote.
  It was built on `integration/marquee` and reaches `main` whole, after the
  owner's walkthrough of the Windows build.
- **Anything the Host says**: this record draws the Host's vocabulary and never
  invents a word for a Host concept.
