# Focus is an input modality: decoration and centring belong to navigation

Ticket #245. Three navigation bugs and the spine's layout share one seam: focus
is both a navigation instrument and a pointer side effect. A click or a tap was
painting the ivory keyline, the ivory ink and the spotlight wash on the control
under the pointer; the same focus also ran the repertory's centred reveal, so a
click on a fully visible card could recentre the page. The window and the
served Remote draw one kit (ADR-0035 §2), and both showed it. This records the
rule that separates the two jobs: **the last input decides whether focus is
drawn and revealed.**

## 1. The modality is the last input

`InputModality` is `"pointer"` or `"navigation"`. The room opens in `"pointer"`:
a client that mounts with a control focused paints nothing, because the person
has not asked the room to move yet. Any `keydown` means navigation, including
Tab and Enter; any `pointerdown` means pointer. A standard-mapping pad has no
key event, so the focus engine marks navigation itself before it runs an intent.
The modality is a small framework-free store in `src/core/inputModality.ts`, and
the installer writes `html[data-input="navigation"]` (or `pointer`) so every
stylesheet can read the one fact.

The installer takes the page root rather than reaching for a global document:
the entries pass `document.documentElement`, and the suite passes a fake root.
That keeps the core's platform-free rule (ADR-0035 §1) without moving the
decision into either client. Installation is idempotent and cleanable.

Rejected, with reasons: **`:focus-visible` alone** (the pad's focus is
programmatic and would not match; a click can still match after a key, and the
reveal would still centre); **a `:hover` guess** (a touch is not a hover, and a
mouse that only moves must not switch the room); **a modality per screen**
(the window and the Remote would drift, and the kit's ring is one decision).

## 2. Pointer is direct manipulation and shows nothing

In pointer modality pointer presses and programmatic focus paint no focus
treatment: no keyline, no ivory ink, no wash, no focus background, no form
field's focus rule. The stylesheets gate pointer-suppressed `:focus` rules on
`html[data-input="navigation"] <selector>:focus` and mirror the kit's focus
treatment with `:focus-visible` for keyboard `Tab` / `Shift+Tab` in pointer
modality (WCAG 2.4.7, amended #392) so keyboard traversal stays visible without
entering navigation or following mode; text inputs stay clean on both clicks
and `Tab`, and `:hover` stays under the pointer. The browser also counts a
script's focus as `:focus-visible` at launch and after a click on empty space,
and drops it when a `Tab` closes a popover and focus is put back, so a
programmatic focus in pointer modality says which it wants (`focusVisible`): a
ring only when a key was pressed since the last pointer input, and never when
the hidden OSD parks focus on the picture. The picture rings only when keyboard
focus is on it and the OSD is up. Text inputs show their caret alone. The
selected-state branches — `aria-pressed`, `aria-current`, a chosen chip — are
never gated. A selected control is a state, not a focus decoration, and it must
keep saying what it is when the mouse chose it.

The focus still moves. The browser's native focus is what a click on a button
does, and the focus engine still remembers the control for the D-pad, Back and a
destination change. What is removed is the drawing and the scroll, not the
position.

Rejected, with reasons: **hiding the outline but keeping the ink and wash** (a
half-treated control reads as a different selected state); **gating selected
states too** (a person who clicked a chip could no longer see which filter is
on); **a `pointer` class on every control** (the modality is one fact about the
room, and a class per control is the same fact repeated).

## 3. Navigation owns the decoration and the centre

A key or a pad intent is navigation, so the treatment is painted and the focus
is revealed. The reveal centres only the axis the movement used: Left/Right
centres x and minimally reveals y; Up/Down centres y and minimally reveals x.
A mount, a Back restore and a destination change are not a direction: they
centre both axes. `nearest` is unchanged, because a scrollport that is not the
repertory's frame still wants the minimal reveal on both axes.

This is what removes the two-line-title jitter: a horizontal walk between two
cards no longer recentres vertically by half the caption height on every step.
The axis travels through the focus engine as a pending axis set before
`.focus()`; the synchronous focusin listener consumes it, and the guard that
already prevents a second reveal also prevents the fallback path from applying
the axis twice.

Rejected, with reasons: **always centring both axes** (the jitter this ticket
exists to remove); **centring only from the frame's marker** (the marker says
"this screen centres"; it cannot know which direction the person walked);
**a second reveal mode** (the existing centre with an axis is the same rule and
keeps one geometry).

## 4. The cut-off first press is the one pointer scroll

A pointer press on a control that is fully visible activates on the first click,
with no scroll and no ring. A control cut off by its row is a different case: the
browser's own focus scroll would move the row before the click lands, so the
first press only focuses and reveals it minimally; the second press, with the
control now focused at pointerdown, activates. The plan is pure —
`pointerPressPlan({ inRow, wasFocused, fullyVisible })` in
`src/core/pointerPress.ts` — and the DOM half that records the press and walks
the scrollports lives in `src/core/react/pointerPress.ts`, the core's one DOM
pocket (ADR-0035 §1). The record is made at `pointerdown` capture, before the
browser's native focus scroll, then read at `click` capture. A control outside a
row is direct manipulation and always activates.

"Fully visible" means within a pixel. The test sets the control's exact border
box against each scrollport's client box, and the browser snaps that client box
to whole pixels while the control's rect keeps the fraction. A control that
fills its port — the Title's episode rows fill their list's width — therefore
overhangs the snapped box by the remainder and so reads as cut off, at every
window width where the snap rounds down: the first press only focused the row
and the second one opened it. It was found on the Windows build while #275 was
verified, and `main` had it all along. `insidePort` admits less than a whole
pixel past an edge, which is the snap's whole error; a pixel or more is still a
cut-off, and the row at a list's bottom edge keeps the two-press rule.

The window reveals through `focusAndReveal(control, { mode: "nearest", force:
true })`; the Remote calls `focus({ preventScroll: true })` and
`scrollIntoView({ block: "nearest", inline: "nearest" })`. Both are the minimal
reveal, never the centre: the pointer asked for a target, not for the room to
move it to the middle.

Rejected, with reasons: **activating on the first press and letting the browser
scroll** (the activation is a different control from the one the person aimed
at); **always focusing first** (a fully visible control would need two clicks
for no reason); **a timer or a double-click window** (the browser already says
which control was pressed; a clock would make the rule depend on speed);
**comparing the exact boxes with no tolerance** (the snapped client box is the
only port the DOM offers, so every control that fills its port reads as cut off
at some window widths); **rebuilding the port's exact content box from computed
style** (the used size depends on `box-sizing`, the scrollbar and the zoom: more
machinery to reproduce a number the tolerance already bounds); **taking the
episode list out of the rule** (the row that really is cut off at its bottom
would lose the rule, and every other full-width list would stay a window width
away from the same bug).

## 5. The Remote shares the rule

The Remote is a second entry of the same client (ADR-0035), and it installs the
same modality and press rules in its own entry. Its rail carries
`data-kind="row"` so the cut-off rule finds it, and its `scroll-snap-type` and
`scroll-snap-align` are removed: a snap point fights the minimal reveal and made
the rail jump back after a tap. The horizontal scroll, `overscroll-behavior` and
touch scrolling stay.

Rejected, with reasons: **a Remote-only implementation** (two models for one
gesture, and the phone is where the cut-off press matters most); **keeping the
snap and suppressing the reveal** (the card would stay half-cut and the press
would still activate the wrong one); **a second pointer plan in the template**
(the pure plan is the lock, and the Remote imports it).

## Consequences

- A pointer press gets no visual focus; the selected states still carry state,
  and hover still answers. Keyboard `Tab` / `Shift+Tab` in pointer modality
  paints `:focus-visible` using the kit's focus treatment (and expands the nav
  rail when tabbed into) without entering `"navigation"` modality or Home's
  following mode; text inputs stay clean.
- Spatial navigation and assistive-technology arrow/pad focus depend on an arrow
  keydown or a pad intent. A programmatic focus with no input before it stays
  in pointer mode until the next directional key or pad intent, which is the
  intended default; gamepad `back` marks navigation, whereas keyboard
  `Escape`/`Backspace` (`back`) keeps the current modality so backing out of a
  screen in pointer mode does not force navigation decoration or Home's
  following mode. A destination change restores focus under whichever modality
  chose it.
- `reveal(control, { force: true })` is the only pointer scroll. The cut-off
  first press uses it; `focusAndReveal` without `force` focuses with
  `preventScroll` and tells no reveal listener. The *See all* card that ends a
  row also uses it in pointer modality when a key was the last input (`Tab`,
  `Enter`, `Escape`), so a keyboard user's focused card stays in view; never
  after a mouse move, click or wheel (#391).
- The modality is one attribute on `html`, written before the browser moves
  focus, so a stylesheet never has to guess and no component carries a
  `pointer`/`keyboard` prop.
- The spine opens when a spine item takes focus in navigation, as well as on
  hover and an arrow walk; a pointer press on the same item leaves it compact.
  The open/compact width, the label fade and the panel spring are unchanged.
- Tests: `inputModality.test.ts` (keydown, pointerdown, the attribute, install
  and teardown), `pointerPress.test.ts` (the four plans, the rect ports and the
  one-pixel slack), `src/core/react/pointerPress.test.ts` (the fixed-panel
  visibility walk, and a row that fills its snapped port),
  `reveal.test.ts` (the axis, the unchanged nearest, the pointer skip and the
  one forced reveal), `useSpatialFocus.test.tsx` (pointer moves without
  revealing, navigation reveals, the two-press cut-off), `screens.test.tsx`
  (the Title's first press on an episode, and the main button outside any row)
  and `frame.test.ts` (`spineOpensOn`). No CSS is read as text; the two
  presentation locks are unchanged (ADR-0032).
- `docs/design-system.md` §5 is the drawing's home: the keyline, the ink and
  the wash are navigation's, and a pointer focus draws none of them.

## Amendment (#392): arrow keys own navigation; mouse movement and wheel return to pointer

In the Marquee walkthrough (#392), treating every `keydown` as navigation and
ignoring mouse movement made pointer and keyboard use feel sticky: pressing
`Tab` or `Enter` forced navigation modality (and Home's following-focus layout),
while moving the mouse or scrolling the wheel after an arrow key left the room
stuck in navigation modality until a click.

1. **Navigation keys vs pointer keys.** Only directional arrow keys (`ArrowUp`,
   `ArrowDown`, `ArrowLeft`, `ArrowRight`, with `ArrowLeft`/`ArrowRight` inside
   a text input kept for the caret) and gamepad/D-pad intents enter
   `"navigation"` modality. `Tab`, `Shift+Tab`, `Enter`, keyboard
   `Escape`/`Backspace` (`back`), and typing keys leave the room in `"pointer"`
   modality so keyboard focus traversal, activation, and Back work without
   forcing navigation decoration or Home's following mode. `Tab` / `Shift+Tab`
   still paints `:focus-visible` using the kit's focus treatment on controls,
   cards, rows, switches, sliders, and options (while leaving text inputs clean)
   and expands the nav rail when tabbed into.
2. **Returning to pointer.** In addition to `pointerdown`, a `wheel` scroll or
   real mouse movement (`pointermove` with changed pointer coordinates,
   ignoring stationary synthetic events emitted during scroll/layout shifts)
   returns the room to `"pointer"` modality.
3. **Hovering.** Hovering content never moves focus, never scrolls or reveals,
   never swaps the Home hero, and never expands the nav rail (the expanded
   rail's fade gradient carries `pointer-events: none` so hovering over content
   next to the rail never holds the rail open). Hovering the rail itself still
   expands it.

## Amendment (#402): hover opens the rail from its strip, not from the panel

Amendment §3 said that hovering the rail itself expands it. The expanded panel is
three times the width of the collapsed strip, so a panel opened by `Tab` or
by arrows drew under a resting pointer and the pointer then held it open, and so
did one that appeared while content mounted under a pointer at rest.

- The pointer opens the rail only from its collapsed strip, the 120px column. Over
  content, or over a panel it did not open, it holds nothing.
- Once the pointer opened it, the rail stays while the pointer is over the open
  panel, so the labels are reachable, and closes when the pointer leaves the panel
  or the window.
- In navigation modality hover holds nothing, and a hover held when the modality
  changes is let go.
- The rail's region still passes clicks through to the content; the pointer is
  tracked on the page, not by an element over it.

The decision is `railHeldByPointer` in `src/core/homeHero.ts`.

## Amendment (#447, 2026-12-23): a click on a destination lets the rail go

#402 holds the open panel while the pointer is over it. A click on a destination
now closes it at once, even with the pointer at rest there: the choice was made,
and the panel was covering the page it chose. Hover opens it again only after the
pointer has left the collapsed strip, or the window, and come back
(`railDismissalStands`). The choice also takes focus into the page, invisibly in
pointer modality; hover still moves none.

## Amendment (2026-12-23, #491): Back at a page's root is a way out, by steps

Back at a destination's root used to open Home from anywhere in the page. It now
leads out as on a TV: to the rail, on the open destination, then to Home, into
its content as a rail choice goes (#447), and on the rail on Home it stops.
Every Level and every step of a page's own still comes first.

- The rail is a step only in `"navigation"` modality, where there is a focus to
  see. The #392 rule stands: keyboard `Escape`/`Backspace` keep the modality, so
  after a mouse click Back goes straight to Home, as Settings already did (#448).
  Rejected: marking navigation on that `Escape`, which #392 undid.
- A repeating keydown is no longer a Back, as a held pad button never was: one
  press, one step. Directions and volume still repeat.
- The order is in `MarqueeFrame` (the page's step, then `rootBack` in
  `marquee/frame.ts`); with a Level open it stays the shell's.

## Amendment (2026-12-20, #411): carousels are pointer manipulation

A sideways track (a Home or Search row, a Title's seasons and episodes) answers
the mouse directly, and so is pointer modality's:

- A **drag**, a fling, a press of a side **arrow** and a sideways wheel scroll the
  track. None of them moves focus or paints a ring. A drag takes a press out of
  `pointerPress`: the click that follows it is swallowed before it reaches a card,
  so a drag that ends over the card it began on opens nothing.
- The **arrows** exist only in pointer modality. The first arrow key or pad intent
  takes them away, because the D-pad and the keys are the way along then. They are
  never focus stops: out of the Tab order and the focus engine's reach.
- A glide in progress is the pointer's too. Focus, a key, the wheel or a new
  press takes the track back and stops it, and `reveal()` keeps writing
  `scrollLeft` at once.
- A drag does not open the rail: the rail's hover already ignores a pointer with a
  button down, and the left arrow sits clear of its 120px strip.

The decisions are `src/window/carousel/carousel.ts`.

## Amendment (2026-12-23, #487): a carousel's row slides only at its edge

§3 centred the axis a move used. Along a row that slid every card on every step,
and after **More** it centred the first new card in one frame, so the person lost
their place. On x, a carousel's track (`.mq-carousel-track`) now has one rule,
whatever the frame's mode:

- **The least movement that shows the whole card with the row's room**: the
  room the first and last cards already have (the track's own padding, never
  under `REVEAL_MARGIN`). A card inside it scrolls nothing. A card cut at the
  edge, or in the room, is not inside it, and that includes the one Up or Down
  lands on: the focus model still chooses by geometry, and the row moves for it.
- **It glides** through the carousel's own glide (the panel spring) when a person
  walked there: a move in a direction, or a later focus in a row that has
  already shown a card (**More**). A row just drawn, or come back to, is placed
  at once. Reduced motion places every time.
- **Focus moves at once.** While a row glides, its cards are measured where it
  will rest them (`measureRect`), so a press mid-glide is judged as a press at
  rest. A new reveal goes on from the goal. A glide replaced mid-way is never so
  far behind that the focused card is wholly outside the row.
- A reveal's glide gives way to the wheel, a press, `Tab` and any other write of
  `scrollLeft`, not to the keys and focus moves that cause the next reveal.

y is unchanged, and so are grids, lists and the Remote. A reveal that names its
mode (the cut-off first press of §4) keeps its own instant, minimal move.

Rejected: **centring and only animating it** (the whole row still moves on every
step); **the browser's smooth scroll** (a second scroll system, whose
destination cannot be read while it runs); **finishing the glide at each press**
(the row would jump a card before every slide).

## Amendment (2026-12-23, #440): the on-screen keyboard keeps focus in the field

The pad's A on a focused text field opens a keyboard the window draws, mounted
once by the shell. Only the pad opens it: the focus engine offers it each pad
intent first, and while it is open the pad is all its own.

The focus does not move onto the keys. It stays in the field, and the keyboard
draws its own cursor (named to assistive technology by `aria-activedescendant`).
So nothing behind it can take focus, the caret stays where it was left, and a real
keyboard types into the field as ever; its Up, Down and Back are held back while
the keyboard is open. It writes through the input's native value setter and an
`input` event, so a controlled field hears it as typing.

Rejected: **moving focus onto the keys** (the caret and real typing would have to
be forwarded); **a keyboard per screen** (a field added later would have none);
**opening on click or Enter** (those say a mouse or a keyboard is in hand).

The two email fields are `type="text"` with `inputMode="email"`: an email input
has no readable caret.

## Amendment (2026-12-23, #509): a TV remote opens the on-screen keyboard too

A simple Bluetooth remote reaches the page as a keyboard with arrows, OK (`Enter`,
`Accept` or `Select`) and Back (`Escape`, `GoBack` or `BrowserBack`). Nothing in
the event tells it from a real keyboard, so the window goes by what was pressed:
Enter opens the on-screen keyboard only on a field reached by the arrows, with no
letter, Space, Tab, erasing or pointer since. The arrows, OK and Back then drive
it, and the first key a remote does not have closes it. This replaces "only the pad
opens it" and the rejection of Enter in the amendment above; a click still does not.

The cost is one press for a person who walks to a field with a real keyboard's
arrows and presses Enter before typing: the keyboard shows, and goes with the
first letter.

Rejected: **a setting for the kind of remote** (the person would need to know why
the field does nothing); **Enter always opening it** (it submits a search typed on
a real keyboard).
