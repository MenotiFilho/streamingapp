import { useContext, useEffect, useRef } from "react";

import {
  DEFAULT_RULES,
  decideMove,
  entryFocus,
  rehome,
  type Direction,
  type Focus,
  type Layout,
  type Rules,
} from "./focus";
import {
  isTypingTarget,
  keyIntent,
  REPEAT_AFTER_MS,
  REPEAT_EVERY_MS,
  REPEATABLE,
  type Intent,
} from "../core/input";
import { inputModality, markNavigation } from "../core/inputModality";
import { useDevice } from "./device";
import { arrowLeavesField, textEntry } from "./keyboard/field";
import { ScreenKeyboardContext } from "./keyboard/screenKeyboard";
import { firstFocusable, focusOf, readLevel } from "./layout";
import { focusLanded, onRevealed, reveal, scriptFocusOptions, type RevealAxis } from "./reveal";
import { useGamepad } from "./useGamepad";

type Remembered = Focus & { element: HTMLElement | null };

export type SpatialFocusOptions = {
  /** The root of the level that is on top — the base, or a pushed overlay. */
  root: () => HTMLElement | null;
  /** A stable id for the level; each level keeps its own focus. */
  levelKey: string;
  /** What Back means when the top level has no more local answer. */
  onBack: () => void;
  /**
   * The level's own first look at an intent that is not Back — the player's
   * Up/Down ladder and its volume. Return true when the level took it, and the
   * focus engine leaves the intent alone.
   */
  onIntent?: (intent: Intent, repeats?: number) => boolean;
  /** The edge rules this level uses; the settled defaults when omitted. */
  rules?: Rules;
};

/**
 * Drive one level's focus from the DOM.
 *
 * The hook reads the level's rectangles into the pure model, decides a move,
 * and paints the result by focusing the element. It remembers where each level
 * was left so a pushed overlay restores the exact focus underneath when Back
 * pops it, and it re-homes focus when the control it was on disappears.
 *
 * Keyboard and standard-mapping gamepad are one intent stream here. The phone
 * companion has no pad column: it is served over plain HTTP, an insecure
 * origin where `getGamepads()` returns nothing (research #49).
 */
export function useSpatialFocus({
  root,
  levelKey,
  onBack,
  onIntent,
  rules = DEFAULT_RULES,
}: SpatialFocusOptions) {
  const rootRef = useRef(root);
  const rulesRef = useRef(rules);
  rulesRef.current = rules;
  rootRef.current = root;
  const keyRef = useRef(levelKey);
  keyRef.current = levelKey;
  const backRef = useRef(onBack);
  backRef.current = onBack;
  const intentRef = useRef(onIntent);
  intentRef.current = onIntent;
  /** The on-screen keyboard, where the shell mounted one (#440). */
  const keyboard = useContext(ScreenKeyboardContext);
  const keyboardRef = useRef(keyboard);
  keyboardRef.current = keyboard;
  /** A remote with no Tab: an arrow past a field's text leaves it (#570). */
  const remoteOnly = useDevice().systemKeyboard !== null;

  /** For each level, where each region was last left. */
  const regions = useRef(new Map<string, Record<string, number | undefined>>());
  /** For each level, the exact control focus was on, if it is still there. */
  const remembered = useRef(new Map<string, Remembered>());
  /**
   * For each level, the last control focus was on outside the rail, the window
   * chrome and a dialog. The rail's Right returns here when the rules ask for
   * it, so leaving the content for the programme index is not a one-way trip.
   */
  const lastContent = useRef(new Map<string, Remembered>());
  /** The control the reveal last ran for, so an ordinary render does not scroll again. */
  const revealed = useRef<HTMLElement | null>(null);
  /** The control `move` has just measured: its own focus event need not measure again. */
  const measured = useRef<HTMLElement | null>(null);
  /**
   * The axis the next reveal centres. A D-pad move sets the axis it moved on
   * before focusing; the focusin listener consumes it synchronously inside
   * `.focus()`. Any other reveal — a mount, a Back restore, a destination
   * change — centres both.
   */
  const pendingAxis = useRef<RevealAxis>("both");
  /** A held key's first and last accepted press, so the keyboard repeats like the pad. */
  const keyRepeat = useRef(new Map<string, { first: number; last: number }>());

  /**
   * Take a direct `focusAndReveal`'s reveal as the engine's own, so the render
   * that follows does not repeat it. A control outside the level is not the
   * engine's to guard.
   */
  const seedRevealed = (element: HTMLElement) => {
    const activeRoot = rootRef.current();
    if (activeRoot?.contains(element)) {
      revealed.current = element;
    }
  };

  const regionMemory = (key: string): Record<string, number | undefined> => {
    let held = regions.current.get(key);
    if (!held) {
      held = {};
      regions.current.set(key, held);
    }
    return held;
  };

  /**
   * Reveal a focused control once, and only when focus actually moved to it.
   * The focusin path catches programmatic focus anywhere in the level; the
   * guard keeps a re-render from scrolling a control a person deliberately
   * wheeled away. Focus leaving the level forgets the guard, so a return to the
   * same control reveals it again.
   *
   * Pointer modality reveals nothing: the focus still moves and the engine
   * still remembers it, but the room is under direct manipulation and the
   * decoration belongs to navigation (ADR-0037). The axis is consumed either
   * way, so a later navigation reveal never inherits a pointer press's axis.
   */
  const revealFocused = (element: HTMLElement) => {
    const axis = pendingAxis.current;
    pendingAxis.current = "both";

    const activeRoot = rootRef.current();
    if (!activeRoot) {
      return;
    }
    if (!activeRoot.contains(element)) {
      revealed.current = null;
      return;
    }
    // A pointer's focus move is not revealed, and what was revealed before it may
    // have been scrolled away since, so it is forgotten.
    if (inputModality() !== "navigation") {
      revealed.current = null;
      return;
    }
    if (revealed.current === element) {
      return;
    }
    revealed.current = element;
    reveal(element, { axis });
  };

  /**
   * Focus without the browser's own scroll, then reveal. The focusin listener
   * may have revealed it already (focus moves fire it synchronously); the guard
   * makes the second look a no-op. Focus can also be refused — a remembered
   * control that turned disabled or hidden since the level measured it — and its
   * 0x0 rectangle would jolt the page, so only the element that now holds focus
   * is revealed.
   */
  const focusElement = (element: HTMLElement, axis: RevealAxis = "both") => {
    pendingAxis.current = axis;
    element.focus(scriptFocusOptions());
    const landed = focusLanded(element);
    if (!landed) {
      pendingAxis.current = "both";
      return;
    }
    if (revealed.current !== landed) {
      // The focusin listener did not get there first; take the axis now.
      pendingAxis.current = axis;
      revealFocused(landed);
    }
  };

  const rememberFocus = (focus: Focus, element: HTMLElement | null) => {
    const key = keyRef.current;
    regionMemory(key)[focus.regionId] = focus.index;
    remembered.current.set(key, { ...focus, element });
  };

  /** Hold where focus is, and the content to come back to. */
  const keep = (layout: Layout, focus: Focus, element: HTMLElement) => {
    const kind = layout.regions[focus.regionId]?.kind;
    if (kind !== undefined && kind !== "rail" && kind !== "window" && kind !== "dialog") {
      lastContent.current.set(keyRef.current, { ...focus, element });
    }
    rememberFocus(focus, element);
  };

  const rememberElement = (element: HTMLElement) => {
    if (element === measured.current) {
      return;
    }
    const activeRoot = rootRef.current();
    if (!activeRoot || !activeRoot.contains(element) || !element.hasAttribute("data-focusable")) {
      return;
    }
    const { layout, elements } = readLevel(activeRoot, regionMemory(keyRef.current));
    const found = focusOf(element, elements);
    if (found) {
      keep(layout, found, element);
    }
  };

  /**
   * Where the content was last focused, if that control is still one this level
   * can give focus to. A control that left, turned disabled, or was pruned with
   * an emptied region is not a landing, and the rail's Right falls back to the
   * first content control instead.
   */
  const rememberedContent = (
    activeRoot: HTMLElement,
    elements: Record<string, HTMLElement[]>,
  ): Focus | null => {
    const held = lastContent.current.get(keyRef.current);
    const element = held?.element;
    if (
      !element ||
      !element.isConnected ||
      !activeRoot.contains(element) ||
      !element.hasAttribute("data-focusable") ||
      element.matches(":disabled")
    ) {
      return null;
    }
    return focusOf(element, elements);
  };

  const ensureFocus = () => {
    const activeRoot = rootRef.current();
    if (!activeRoot) {
      return;
    }
    // A mount, a Back restore or a destination change is not a direction: both
    // axes are centred.
    pendingAxis.current = "both";

    const active = document.activeElement;
    // A control inside an inert subtree is not this level's focus even when
    // the active element still points at it: the dock keeps the frame as the
    // root while the level beneath turns inert.
    if (
      active instanceof HTMLElement &&
      active !== activeRoot &&
      activeRoot.contains(active) &&
      !active.closest("[inert]") &&
      active.hasAttribute("data-focusable")
    ) {
      // A control auto-focused while the level mounted reaches neither the
      // engine nor a focusin listener that was not bound yet; reveal it once.
      revealFocused(active);
      return;
    }

    const key = keyRef.current;
    const memory = regionMemory(key);
    const { layout, elements } = readLevel(activeRoot, memory);
    const held = remembered.current.get(key);

    if (held) {
      const exact = held.element;
      // An inert control is not this level's focus even when the active
      // element still points at it: the dock keeps the frame as the root while
      // the level beneath turns inert, and jsdom does not blur it the way a
      // browser would.
      if (
        exact &&
        exact.isConnected &&
        activeRoot.contains(exact) &&
        !exact.closest("[inert]") &&
        exact.hasAttribute("data-focusable")
      ) {
        focusElement(exact);
        return;
      }

      const landing = rehome(layout, held, rulesRef.current);
      if (landing) {
        const target = elements[landing.regionId]?.[landing.index];
        if (target) {
          rememberFocus(landing, target);
          focusElement(target);
          return;
        }
      }
    }

    const first = firstFocusable(activeRoot);
    if (first) {
      rememberElement(first);
      focusElement(first);
    }
  };

  /**
   * Take focus into a destination's page (#447): the control its content was
   * left on, else its first one. False while the page has nothing to focus.
   */
  const enterPage = (page: HTMLElement): boolean => {
    const first = firstFocusable(page);
    if (!first) {
      return false;
    }
    // The memory is a scratch one, so a region still loading is not forgotten.
    const { layout, elements } = readLevel(page, {});
    const head = focusOf(first, elements);
    // A screen mounted again holds new elements: then go by region and place.
    const held = lastContent.current.get(keyRef.current) ?? null;
    const at = held && (focusOf(held.element, elements) ?? held);
    const landing = head && entryFocus(layout, at, head);
    focusElement((landing && elements[landing.regionId]?.[landing.index]) || first);
    return true;
  };

  const move = (direction: Direction) => {
    const activeRoot = rootRef.current();
    if (!activeRoot) {
      return;
    }

    const key = keyRef.current;
    const { layout, elements } = readLevel(activeRoot, regionMemory(key));
    const active = document.activeElement;
    const current =
      focusOf(active instanceof HTMLElement ? active : null, elements) ??
      remembered.current.get(key) ??
      null;

    if (!current) {
      ensureFocus();
      return;
    }

    const rules = rulesRef.current;
    const last =
      rules.railExit === "last" ? rememberedContent(activeRoot, elements) : null;
    const decision = decideMove(layout, current, direction, rules, last);
    if (decision.kind === "blocked") {
      return;
    }

    const target = elements[decision.regionId]?.[decision.index];
    if (target) {
      keep(layout, { regionId: decision.regionId, index: decision.index }, target);
      measured.current = target;
      focusElement(target, direction === "left" || direction === "right" ? "x" : "y");
      measured.current = null;
    }
  };

  const run = (intent: Intent, source: "key" | "pad" = "pad", repeats = 0) => {
    // Directional intents and any gamepad/D-pad input enter navigation modality
    // (#392, ADR-0037); keyboard Back keeps the current modality so Escape in
    // pointer mode does not force following mode.
    if (source === "pad" || intent !== "back") {
      markNavigation();
    }
    // Only the pad opens the on-screen keyboard, and while it is open the
    // pad is all its own.
    if (source === "pad" && keyboardRef.current?.take(intent)) {
      return;
    }
    if (intent === "back") {
      backRef.current();
      return;
    }
    // The level on top gets the first word: the player's Up/Down ladder and its
    // volume are not geometry, and its own answer is the one that holds.
    if (intentRef.current?.(intent, repeats)) {
      return;
    }
    if (intent === "activate") {
      const active = document.activeElement;
      if (active instanceof HTMLElement && active.hasAttribute("data-focusable")) {
        active.click();
      }
      return;
    }
    // The pad and the keys ask the focused control for its menu the way a right
    // click does; a control with none does nothing.
    if (intent === "menu") {
      document.activeElement?.dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, cancelable: true }),
      );
      return;
    }
    // Anything the level did not claim and the engine has no use for — a
    // volume step outside the player — is not a move and is ignored.
    if (intent === "up" || intent === "down" || intent === "left" || intent === "right") {
      move(intent);
    }
  };

  const runRef = useRef(run);
  runRef.current = run;
  const rememberRef = useRef(rememberElement);
  rememberRef.current = rememberElement;
  const ensureRef = useRef(ensureFocus);
  ensureRef.current = ensureFocus;
  const revealRef = useRef(revealFocused);
  revealRef.current = revealFocused;
  const seedRef = useRef(seedRevealed);
  seedRef.current = seedRevealed;

  // Direct focus moves (`focusAndReveal`) reveal without the engine, so their
  // control seeds the guard the engine's own reveal keeps. The subscription is
  // declared before `ensureFocus`'s effect: on a mount, a child's focus effect
  // runs before the engine's effects, and the replay in `onRevealed` lets that
  // same first `ensureFocus` skip the repeat. A later render is covered too.
  useEffect(() => onRevealed((element) => seedRef.current(element)), []);

  // Something is always focused on the level that is on top. This also puts
  // focus back when an overlay pops, and re-homes it when a control vanished.
  useEffect(() => {
    ensureFocus();
  });

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) {
        return;
      }
      // Under the on-screen keyboard a real one types as ever; only the keys
      // that would leave the field are held back, and Escape closes it.
      if (keyboardRef.current?.isOpen()) {
        if (event.key === "Escape" || event.key === "GoBack") {
          event.preventDefault();
          keyboardRef.current.close();
          return;
        }
        if (event.key === "ArrowUp" || event.key === "ArrowDown") {
          event.preventDefault();
          return;
        }
      }
      const active = document.activeElement;
      const field = remoteOnly ? textEntry(active) : null;
      const intent = keyIntent(
        event.key,
        isTypingTarget(active) && !(field && arrowLeavesField(event.key, field)),
        event.shiftKey,
      );
      if (!intent) {
        return;
      }
      // One press, one Back, as the pad has it: held, it would run through the steps.
      if (event.repeat && !REPEATABLE.has(intent)) {
        event.preventDefault();
        return;
      }
      const now = typeof performance !== "undefined" ? performance.now() : Date.now();
      if (event.repeat) {
        const held = keyRepeat.current.get(event.key);
        if (
          held &&
          (now - held.first < REPEAT_AFTER_MS || now - held.last < REPEAT_EVERY_MS)
        ) {
          event.preventDefault();
          return;
        }
        if (held) {
          held.last = now;
        }
      } else {
        keyRepeat.current.set(event.key, { first: now, last: now });
      }
      event.preventDefault();
      // A held key is told as one, as the pad tells a held button.
      runRef.current(intent, "key", event.repeat ? 1 : 0);
    };

    const onKeyUp = (event: KeyboardEvent) => {
      keyRepeat.current.delete(event.key);
    };

    const onFocusIn = (event: FocusEvent) => {
      if (event.target instanceof HTMLElement) {
        rememberRef.current(event.target);
        revealRef.current(event.target);
      }
    };

    // A control can leave while the level stays: a screen inside the level
    // answers and swaps its waiting state for the real one. The focus engine
    // only re-homes on a render, and that swap is a child's render, so focus
    // would be left on the removed control. Put it back on the next control the
    // level offers.
    const onFocusOut = (event: FocusEvent) => {
      const root = rootRef.current();
      if (!root) {
        return;
      }
      const next = event.relatedTarget;
      if (next instanceof Node && root.contains(next)) {
        return;
      }
      queueMicrotask(() => {
        const latest = rootRef.current();
        if (!latest) {
          return;
        }
        const active = document.activeElement;
        if (
          active instanceof HTMLElement &&
          latest.contains(active) &&
          active.hasAttribute("data-focusable")
        ) {
          return;
        }
        ensureRef.current();
      });
    };

    const onClick = (event: MouseEvent) => {
      const target = event.target;
      if (!(target instanceof Element)) {
        return;
      }
      const control = target.closest("[data-focusable]");
      if (control instanceof HTMLElement) {
        rememberRef.current(control);
      }
    };

    document.addEventListener("keydown", onKeyDown);
    document.addEventListener("keyup", onKeyUp);
    document.addEventListener("focusin", onFocusIn);
    document.addEventListener("focusout", onFocusOut, true);
    document.addEventListener("click", onClick, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("keyup", onKeyUp);
      document.removeEventListener("focusin", onFocusIn);
      document.removeEventListener("focusout", onFocusOut, true);
      document.removeEventListener("click", onClick, true);
    };
  }, []);

  useGamepad(
    (intent, repeats) => runRef.current(intent, "pad", repeats),
    (intent) => keyboardRef.current?.repeats(intent) ?? REPEATABLE.has(intent),
  );

  return { enterPage };
}
