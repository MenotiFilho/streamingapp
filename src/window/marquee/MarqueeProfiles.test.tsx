import { ADDONS_RESTRICTED } from "../../core/profileGate";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test } from "vitest";

import { explain, type ActionError } from "../../core/errors";
import type { HostLink } from "../../core/link";
import { NOTHING } from "../../core/testing/snapshot";
import type { Action, Profile, Response, Snapshot } from "../../core/wire";
import { MarqueeEntry } from "./MarqueeEntry";

const ANA: Profile = { id: "a", name: "Ana", hasPin: false, canManageAddons: true };
const BETO: Profile = { id: "b", name: "Beto", hasPin: true, canManageAddons: true };
const MAIN: Profile = { id: "m", name: "", hasPin: false, canManageAddons: true };

const signedIn = (over: Partial<Snapshot> = {}): Snapshot => ({
  ...NOTHING,
  protection: { ...NOTHING.protection, stremioHeld: true },
  profiles: [MAIN, ANA, BETO],
  openProfile: null,
  ...over,
});

type Answer = (action: Action) => Promise<Response>;

function fakeHost(initial: Snapshot) {
  let held = initial;
  const listeners = new Set<(snapshot: Snapshot) => void>();
  const sent: Action[] = [];
  let answer: Answer = async () => ({ snapshots: [], answer: null });
  const publish = (over: Partial<Snapshot>) => {
    held = { ...held, ...over, revision: held.revision + 1 };
    act(() => listeners.forEach((listener) => listener(held)));
  };
  const link: HostLink = {
    snapshot: async () => held,
    dispatch: (action) => {
      sent.push(action);
      return answer(action);
    },
    onSnapshot: (handler) => {
      listeners.add(handler);
      return () => listeners.delete(handler);
    },
    onRevision: () => () => {},
    onStreams: () => () => {},
    state: () => ({ kind: "ready", device: null }),
    onState: () => () => {},
    close: () => {},
  };
  return {
    link,
    publish,
    /** The choices sent, which is all the screen may send but `profiles_opened`. */
    choices: () => sent.filter((action) => action.type === "choose_profile"),
    sent,
    answers: (next: Answer) => {
      answer = next;
    },
    refuses: (error: ActionError) => {
      answer = async (action) => {
        if (action.type === "choose_profile") {
          throw error;
        }
        return { snapshots: [], answer: null };
      };
    },
    /** Hold every choice until the returned function answers it. */
    waits: () => {
      let settle: () => void = () => {};
      answer = (action) =>
        action.type === "choose_profile"
          ? new Promise((resolve) => {
              settle = () => resolve({ snapshots: [], answer: null });
            })
          : Promise.resolve({ snapshots: [], answer: null });
      return () => act(async () => settle());
    },
  };
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const tile = async (name: string) => screen.findByRole("button", { name: new RegExp(`^${name}`) });
const chooser = () => screen.queryByTestId("profiles");
const press = (name: string | RegExp) => fireEvent.click(button(name));
const key = (name: string) => fireEvent.keyDown(document.activeElement ?? document.body, { key: name });
/** Whether a repeat of a held key is let through to press the control again. */
const heldPresses = (control: HTMLElement) =>
  ["Enter", " "].map((name) => fireEvent.keyDown(control, { key: name, repeat: true }));

let skip: boolean | undefined;
beforeAll(() => {
  skip = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = skip;
});
afterEach(cleanup);

const open = (snapshot: Snapshot) => {
  const host = fakeHost(snapshot);
  render(<MarqueeEntry client={host.link} />);
  return host;
};

describe("Who's watching?", () => {
  test("comes after the TMDB key gate, and reads the list", async () => {
    const host = open(
      signedIn({ protection: { ...signedIn().protection, tmdbHeld: false } }),
    );
    expect(await screen.findByTestId("tmdb-key-gate")).toBeInTheDocument();
    expect(chooser()).not.toBeInTheDocument();

    host.publish({ protection: signedIn().protection });

    expect(chooser()).toBeInTheDocument();
    expect(host.sent).toContainEqual({ type: "profiles_opened" });
    expect(screen.queryByTestId("shell-frame")).not.toBeInTheDocument();
  });

  test.each([
    ["one profile", signedIn({ profiles: [ANA], openProfile: "a" })],
    ["one open", signedIn({ openProfile: "a" })],
    ["signed out", { ...signedIn(), protection: NOTHING.protection }],
  ])("is not asked with %s", async (_, snapshot) => {
    const host = open(snapshot);
    expect(await screen.findByTestId("shell-frame")).toBeInTheDocument();
    expect(chooser()).not.toBeInTheDocument();
    expect(host.sent).not.toContainEqual({ type: "profiles_opened" });
  });

  test("starts on the first profile and sends one choice for a double press", async () => {
    const host = open(signedIn());
    const answer = host.waits();
    expect(await tile("Main profile")).toHaveFocus();

    press(/^Ana/);
    press(/^Ana/);
    press(/^Main profile/);
    fireEvent.keyDown(document, { key: "Escape" });

    expect(host.choices()).toEqual([{ type: "choose_profile", profile: "a" }]);
    expect(button(/^Ana/)).toHaveAttribute("aria-busy", "true");
    expect(chooser()).toBeInTheDocument();
    await answer();

    host.publish({ openProfile: "a" });
    expect(chooser()).not.toBeInTheDocument();
    expect(await screen.findByTestId("shell-frame")).toBeInTheDocument();
  });

  test("takes a held OK on a tile as one press", async () => {
    open(signedIn());
    const ana = await tile("Ana");
    expect(heldPresses(ana)).toEqual([false, false]);
    expect(fireEvent.keyDown(ana, { key: "Enter" })).toBe(true);
  });

  test.each<ActionError>([
    { kind: "unknown_profile" },
    { kind: "profile_needs_internet" },
    { kind: "profile_not_entered" },
    { kind: "switch_while_playing" },
    { kind: "store", detail: "no room" },
  ])("says why a choice was refused: %o", async (error) => {
    const host = open(signedIn());
    host.refuses(error);
    const ana = await tile("Ana");
    // As a press does: the pad presses what has focus, the mouse focuses it.
    ana.focus();
    fireEvent.click(ana);
    expect(await screen.findByRole("alert")).toHaveTextContent(explain(error));
    expect(button(/^Ana/)).toHaveFocus();
  });

  test.each<ActionError>([{ kind: "profile_changed" }, { kind: "profile_check_running" }])(
    "says nothing of %o",
    async (error) => {
      const host = open(signedIn());
      host.refuses(error);
      await act(async () => fireEvent.click(await tile("Ana")));
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    },
  );

  test("forgets the refusal once signed in again", async () => {
    const host = open(signedIn({ signInAgainToSwitch: true }));
    host.refuses({ kind: "sign_in_again_to_switch" });
    await act(async () => fireEvent.click(await tile("Ana")));
    expect(screen.getByRole("alert")).toBeInTheDocument();

    host.publish({ signInAgainToSwitch: false });

    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Sign in again" })).not.toBeInTheDocument();
  });

  test("offers to sign in again where the Host holds no key for switching", async () => {
    const host = open(signedIn({ signInAgainToSwitch: true }));
    await tile("Ana");
    press("Sign in again");
    expect(await screen.findByRole("button", { name: "Sign in with a code" })).toHaveFocus();

    fireEvent.keyDown(document, { key: "Escape" });
    expect(await tile("Main profile")).toBeInTheDocument();

    host.publish({ signInAgainToSwitch: false });
    expect(screen.queryByRole("button", { name: "Sign in again" })).not.toBeInTheDocument();
  });
});

describe("the PIN", () => {
  const atPin = async () => {
    const host = open(signedIn());
    fireEvent.click(await tile("Beto"));
    await waitFor(() => expect(button("1")).toHaveFocus());
    return host;
  };

  test("is entered with the keypad, never drawn, and sent once", async () => {
    const host = await atPin();
    const answer = host.waits();
    for (const digit of "4821") {
      press(digit);
    }
    expect(screen.getByTestId("pin-entry").textContent).not.toContain("4821");
    press("Unlock");
    press("Unlock");
    press("5");
    fireEvent.keyDown(document, { key: "Escape" });

    expect(host.choices()).toEqual([{ type: "choose_profile", profile: "b", pin: "4821" }]);
    expect(screen.getByTestId("pin-entry")).toBeInTheDocument();
    await answer();
  });

  test("is typed on a keyboard, where Backspace erases and Unlock takes the focus", async () => {
    const host = await atPin();
    key("7");
    key("7");
    key("Backspace");
    key("9");
    expect(button("Unlock")).toHaveFocus();
    await act(async () => press("Unlock"));
    expect(host.choices()).toEqual([{ type: "choose_profile", profile: "b", pin: "79" }]);
  });

  test("an empty one is not sent", async () => {
    const host = await atPin();
    press("Unlock");
    expect(host.choices()).toEqual([]);
  });

  test("refused, it is cleared, focus goes back and nothing is sent again", async () => {
    const host = await atPin();
    host.refuses({ kind: "pin_not_accepted" });
    press("1");
    press("Unlock");

    expect(await screen.findByRole("alert")).toHaveTextContent(explain({ kind: "pin_not_accepted" }));
    expect(button("1")).toHaveFocus();
    press("Unlock");
    expect(host.choices()).toHaveLength(1);
    press("2");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  test("Back returns to the profile it was asked for", async () => {
    await atPin();
    key("Backspace");
    await waitFor(() => expect(button(/^Beto/)).toHaveFocus());
    expect(screen.queryByTestId("pin-entry")).not.toBeInTheDocument();
  });

  test("goes back to the profiles where only signing in again will do", async () => {
    const host = await atPin();
    host.refuses({ kind: "sign_in_again_to_switch" });
    press("1");
    await act(async () => press("Unlock"));

    expect(screen.queryByTestId("pin-entry")).not.toBeInTheDocument();
    expect(button("Sign in again")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent(
      explain({ kind: "sign_in_again_to_switch" }),
    );
  });

  test("leaves where its profile is taken away", async () => {
    const host = await atPin();
    host.publish({ profiles: [MAIN, ANA] });
    await waitFor(() => expect(screen.queryByTestId("pin-entry")).not.toBeInTheDocument());
    expect(await tile("Ana")).toBeInTheDocument();
  });

  test("is asked where the Host says a PIN is needed after all", async () => {
    const host = open(signedIn());
    host.refuses({ kind: "pin_needed" });
    fireEvent.click(await tile("Ana"));
    await waitFor(() => expect(button("1")).toHaveFocus());
  });
});

describe("Switch profile", () => {
  const atHome = async (over: Partial<Snapshot> = {}) => {
    const host = open(signedIn({ openProfile: "a", ...over }));
    await screen.findByTestId("shell-frame");
    return host;
  };
  const entry = () => screen.queryByRole("button", { name: /, switch profile$/ });

  test("says what it does and whose profile is in use, changing with it", async () => {
    const host = await atHome();
    expect(entry()).toHaveAccessibleName("Ana, switch profile");
    expect(entry()).toHaveTextContent("Ana");

    host.publish({ openProfile: "m" });

    await waitFor(() => expect(entry()).toHaveAccessibleName("Main profile, switch profile"));
    expect(entry()).toHaveTextContent("Main profile");
  });

  test("is offered only where there is another profile", async () => {
    await atHome({ profiles: [ANA] });
    expect(entry()).not.toBeInTheDocument();
  });

  test("opens on the profile in use, and Back returns to the entry", async () => {
    const host = await atHome();
    entry()!.focus();
    fireEvent.click(entry()!);
    await waitFor(() => expect(button(/^Ana/)).toHaveFocus());
    expect(host.sent).toContainEqual({ type: "profiles_opened" });

    fireEvent.keyDown(document, { key: "Escape" });

    await waitFor(() => expect(chooser()).not.toBeInTheDocument());
    await waitFor(() => expect(entry()).toHaveFocus());
  });

  test("takes a held OK on the entry as one press", async () => {
    await atHome();
    expect(heldPresses(entry()!)).toEqual([false, false]);
    expect(fireEvent.keyDown(entry()!, { key: "Enter" })).toBe(true);
  });

  test("is not left by either Back while a choice is checked", async () => {
    const host = await atHome();
    const answer = host.waits();
    fireEvent.click(entry()!);
    fireEvent.click(await tile("Main profile"));

    fireEvent.keyDown(document, { key: "Escape" });
    press("Back");

    expect(chooser()).toBeInTheDocument();
    await answer();
    press("Back");
    await waitFor(() => expect(chooser()).not.toBeInTheDocument());
  });

  test("closes, sending nothing, where the profile in use is pressed", async () => {
    const host = await atHome();
    fireEvent.click(entry()!);
    fireEvent.click(await tile("Ana"));
    await waitFor(() => expect(chooser()).not.toBeInTheDocument());
    expect(host.choices()).toEqual([]);
  });

  test.each(["opening", "playing", "paused"] as const)(
    "says to stop first while a Stream is %s",
    async (state) => {
      await atHome({ playback: { ...NOTHING.playback, state, picture: "own_window" } });
      fireEvent.click(entry()!);
      expect(screen.getByRole("alert")).toHaveTextContent(explain({ kind: "switch_while_playing" }));
      expect(chooser()).not.toBeInTheDocument();
    },
  );

  test("leaves nothing of the last profile drawn", async () => {
    const host = await atHome();
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await screen.findByTestId("settings-screen");
    fireEvent.click(entry()!);
    await act(async () => fireEvent.click(await tile("Main profile")));
    expect(host.choices()).toEqual([{ type: "choose_profile", profile: "m" }]);

    host.publish({ openProfile: "m" });

    expect(chooser()).not.toBeInTheDocument();
    expect(screen.queryByTestId("settings-screen")).not.toBeInTheDocument();
  });
});

describe("a profile that may not manage Addons", () => {
  const addon = {
    id: "one",
    name: "One",
    version: "1",
    resources: [],
    types: [],
    catalogs: [],
    idPrefixes: [],
    behaviorHints: { configurable: false, configurationRequired: false },
    enabled: true,
  };

  test.each([
    [false, 0],
    [true, 1],
  ])("canManageAddons %s offers the change controls %i times", async (canManageAddons, offered) => {
    open(signedIn({ profiles: [{ ...ANA, canManageAddons }, BETO], openProfile: "a", addons: [addon] }));
    await screen.findByTestId("shell-frame");
    fireEvent.click(screen.getByRole("button", { name: "Addons" }));
    const row = await screen.findByRole("button", { name: "One" });
    act(() => row.focus());

    expect(screen.getByRole("switch", { name: "Enable One" })).toBeInTheDocument();
    expect(screen.queryAllByRole("button", { name: "Remove" })).toHaveLength(offered);
    expect(screen.queryAllByRole("button", { name: "Move down" })).toHaveLength(offered);
    expect(screen.queryAllByTestId("add-addon-submit")).toHaveLength(offered);
    expect(screen.queryAllByText(ADDONS_RESTRICTED)).toHaveLength(1 - offered);
  });
});

describe("a profile's picture", () => {
  const pictured = (name: string) => `https://pictures.example.org/${name}.png`;
  const shown = (control: HTMLElement) => control.querySelector("img")?.getAttribute("src") ?? null;
  const profiles = [{ ...ANA, picture: pictured("ana") }, { ...BETO, picture: pictured("beto") }];

  test("is on its own tile, and the name is still what the tile is called", async () => {
    open(signedIn({ profiles }));

    expect(shown(await tile("Ana"))).toBe(pictured("ana"));
    expect(shown(await tile("Beto"))).toBe(pictured("beto"));
    expect(await tile("Ana")).toHaveAccessibleName("Ana");
  });

  test("is on the rail for the profile in use, and changes with it", async () => {
    const host = open(signedIn({ profiles, openProfile: "a" }));
    await screen.findByTestId("shell-frame");
    const entry = () => screen.getByRole("button", { name: /, switch profile$/ });
    expect(shown(entry())).toBe(pictured("ana"));

    host.publish({ openProfile: "b" });

    await waitFor(() => expect(shown(entry())).toBe(pictured("beto")));
  });
});
