import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import type { HostLink } from "../../core/link";
import { TMDB_KEY_FIELD_LABEL } from "../../core/tmdbGate";
import type { Action, Response, Snapshot } from "../../core/wire";
import { NOTHING } from "../../core/testing/snapshot";
import { DeviceContext } from "../device";
import { MarqueeEntry } from "../marquee/MarqueeEntry";

function fakeLink(held: Snapshot) {
  const dispatched: Action[] = [];
  const link: HostLink = {
    snapshot: () => Promise.resolve(held),
    dispatch: (action): Promise<Response> => {
      dispatched.push(action);
      return Promise.resolve({ snapshots: [], answer: null });
    },
    onSnapshot: () => () => {},
    onRevision: () => () => {},
    onStreams: () => () => {},
    state: () => ({ kind: "ready", device: { id: "win", name: "This window", pairedAt: 0, lastConnectedAt: null } }),
    onState: () => () => {},
    close: () => {},
  };
  return { link, dispatched };
}

const BUTTON = { a: 0, b: 1, x: 2, y: 3, lb: 4, rb: 5, lt: 6, rt: 7, start: 9, up: 12, down: 13, left: 14, right: 15 };
const buttons = Array.from({ length: 16 }, () => ({ pressed: false }));

const pause = (ms: number) => act(() => new Promise<void>((done) => setTimeout(done, ms)));

async function hold(button: keyof typeof BUTTON, ms: number) {
  buttons[BUTTON[button]]!.pressed = true;
  await pause(ms);
  buttons[BUTTON[button]]!.pressed = false;
  await pause(40);
}
const press = (button: keyof typeof BUTTON) => hold(button, 40);

const keyboard = () => screen.queryByRole("group", { name: "On-screen keyboard" });
const keyNamed = (name: string) => within(keyboard()!).getByRole("button", { name });
/** The key the pad is on. */
const cursor = () => keyboard()!.querySelector("[data-focused]")!.getAttribute("aria-label");

/** Walk the cursor to a key with the D-pad alone, from wherever it is. */
async function walkTo(name: string) {
  const place = () => {
    const rows = [...keyboard()!.querySelectorAll("[data-key-row]")].map((row) =>
      [...row.querySelectorAll("button")].map((key) => key.getAttribute("aria-label")),
    );
    const find = (label: string) => {
      const y = rows.findIndex((row) => row.includes(label));
      return { y, x: rows[y]!.indexOf(label), width: rows[y]!.length };
    };
    return { at: find(cursor()!), to: find(name) };
  };
  for (let step = 0; step < 30 && cursor() !== name; step += 1) {
    const { at, to } = place();
    if (at.y !== to.y) {
      await press(at.y < to.y ? "down" : "up");
    } else {
      await press(at.x < to.x ? "right" : "left");
    }
  }
  expect(cursor()).toBe(name);
}

async function type(...names: string[]) {
  for (const name of names) {
    await walkTo(name);
    await press("a");
  }
}

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
  Object.defineProperty(navigator, "getGamepads", {
    configurable: true,
    value: () => [{ connected: true, mapping: "standard", buttons, axes: [] }],
  });
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations ?? false;
  Reflect.deleteProperty(navigator, "getGamepads");
});
afterEach(() => {
  for (const button of buttons) {
    button.pressed = false;
  }
});

async function open(field: HTMLElement) {
  act(() => field.focus());
  await press("a");
  expect(keyboard()).toBeInTheDocument();
}

async function visit(destination: string, snapshot: Snapshot = NOTHING) {
  const host = fakeLink(snapshot);
  render(<MarqueeEntry client={host.link} />);
  await waitFor(() => expect(document.querySelector(`[data-destination="${destination}"]`)).not.toBeNull());
  fireEvent.click(document.querySelector(`[data-destination="${destination}"]`)!);
  return host;
}

/** Settings opens on Preferences; the fields are on Credentials. */
async function visitCredentials() {
  await visit("settings");
  fireEvent.click(await screen.findByRole("button", { name: "Credentials" }));
}

const WITHOUT_KEY: Snapshot = {
  ...NOTHING,
  protection: { ...NOTHING.protection, tmdbHeld: false },
};

/** The e-mail and password form is the sign-in's second choice. */
async function choosePassword() {
  fireEvent.click(await screen.findByRole("button", { name: "Use email and password" }));
}

/** Every text field of the window, and how a person gets to it. */
const FIELDS: [string, () => Promise<HTMLElement>][] = [
  [
    "the TMDB key gate",
    async () => {
      render(<MarqueeEntry client={fakeLink(WITHOUT_KEY).link} />);
      return screen.findByLabelText(TMDB_KEY_FIELD_LABEL);
    },
  ],
  [
    "Search",
    async () => {
      await visit("search");
      return screen.findByRole("searchbox");
    },
  ],
  [
    "the Addon address",
    async () => {
      await visit("addons");
      return screen.findByLabelText("Install an Addon");
    },
  ],
  [
    "the TMDB key in Settings",
    async () => {
      await visitCredentials();
      return screen.findByLabelText(TMDB_KEY_FIELD_LABEL);
    },
  ],
  [
    "the Stremio email in Settings",
    async () => {
      await visitCredentials();
      await choosePassword();
      return screen.findByLabelText("Stremio email");
    },
  ],
  [
    "the Stremio password in Settings",
    async () => {
      await visitCredentials();
      await choosePassword();
      return screen.findByLabelText("Stremio password");
    },
  ],
  [
    "the Stremio email in the Library",
    async () => {
      await visit("library");
      await choosePassword();
      return screen.findByLabelText("Stremio email");
    },
  ],
  [
    "the Stremio password in the Library",
    async () => {
      await visit("library");
      await choosePassword();
      return screen.findByLabelText("Stremio password");
    },
  ],
];

describe.each(FIELDS)("the on-screen keyboard on %s", (_, reach) => {
  test("opens on the pad's A, types at the caret, and B closes it back onto the field", async () => {
    const field = (await reach()) as HTMLInputElement;
    await open(field);
    expect(cursor()).toBe("g");

    await press("a");
    await type("h");
    expect(field.value).toBe("gh");

    await type("Move left");
    await walkTo("j");
    await press("a");
    expect(field.value).toBe("gjh");
    expect(field.selectionStart).toBe(2);
    expect(field).toHaveFocus();

    await press("b");
    expect(keyboard()).not.toBeInTheDocument();
    expect(field).toHaveFocus();
    expect(field.value).toBe("gjh");
  });

  test("does not open for a click or a real keyboard", async () => {
    const field = await reach();
    fireEvent.pointerDown(field);
    act(() => field.focus());
    fireEvent.click(field);
    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.keyDown(field, { key: " " });
    fireEvent.keyDown(field, { key: "a" });
    await pause(40);
    expect(keyboard()).not.toBeInTheDocument();
  });
});

describe("the open keyboard", () => {
  async function searching() {
    const host = await visit("search");
    const field = (await screen.findByRole("searchbox")) as HTMLInputElement;
    await open(field);
    return { host, field };
  }

  test("never draws a password, and leaves the field a password field", async () => {
    await visit("library");
    await choosePassword();
    const field = (await screen.findByLabelText("Stremio password")) as HTMLInputElement;
    await open(field);
    fireEvent.change(field, { target: { value: "zebra-" } });
    await type("q", "7", "Signs", "At", "Accents", "ã");
    expect(field.value).toBe("zebra-q7@ã");
    expect(field.type).toBe("password");
    expect(keyboard()!.outerHTML).not.toMatch(/zebra|q7@/);
    expect(document.body.textContent).not.toContain("zebra");
  }, 15_000);

  test("shift is for one letter, and a second press locks it", async () => {
    const { field } = await searching();
    expect(keyNamed("Shift")).toHaveAttribute("aria-pressed", "false");
    await press("lt");
    expect(keyNamed("Shift")).toHaveAttribute("aria-pressed", "true");
    await press("a");
    await press("a");
    expect(field.value).toBe("Gg");

    await press("lt");
    await press("lt");
    expect(keyNamed("Caps lock")).toHaveAttribute("aria-pressed", "true");
    await press("a");
    await press("a");
    await press("lt");
    await press("a");
    expect(field.value).toBe("GgGGg");
  });

  test("a name is typed, corrected and submitted from the pad's buttons, the cursor in place", async () => {
    const { host, field } = await searching();
    await press("a");
    await press("y");
    await press("a");
    expect(field.value).toBe("g g");
    await press("x");
    await press("x");
    expect(field.value).toBe("g");
    await press("right");
    await press("a");
    await press("lb");
    await press("lb");
    expect(field.selectionStart).toBe(0);
    await press("rb");
    await press("a");
    expect(field.value).toBe("ghh");
    expect(cursor()).toBe("h");
    await press("start");
    expect(keyboard()).not.toBeInTheDocument();
    await waitFor(() =>
      expect(host.dispatched).toContainEqual(expect.objectContaining({ type: "search_catalogs" })),
    );
  });

  test("a held X goes on erasing and a held Y is one space", async () => {
    const { field } = await searching();
    fireEvent.change(field, { target: { value: "abcdefgh" } });
    await hold("x", 700);
    expect(field.value.length).toBeLessThan(6);
    const left = field.value;
    await hold("y", 700);
    expect(field.value).toBe(`${left} `);
  });

  test("the right trigger changes the page under the cursor", async () => {
    const { field } = await searching();
    await press("rt");
    await press("a");
    await press("rt");
    await press("rt");
    expect(cursor()).toBe("g");
    await press("a");
    expect(field.value).toMatch(/^[^a-z]g$/);
  });

  test("tells the field which key the pad is on", async () => {
    const { field } = await searching();
    expect(field.getAttribute("aria-activedescendant")).toBe(keyNamed("g").id);
    await press("right");
    expect(field.getAttribute("aria-activedescendant")).toBe(keyNamed("h").id);
    await press("b");
    expect(field).not.toHaveAttribute("aria-activedescendant");
  });

  test("keeps the focus on the field, and down on the last row stays put", async () => {
    const { field } = await searching();
    for (let step = 0; step < 6; step += 1) {
      await press("down");
    }
    expect(cursor()).toBe("Space");
    expect(field).toHaveFocus();
    fireEvent.keyDown(field, { key: "ArrowDown" });
    fireEvent.keyDown(field, { key: "ArrowUp" });
    expect(field).toHaveFocus();
  });

  test("repeats a held Backspace and a held direction, and no letter", async () => {
    const { field } = await searching();
    await hold("a", 700);
    expect(field.value).toBe("g");
    fireEvent.change(field, { target: { value: "abcdefgh" } });
    await walkTo("Backspace");
    await hold("a", 700);
    expect(field.value.length).toBeLessThan(7);
    await walkTo("Submit");
    await hold("left", 900);
    // One step from Submit is Space; held, it goes on.
    expect(cursor()).toBe("Move left");
  });

  test("leaves a real keyboard typing into the field, and stays open", async () => {
    const { field } = await searching();
    fireEvent.keyDown(field, { key: "x" });
    fireEvent.change(field, { target: { value: "xy" } });
    fireEvent.keyDown(field, { key: "Backspace" });
    expect(keyboard()).toBeInTheDocument();
    await press("a");
    expect(field.value).toBe("xyg");
  });

  test("Escape on a real keyboard closes it", async () => {
    const { field } = await searching();
    fireEvent.keyDown(field, { key: "Escape" });
    await pause(20);
    expect(keyboard()).not.toBeInTheDocument();
    expect(field).toHaveFocus();
  });

  test("closes when the person moves on with the mouse", async () => {
    const { field } = await searching();
    // A press on the field places the caret; a press anywhere else moves on.
    fireEvent.pointerDown(field);
    expect(keyboard()).toBeInTheDocument();
    fireEvent.pointerDown(document.body);
    await pause(20);
    expect(keyboard()).not.toBeInTheDocument();
  });

  test("Submit on Search asks at once, and closes", async () => {
    const { host, field } = await searching();
    await type("u", "Submit");
    expect(keyboard()).not.toBeInTheDocument();
    expect(field).toHaveFocus();
    await waitFor(() =>
      expect(host.dispatched).toContainEqual(expect.objectContaining({ type: "search_catalogs" })),
    );
  });

  test("Submit sends the field's form, with what was typed", async () => {
    const host = await visit("library");
    await choosePassword();
    await open(await screen.findByLabelText("Stremio email"));
    await type("a", "At", "b", "Submit");
    expect(host.dispatched).toContainEqual({
      type: "sign_in_stremio",
      email: "a@b",
      password: "",
    });
  });
});

describe("the keyboard from a TV remote, which is arrows, OK and Back", () => {
  const key = (name: string, repeat = false) =>
    fireEvent.keyDown(document.activeElement!, { key: name, repeat });

  async function reached() {
    const host = await visit("search");
    const field = (await screen.findByRole("searchbox")) as HTMLInputElement;
    key("ArrowUp");
    act(() => field.focus());
    return { host, field };
  }

  test("OK on a field the arrows reached opens it, and arrows and OK type", async () => {
    const { field } = await reached();
    key("Enter");
    expect(keyboard()).toBeInTheDocument();
    key("Enter");
    key("ArrowRight");
    key("Enter");
    expect(field.value).toBe("gh");
    expect(field).toHaveFocus();
    key("GoBack");
    expect(keyboard()).not.toBeInTheDocument();
    expect(field.value).toBe("gh");
  });

  test("erases, spaces and submits with those keys alone", async () => {
    const { host, field } = await reached();
    const go = (name: string) => {
      for (let step = 0; step < 30 && cursor() !== name; step += 1) {
        const rows = [...keyboard()!.querySelectorAll("[data-key-row]")].map((row) =>
          [...row.querySelectorAll("button")].map((each) => each.getAttribute("aria-label")),
        );
        const y = rows.findIndex((row) => row.includes(cursor()));
        const to = rows.findIndex((row) => row.includes(name));
        if (y !== to) {
          key(y < to ? "ArrowDown" : "ArrowUp");
        } else {
          key(rows[y]!.indexOf(cursor()) < rows[y]!.indexOf(name) ? "ArrowRight" : "ArrowLeft");
        }
      }
      expect(cursor()).toBe(name);
      key("Enter");
    };
    key("Enter");
    go("u");
    go("p");
    go("Space");
    go("Backspace");
    go("Backspace");
    expect(field.value).toBe("u");
    go("Submit");
    expect(keyboard()).not.toBeInTheDocument();
    await waitFor(() =>
      expect(host.dispatched).toContainEqual(expect.objectContaining({ type: "search_catalogs" })),
    );
  });

  test("a held OK goes on erasing, and types a letter once", async () => {
    const { field } = await reached();
    key("Enter");
    key("Enter");
    await pause(450);
    key("Enter", true);
    expect(field.value).toBe("g");
    fireEvent.change(field, { target: { value: "abcdef" } });
    await walkTo("Backspace");
    key("Enter");
    await pause(450);
    key("Enter", true);
    expect(field.value).toBe("abcd");
  });

  test("names no pad's button, and names them when the pad opened it", async () => {
    const { field } = await reached();
    key("Enter");
    expect(within(keyboard()!).queryByText("Start")).toBeNull();
    key("Escape");
    await open(field);
    expect(within(keyboard()!).getByText("Start")).toBeInTheDocument();
  });

  test("a real keyboard gets out of its way: a letter closes it, and Enter is the field's", async () => {
    const { field } = await reached();
    key("Enter");
    key("b");
    expect(keyboard()).not.toBeInTheDocument();
    fireEvent.change(field, { target: { value: "b" } });
    // Not taken: the browser goes on to submit the field with it.
    expect(key("Enter")).toBe(true);
    expect(keyboard()).not.toBeInTheDocument();
  });
});

test("on a device with its own keyboard, the pad's A asks for that one", async () => {
  const systemKeyboard = vi.fn();
  render(
    <DeviceContext value={{ windowed: false, leave: null, systemKeyboard }}>
      <MarqueeEntry client={fakeLink(WITHOUT_KEY).link} dataFiles={null} />
    </DeviceContext>,
  );
  const field = await screen.findByLabelText(TMDB_KEY_FIELD_LABEL);
  act(() => field.focus());
  await press("a");

  expect(systemKeyboard).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("group", { name: "On-screen keyboard" })).toBeNull();
});
