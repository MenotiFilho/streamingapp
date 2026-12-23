import { describe, expect, test } from "vitest";

import {
  AXIS_THRESHOLD,
  KEY_INTENTS,
  PAD_AXES,
  PAD_BUTTONS,
  REPEATABLE,
  isTypingTarget,
  keyIntent,
  padIntents,
  playerKey,
  type Intent,
  type PadLike,
} from "./input";

const button = (pressed: boolean) => ({ pressed });

function pad(overrides: Partial<PadLike> = {}): PadLike {
  return {
    mapping: "standard",
    buttons: [],
    axes: [],
    ...overrides,
  };
}

describe("the keyboard's intent table", () => {
  test("maps the four arrows and Back", () => {
    expect(KEY_INTENTS).toMatchObject({
      ArrowUp: "up",
      ArrowDown: "down",
      ArrowLeft: "left",
      ArrowRight: "right",
      Escape: "back",
      Backspace: "back",
      GoBack: "back",
    });
  });

  test("keeps the keyboard column to navigation: no volume of its own", () => {
    expect(KEY_INTENTS).toEqual({
      ArrowUp: "up",
      ArrowDown: "down",
      ArrowLeft: "left",
      ArrowRight: "right",
      Escape: "back",
      Backspace: "back",
      GoBack: "back",
      BrowserBack: "back",
      Accept: "activate",
      Select: "activate",
      ContextMenu: "menu",
    });
  });

  test("leaves Enter and Space to the control's own activation", () => {
    expect(keyIntent("Enter", false)).toBeNull();
    expect(keyIntent(" ", false)).toBeNull();
  });

  test("leaves Left and Right to the caret inside a text field, but Up and Down still move out", () => {
    expect(keyIntent("ArrowLeft", true)).toBeNull();
    expect(keyIntent("ArrowRight", true)).toBeNull();
    expect(keyIntent("ArrowUp", true)).toBe("up");
    expect(keyIntent("ArrowDown", true)).toBe("down");
  });

  test("leaves Backspace to the text field, and takes it as Back outside one", () => {
    expect(keyIntent("Backspace", true)).toBeNull();
    expect(keyIntent("Backspace", false)).toBe("back");
  });

  test("Escape is Back wherever it is pressed", () => {
    expect(keyIntent("Escape", true)).toBe("back");
    expect(keyIntent("Escape", false)).toBe("back");
  });

  test("names a text entry by its element, not by any button or range", () => {
    const text = document.createElement("input");
    text.type = "text";
    const search = document.createElement("input");
    search.type = "search";
    const password = document.createElement("input");
    password.type = "password";
    const range = document.createElement("input");
    range.type = "range";
    const textarea = document.createElement("textarea");
    const select = document.createElement("select");

    expect(isTypingTarget(text)).toBe(true);
    expect(isTypingTarget(search)).toBe(true);
    expect(isTypingTarget(password)).toBe(true);
    expect(isTypingTarget(textarea)).toBe(true);
    expect(isTypingTarget(select)).toBe(false);
    expect(isTypingTarget(range)).toBe(false);
    expect(isTypingTarget(document.createElement("button"))).toBe(false);
    expect(isTypingTarget(null)).toBe(false);
  });
});

describe("the keys the player reads ahead of the table", () => {
  const press = (key: string, held: Partial<Record<"ctrlKey" | "altKey" | "metaKey", boolean>> = {}) => ({
    key,
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    ...held,
  });
  const playing = { typing: false, menuOpen: false, cardUp: false };

  test("Escape asks to leave full screen before it is Back", () => {
    expect(playerKey(press("Escape"), playing)).toBe("leave_fullscreen");
  });

  test("Escape stays the table's Back with a menu open or a card up", () => {
    expect(playerKey(press("Escape"), { ...playing, menuOpen: true })).toBeNull();
    expect(playerKey(press("Escape"), { ...playing, cardUp: true })).toBeNull();
  });

  test("Backspace and GoBack stay the table's Back", () => {
    expect(playerKey(press("Backspace"), playing)).toBeNull();
    expect(playerKey(press("GoBack"), playing)).toBeNull();
  });

  test("F toggles full screen, with a menu or a card up too", () => {
    expect(playerKey(press("f"), playing)).toBe("toggle_fullscreen");
    expect(playerKey(press("F"), playing)).toBe("toggle_fullscreen");
    expect(playerKey(press("f"), { typing: false, menuOpen: true, cardUp: true })).toBe(
      "toggle_fullscreen",
    );
  });

  test("F is ignored in a text field", () => {
    expect(playerKey(press("f"), { ...playing, typing: true })).toBeNull();
  });

  test("F with Ctrl, Alt or Meta is not the player's", () => {
    expect(playerKey(press("f", { ctrlKey: true }), playing)).toBeNull();
    expect(playerKey(press("f", { altKey: true }), playing)).toBeNull();
    expect(playerKey(press("f", { metaKey: true }), playing)).toBeNull();
  });
});

describe("the standard-mapping gamepad", () => {
  test("maps the D-pad, A, B, X, Y and Back", () => {
    expect(PAD_BUTTONS).toMatchObject({
      12: "up",
      13: "down",
      14: "left",
      15: "right",
      0: "activate",
      1: "back",
      2: "volume_down",
      3: "volume_up",
      8: "back",
    });
  });

  test("Start asks for the focused control's menu, once per press (#457)", () => {
    expect(PAD_BUTTONS[9]).toBe("menu");
    expect(REPEATABLE.has("menu")).toBe(false);
  });

  test("the Menu key and Shift+F10 ask for it too, except in a text field", () => {
    expect(keyIntent("ContextMenu", false)).toBe("menu");
    expect(keyIntent("F10", false, true)).toBe("menu");
    expect(keyIntent("F10", false)).toBeNull();
    expect(keyIntent("ContextMenu", true)).toBeNull();
    expect(keyIntent("F10", true, true)).toBeNull();
  });

  test("the bumpers move a text caret, and nothing else takes them (#509)", () => {
    expect(PAD_BUTTONS[4]).toBe("caret_left");
    expect(PAD_BUTTONS[5]).toBe("caret_right");
  });

  test("a TV remote's Back and OK are read under every name they come by", () => {
    for (const key of ["Escape", "GoBack", "BrowserBack"]) {
      expect(keyIntent(key, true)).toBe("back");
    }
    expect(keyIntent("Accept", false)).toBe("activate");
    expect(keyIntent("Select", false)).toBe("activate");
  });

  test("puts the previous and next chapter on the triggers, once per press", () => {
    expect(PAD_BUTTONS[6]).toBe("previous_chapter");
    expect(PAD_BUTTONS[7]).toBe("next_chapter");
    expect(REPEATABLE.has("previous_chapter")).toBe(false);
    expect(REPEATABLE.has("next_chapter")).toBe(false);
  });

  test("puts the volume on the right cluster's left and top faces, X and Y", () => {
    expect(PAD_BUTTONS[2]).toBe("volume_down");
    expect(PAD_BUTTONS[3]).toBe("volume_up");
  });

  test("repeats the directions and the volume steps while held", () => {
    expect([...REPEATABLE].sort()).toEqual([
      "down",
      "left",
      "right",
      "up",
      "volume_down",
      "volume_up",
    ]);
  });

  test("reads pressed buttons into intents, in index order", () => {
    const held = pad({
      buttons: [button(false), button(true), button(false), button(false), button(false), button(false), button(false), button(false), button(false), button(false), button(false), button(false), button(true)],
    });

    expect(padIntents(held)).toEqual<Intent[]>(["back", "up"]);
  });

  test("reads X and Y as the two volume steps", () => {
    const held = pad({
      buttons: [button(false), button(false), button(true), button(true)],
    });

    expect(padIntents(held)).toEqual<Intent[]>(["volume_down", "volume_up"]);
  });

  test("reads the left stick past the threshold in both directions", () => {
    expect(padIntents(pad({ axes: [-0.6, 0.75] }))).toEqual<Intent[]>(["left", "down"]);
    expect(padIntents(pad({ axes: [0.6, -0.75] }))).toEqual<Intent[]>(["right", "up"]);
  });

  test("ignores a stick resting at or inside the threshold", () => {
    expect(AXIS_THRESHOLD).toBe(0.5);
    expect(padIntents(pad({ axes: [AXIS_THRESHOLD, -AXIS_THRESHOLD] }))).toEqual<Intent[]>([]);
  });

  test("maps the axes by their standard indices", () => {
    expect(PAD_AXES).toMatchObject({
      0: { negative: "left", positive: "right" },
      1: { negative: "up", positive: "down" },
    });
  });

  test("ignores a pad that is not in the standard mapping", () => {
    const deviceSpecific = pad({ mapping: "", buttons: [button(true)], axes: [1, 1] });
    expect(padIntents(deviceSpecific)).toEqual<Intent[]>([]);
  });

  test("says nothing when there is no pad", () => {
    expect(padIntents(null)).toEqual<Intent[]>([]);
    expect(padIntents(undefined)).toEqual<Intent[]>([]);
  });
});
