import { describe, expect, test } from "vitest";

import {
  caretScroll,
  editField,
  FIRST_KEY,
  fromRemote,
  keyboardLift,
  keyboardRows,
  nextShift,
  padKey,
  samePlace,
  stepKey,
  type Key,
  type KeyboardPage,
  type Shift,
} from "./onScreenKeyboard";

const PAGES: KeyboardPage[] = ["letters", "signs", "accents"];
const keys = (page: KeyboardPage, shift: Shift = "off") => keyboardRows(page, shift).flat();
const typed = (page: KeyboardPage, shift: Shift = "off") =>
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
    expect(typed("letters", "once")).toEqual(expect.arrayContaining(["G", "Ç"]));
    expect(typed("accents", "locked")).toContain("Ã");
    expect(keys("letters", "once").map((key) => key.id)).toEqual(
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
  const rows = keyboardRows("letters", "off");

  test("opens on a letter in the middle", () => {
    expect(["g", "h"]).toContain(FIRST_KEY);
  });

  test("left and right walk the row and stop at its ends", () => {
    expect(stepKey(rows, "g", "right")).toBe("h");
    expect(stepKey(rows, "g", "left")).toBe("f");
    expect(stepKey(rows, "q", "left")).toBe("q");
    expect(stepKey(rows, "delete", "right")).toBe("delete");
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
      const layout = keyboardRows(page, "off");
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

describe("the pad's buttons while the keyboard is open", () => {
  const pressed = (page: KeyboardPage, intent: Parameters<typeof padKey>[1]) =>
    padKey(keyboardRows(page, "off"), intent)?.press;

  test("X erases, Y is a space, Start submits and the bumpers move the caret, on every page", () => {
    for (const page of PAGES) {
      expect(pressed(page, "volume_down")).toEqual({ kind: "delete" });
      expect(pressed(page, "volume_up")).toEqual({ kind: "type", text: " " });
      expect(pressed(page, "menu")).toEqual({ kind: "submit" });
      expect(pressed(page, "caret_left")).toEqual({ kind: "left" });
      expect(pressed(page, "caret_right")).toEqual({ kind: "right" });
    }
  });

  test("the left trigger is shift where the page has capitals", () => {
    expect(pressed("letters", "previous_chapter")).toEqual({ kind: "shift" });
    expect(pressed("accents", "previous_chapter")).toEqual({ kind: "shift" });
    expect(pressed("signs", "previous_chapter")).toBeUndefined();
  });

  test("the right trigger goes round the three pages", () => {
    const seen: KeyboardPage[] = ["letters"];
    for (let turn = 0; turn < 3; turn += 1) {
      const press = pressed(seen.at(-1)!, "next_chapter");
      seen.push(press?.kind === "page" ? press.page : "letters");
    }
    expect(seen).toEqual(["letters", "signs", "accents", "letters"]);
  });

  test("a direction, A and B are no key's button", () => {
    for (const intent of ["up", "left", "activate", "back"] as const) {
      expect(pressed("letters", intent)).toBeUndefined();
    }
  });

  test("a new page keeps the cursor where it was", () => {
    const letters = keyboardRows("letters", "off");
    const signs = keyboardRows("signs", "off");
    const there = samePlace(letters, "g", signs);
    expect(signs[2]!.map((key) => key.id)).toContain(there);
    expect(samePlace(signs, there, letters)).toBe("g");
    expect(samePlace(letters, "delete", signs)).toBe("delete");
  });
});

describe("telling a TV remote from a keyboard", () => {
  /** What the keys pressed so far say, the focus being in a text field or not. */
  const after = (...pressed: [string, boolean][]) =>
    pressed.reduce((before, [key, typing]) => fromRemote(before, key, typing), false);

  test("arrows that move the focus may be a remote's, and OK does not change that", () => {
    expect(after(["ArrowRight", false])).toBe(true);
    expect(after(["ArrowDown", false], ["Enter", true])).toBe(true);
    expect(after(["Enter", false])).toBe(false);
  });

  test("a letter, a space, Tab or erasing in a field is a real keyboard's", () => {
    for (const key of ["b", " ", "Tab", "Backspace", "Delete"]) {
      expect(after(["ArrowDown", false], [key, true])).toBe(false);
    }
  });

  test("moving the caret in what was typed is still a keyboard's", () => {
    expect(after(["ArrowDown", false], ["b", true], ["ArrowLeft", true])).toBe(false);
  });
});

describe("shift", () => {
  test("is for one letter, then locked, then off", () => {
    expect(nextShift("off")).toBe("once");
    expect(nextShift("once")).toBe("locked");
    expect(nextShift("locked")).toBe("off");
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
