import { describe, expect, test } from "vitest";

import {
  caretScroll,
  editField,
  FIRST_KEY,
  keyboardLift,
  keyboardRows,
  stepKey,
  type Key,
  type KeyboardPage,
} from "./onScreenKeyboard";

const PAGES: KeyboardPage[] = ["letters", "signs", "accents"];
const keys = (page: KeyboardPage, shift = false) => keyboardRows(page, shift).flat();
const typed = (page: KeyboardPage, shift = false) =>
  keys(page, shift).flatMap((key) => (key.press.kind === "type" ? [key.press.text] : []));

describe("the on-screen keyboard's keys", () => {
  test("hold letters, digits, ç, space and every sign an address needs", () => {
    for (const letter of "abcdefghijklmnopqrstuvwxyzç0123456789") {
      expect(typed("letters")).toContain(letter);
    }
    expect(typed("letters")).toContain(" ");
    for (const sign of ":/.-_?=&%@#+~") {
      expect(typed("signs")).toContain(sign);
    }
    for (const accented of "áàâãéêíóôõúüç") {
      expect(typed("accents")).toContain(accented);
    }
  });

  test("shift gives the capitals, accented ones too, under the same key ids", () => {
    expect(typed("letters", true)).toEqual(expect.arrayContaining(["G", "Ç"]));
    expect(typed("accents", true)).toContain("Ã");
    expect(keys("letters", true).map((key) => key.id)).toEqual(
      keys("letters").map((key) => key.id),
    );
  });

  test("every page has a name for every key, once, with delete, caret and submit", () => {
    for (const page of PAGES) {
      const ids = keys(page).map((key) => key.id);
      expect(new Set(ids).size).toBe(ids.length);
      expect(ids).toEqual(
        expect.arrayContaining(["delete", "caret-left", "caret-right", "space", "submit"]),
      );
      for (const key of keys(page)) {
        expect(key.name.trim()).not.toBe("");
      }
    }
  });
});

describe("walking the keyboard", () => {
  const rows = keyboardRows("letters", false);

  test("opens on a letter in the middle", () => {
    expect(["g", "h"]).toContain(FIRST_KEY);
  });

  test("left and right walk the row and stop at its ends", () => {
    expect(stepKey(rows, "g", "right")).toBe("h");
    expect(stepKey(rows, "g", "left")).toBe("f");
    expect(stepKey(rows, "q", "left")).toBe("q");
    expect(stepKey(rows, "p", "right")).toBe("p");
  });

  test("up and down take the key nearest above or below, and stay on the first and last rows", () => {
    expect(stepKey(rows, "g", "up")).toBe("t");
    expect(stepKey(rows, "1", "up")).toBe("1");
    expect(stepKey(rows, "v", "down")).toBe("space");
    expect(stepKey(rows, "space", "down")).toBe("space");
    expect(stepKey(rows, "submit", "down")).toBe("submit");
  });

  test("a key that is not there is left for the first one", () => {
    expect(stepKey(rows, "á", "up")).toBe(FIRST_KEY);
  });

  test("every key of every page is reachable from the key it opens on", () => {
    for (const page of PAGES) {
      const layout = keyboardRows(page, false);
      // A page opens on the page key that chose it, or on the first key.
      for (const start of ["page-a", "page-b"]) {
        const seen = new Set([start]);
        const queue = [start];
        while (queue.length > 0) {
          const at = queue.shift()!;
          for (const direction of ["up", "down", "left", "right"] as const) {
            const next = stepKey(layout, at, direction);
            if (!seen.has(next)) {
              seen.add(next);
              queue.push(next);
            }
          }
        }
        expect([...seen].sort()).toEqual(layout.flat().map((key: Key) => key.id).sort());
      }
    }
  });
});

describe("what a key does to the field", () => {
  const at = (value: string, start = value.length, end = start) => ({ value, start, end });

  test("types at the caret and moves past what it typed", () => {
    expect(editField(at("ac", 1), { kind: "type", text: "b" })).toEqual(at("abc", 2));
  });

  test("typing replaces a selection", () => {
    expect(editField(at("abcd", 1, 3), { kind: "type", text: "x" })).toEqual(at("axd", 2));
  });

  test("types nothing past the field's maximum length", () => {
    expect(editField(at("ab"), { kind: "type", text: "c" }, 2)).toEqual(at("ab"));
    expect(editField(at("ab", 0, 2), { kind: "type", text: "c" }, 2)).toEqual(at("c"));
  });

  test("delete takes the character before the caret, or the selection", () => {
    expect(editField(at("abc", 2), { kind: "delete" })).toEqual(at("ac", 1));
    expect(editField(at("abc", 0), { kind: "delete" })).toEqual(at("abc", 0));
    expect(editField(at("abcd", 1, 3), { kind: "delete" })).toEqual(at("ad", 1));
    expect(editField(at("a🎬"), { kind: "delete" })).toEqual(at("a"));
  });

  test("the caret keys move one character, or to an end of the selection", () => {
    expect(editField(at("abc", 2), { kind: "left" })).toEqual(at("abc", 1));
    expect(editField(at("abc", 0), { kind: "left" })).toEqual(at("abc", 0));
    expect(editField(at("abc", 3), { kind: "right" })).toEqual(at("abc", 3));
    expect(editField(at("abc", 1, 3), { kind: "left" })).toEqual(at("abc", 1));
    expect(editField(at("abc", 1, 3), { kind: "right" })).toEqual(at("abc", 3));
    expect(editField(at("🎬a", 0), { kind: "right" })).toEqual(at("🎬a", 2));
  });
});

describe("making room for the field", () => {
  test("lifts the screen only as far as the keyboard would cover the field", () => {
    expect(keyboardLift(200, 600, 20)).toBe(0);
    expect(keyboardLift(580, 600, 20)).toBe(0);
    expect(keyboardLift(700, 600, 20)).toBe(120);
  });
});

describe("keeping the caret in sight", () => {
  // A field 500 wide with 20 of padding on each side shows text from 20 to 480.
  test("scrolls a long value only as far as the caret needs", () => {
    expect(caretScroll(100, 0, 500, 20)).toBe(0);
    expect(caretScroll(700, 0, 500, 20)).toBe(220);
    expect(caretScroll(300, 220, 500, 20)).toBe(220);
    expect(caretScroll(100, 220, 500, 20)).toBe(80);
  });
});
