/**
 * The on-screen keyboard's rules (#440): which keys each page holds, which key
 * a direction leads to, and what a key does to a field's text and caret. The
 * window draws them; nothing here knows about a page or a pad.
 */

import { isNavigationKey, type Intent } from "./input";

export type KeyboardPage = "letters" | "signs" | "accents";

/** Capitals for the next letter only, or until it is pressed again. */
export type Shift = "off" | "once" | "locked";

export function nextShift(shift: Shift): Shift {
  return shift === "off" ? "once" : shift === "once" ? "locked" : "off";
}

export type KeyPress =
  | { kind: "type"; text: string }
  | { kind: "delete" }
  | { kind: "left" }
  | { kind: "right" }
  | { kind: "shift" }
  | { kind: "page"; page: KeyboardPage }
  | { kind: "submit" };

export type Key = {
  /** Its place in the keyboard: it keeps it under shift. */
  id: string;
  /** What it is called aloud. */
  name: string;
  label: string;
  /** In key units; a full row is `ROW_UNITS`. */
  width: number;
  press: KeyPress;
  /** The pad's button that presses it from anywhere. */
  button?: string;
};

export const ROW_UNITS = 11.5;

/** Where the cursor is when the keyboard opens: the middle of the letters. */
export const FIRST_KEY = "g";

const SIGN_NAMES: Record<string, string> = {
  ":": "Colon",
  "/": "Slash",
  ".": "Full stop",
  "-": "Hyphen",
  _: "Underscore",
  "?": "Question mark",
  "=": "Equals",
  "&": "Ampersand",
  "%": "Percent",
  "@": "At",
  "#": "Hash",
  "+": "Plus",
  "~": "Tilde",
  "!": "Exclamation mark",
  ",": "Comma",
  ";": "Semicolon",
  "'": "Apostrophe",
  '"': "Quotation mark",
  "*": "Asterisk",
  $: "Dollar",
  "(": "Left parenthesis",
  ")": "Right parenthesis",
  "[": "Left square bracket",
  "]": "Right square bracket",
  "{": "Left brace",
  "}": "Right brace",
  "<": "Less than",
  ">": "Greater than",
  "\\": "Backslash",
  "|": "Vertical bar",
  "^": "Caret",
  "`": "Backtick",
};

function characters(chars: string, shift: boolean, width = 1): Key[] {
  return Array.from(chars, (char) => {
    const text = shift ? char.toLocaleUpperCase("pt") : char;
    return {
      id: char,
      name: SIGN_NAMES[char] ?? text,
      label: text,
      width,
      press: { kind: "type", text },
    };
  });
}

function command(
  id: string,
  name: string,
  press: KeyPress,
  width: number,
  button?: string,
  label = name,
): Key {
  return { id, name, label, width, press, button };
}

/**
 * The pad's own buttons while the keyboard is open, where a console has them:
 * the face buttons erase and space, Start submits, the bumpers move the caret
 * and the triggers are shift and the next page.
 */
const PAD_BUTTON_OF: Partial<Record<Intent, string>> = {
  volume_down: "X",
  volume_up: "Y",
  menu: "Start",
  caret_left: "LB",
  caret_right: "RB",
  previous_chapter: "LT",
  next_chapter: "RT",
};

const PAGE_NAMES: Record<KeyboardPage, string> = {
  letters: "Letters",
  signs: "Signs",
  accents: "Accents",
};

/** The other two pages, each keeping its own place, so the way back is where it was left. */
const PAGE_KEYS: Record<KeyboardPage, [KeyboardPage, KeyboardPage]> = {
  letters: ["accents", "signs"],
  signs: ["accents", "letters"],
  accents: ["letters", "signs"],
};

/** Where the right trigger goes from each page: round all three. */
const NEXT_PAGE: Record<KeyboardPage, KeyboardPage> = {
  letters: "signs",
  signs: "accents",
  accents: "letters",
};

const BOTTOM_ROW: Key[] = [
  command("caret-left", "Move left", { kind: "left" }, 1.5, "LB"),
  command("caret-right", "Move right", { kind: "right" }, 1.5, "RB"),
  command("space", "Space", { kind: "type", text: " " }, 6, "Y"),
  command("submit", "Submit", { kind: "submit" }, 2.5, "Start"),
];

export function keyboardRows(page: KeyboardPage, shift: Shift): Key[][] {
  const capitals = shift !== "off";
  const [first, second] = PAGE_KEYS[page];
  const to = (id: string, target: KeyboardPage) =>
    command(
      id,
      PAGE_NAMES[target],
      { kind: "page", page: target },
      1.5,
      target === NEXT_PAGE[page] ? "RT" : undefined,
    );
  const shiftKey = command(
    "shift",
    shift === "locked" ? "Caps lock" : "Shift",
    { kind: "shift" },
    1.5,
    "LT",
    shift === "locked" ? "Caps" : "Shift",
  );
  const rows: Record<KeyboardPage, () => [Key[], Key[], Key[]]> = {
    letters: () => [
      characters("qwertyuiop", capitals),
      characters("asdfghjklç", capitals),
      [shiftKey, ...characters("zxcvbnm.@-", capitals)],
    ],
    signs: () => [
      characters(":/.-_?=&%@", false),
      characters("#+~!,;'\"*$", false),
      characters("()[]{}<>\\|^`", false, ROW_UNITS / 12),
    ],
    accents: () => [
      characters("áàâãêéíóôõ", capitals),
      characters("úüçñ.,-@/:", capitals),
      [shiftKey, ...characters("_?!&'\"()+=", false)],
    ],
  };
  const [upper, middle, lower] = rows[page]();
  return [
    [...characters("1234567890", false), command("delete", "Backspace", { kind: "delete" }, 1.5, "X")],
    [...upper, to("page-a", first)],
    [...middle, to("page-b", second)],
    lower,
    BOTTOM_ROW,
  ];
}

/** The key a pad's button presses without walking to it. */
export function padKey(rows: readonly (readonly Key[])[], intent: Intent): Key | undefined {
  const button = PAD_BUTTON_OF[intent];
  return button ? rows.flat().find((key) => key.button === button) : undefined;
}

/** Whether holding a pad's button goes on pressing its key. */
export function padRepeats(intent: Intent, cursor: string): boolean {
  return intent === "activate"
    ? cursor === "delete"
    : ["up", "down", "left", "right", "volume_down", "caret_left", "caret_right"].includes(intent);
}

/**
 * Whether the keys may be coming from a TV remote, which is a keyboard with
 * arrows, OK and Back alone. An arrow that moves the focus says so; anything a
 * remote does not have says a real keyboard is in hand.
 */
export function fromRemote(before: boolean, key: string, typing: boolean): boolean {
  if (key === "Tab" || key === "Delete" || Array.from(key).length === 1) {
    return false;
  }
  if (key === "Backspace" && typing) {
    return false;
  }
  return before || isNavigationKey(key, typing);
}

/** OK, as a remote may name it. */
export function isConfirm(key: string): boolean {
  return key === "Enter" || key === "Accept" || key === "Select";
}

/** The key's middle, in units from the left of a centred row. */
function middles(row: readonly Key[]): number[] {
  let at = (ROW_UNITS - row.reduce((sum, key) => sum + key.width, 0)) / 2;
  return row.map((key) => {
    const middle = at + key.width / 2;
    at += key.width;
    return middle;
  });
}

/**
 * The key a direction leads to. A row's ends and the first and last rows are
 * walls; up and down take the key of the next row that is under this one.
 */
export function stepKey(
  rows: readonly (readonly Key[])[],
  id: string,
  direction: "up" | "down" | "left" | "right",
): string {
  const y = rows.findIndex((row) => row.some((key) => key.id === id));
  const row = rows[y];
  if (!row) {
    return FIRST_KEY;
  }
  const x = row.findIndex((key) => key.id === id);
  if (direction === "left" || direction === "right") {
    return row[x + (direction === "left" ? -1 : 1)]?.id ?? id;
  }
  const next = rows[y + (direction === "up" ? -1 : 1)];
  if (!next) {
    return id;
  }
  return nearest(next, middles(row)[x]!);
}

/** The key of a row under a point: the one that spans it, else the closest. */
function nearest(row: readonly Key[], at: number): string {
  const middle = middles(row);
  const distance = row.map((key, index) => {
    const away = Math.abs(middle[index]! - at);
    return away < key.width / 2 ? 0 : away;
  });
  return row[distance.indexOf(Math.min(...distance))]!.id;
}

/** Where the cursor stands once the page under it changed. */
export function samePlace(
  rows: readonly (readonly Key[])[],
  id: string,
  next: readonly (readonly Key[])[],
): string {
  const y = rows.findIndex((row) => row.some((key) => key.id === id));
  const row = rows[y];
  return row && next[y]
    ? nearest(next[y], middles(row)[row.findIndex((key) => key.id === id)]!)
    : FIRST_KEY;
}

/** A field's text and its selection; a caret is a selection of nothing. */
export type FieldText = { value: string; start: number; end: number };

export type TextPress = Extract<KeyPress, { kind: "type" | "delete" | "left" | "right" }>;

/** The length, in code units, of the character that ends or starts a string. */
const lastLength = (text: string) => Array.from(text).pop()?.length ?? 0;
const firstLength = (text: string) => Array.from(text)[0]?.length ?? 0;

/** What one key does to the field. `maxLength` below zero is no limit, as an input says it. */
export function editField(field: FieldText, press: TextPress, maxLength = -1): FieldText {
  const { value, start, end } = field;
  const caret = (next: string, at: number) => ({ value: next, start: at, end: at });
  switch (press.kind) {
    case "type": {
      const next = value.slice(0, start) + press.text + value.slice(end);
      return maxLength >= 0 && next.length > maxLength
        ? field
        : caret(next, start + press.text.length);
    }
    case "delete": {
      const from = start === end ? start - lastLength(value.slice(0, start)) : start;
      return caret(value.slice(0, from) + value.slice(end), from);
    }
    case "left":
      return caret(value, start === end ? start - lastLength(value.slice(0, start)) : start);
    case "right":
      return caret(value, start === end ? end + firstLength(value.slice(end)) : end);
  }
}

/** How far the screen must rise so the keyboard, whose top edge is given, clears the field. */
export function keyboardLift(fieldBottom: number, keyboardTop: number, gap: number): number {
  return Math.max(0, fieldBottom + gap - keyboardTop);
}

/**
 * Where a one-line field must be scrolled for its caret to show. `caret` is its
 * distance from the start of the content, padding included.
 */
export function caretScroll(caret: number, scroll: number, width: number, padding: number): number {
  return Math.max(caret - (width - padding), Math.min(scroll, caret - padding));
}
