/**
 * The on-screen keyboard's rules (#440): which keys each page holds, which key
 * a direction leads to, and what a key does to a field's text and caret. The
 * window draws them; nothing here knows about a page or a pad.
 */

export type KeyboardPage = "letters" | "signs" | "accents";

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
};

export const ROW_UNITS = 10;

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

function command(id: string, name: string, press: KeyPress, width: number, label = name): Key {
  return { id, name, label, width, press };
}

const PAGE_NAMES: Record<KeyboardPage, string> = {
  letters: "Letters",
  signs: "Signs",
  accents: "Accents",
};

/** The other two pages, each keeping its own place, so the way back is where it was left. */
const PAGE_KEYS: Record<KeyboardPage, [KeyboardPage, KeyboardPage]> = {
  letters: ["signs", "accents"],
  signs: ["letters", "accents"],
  accents: ["signs", "letters"],
};

function bottomRow(page: KeyboardPage): Key[] {
  const [first, second] = PAGE_KEYS[page];
  const to = (id: string, target: KeyboardPage) =>
    command(id, PAGE_NAMES[target], { kind: "page", page: target }, 1.5);
  return [
    to("page-a", first),
    to("page-b", second),
    command("caret-left", "Move left", { kind: "left" }, 1, ""),
    command("space", "Space", { kind: "type", text: " " }, 2),
    command("caret-right", "Move right", { kind: "right" }, 1, ""),
    command("delete", "Delete", { kind: "delete" }, 1.5),
    command("submit", "Submit", { kind: "submit" }, 1.5),
  ];
}

export function keyboardRows(page: KeyboardPage, shift: boolean): Key[][] {
  const shiftKey = command("shift", "Shift", { kind: "shift" }, 1);
  const digits = characters("1234567890", false);
  const rows: Record<KeyboardPage, () => Key[][]> = {
    letters: () => [
      digits,
      characters("qwertyuiop", shift),
      characters("asdfghjklç", shift),
      [shiftKey, ...characters("zxcvbnm.@", shift)],
    ],
    signs: () => [
      digits,
      characters(":/.-_?=&%@", false),
      characters("#+~!,;'\"*$", false),
      characters("()[]{}<>\\|^`", false, ROW_UNITS / 12),
    ],
    accents: () => [
      digits,
      characters("áàâãéêíóôõ", shift),
      characters("úüç", shift),
      [shiftKey, ...characters(".,-@", false)],
    ],
  };
  return [...rows[page](), bottomRow(page)];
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
 * walls; up and down take the nearest key of the next row.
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
  const from = middles(row)[x]!;
  const distance = middles(next).map((middle) => Math.abs(middle - from));
  return next[distance.indexOf(Math.min(...distance))]!.id;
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
