import { ADDONS_RESTRICTED } from "../core/profileGate";
import { act, fireEvent, render, renderHook, screen, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, beforeAll, describe, expect, test } from "vitest";

import { ADDON_SYNC_LABELS, ADDON_SYNC_TITLE, choiceAnswers } from "../core/addonSync";
import { explain, type ActionError } from "../core/errors";
import { Session } from "../core/session";
import { NOTHING } from "../core/testing/snapshot";
import type { Action, Profile, Snapshot } from "../core/wire";
import { ADDON_SUBMIT } from "./addonsScreen";
import { FakeHost, type Respond } from "./fakeHost.testing";
import { RemoteApp } from "./RemoteApp";
import { useTitleReturn } from "./titleReturn";

let skipped: boolean | undefined;
beforeAll(() => {
  skipped = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = skipped;
});

const ana: Profile = { id: "a", name: "Ana", hasPin: false, canManageAddons: true };
const beto: Profile = { id: "b", name: "Beto", hasPin: true, canManageAddons: true };
const caio: Profile = { id: "c", name: "Caio", hasPin: false, canManageAddons: false };

const snapshot = (over: Partial<Snapshot> = {}): Snapshot => ({
  ...NOTHING,
  protection: { ...NOTHING.protection, tmdbHeld: true, stremioHeld: true },
  profiles: [ana, beto, caio],
  openProfile: null,
  signInAgainToSwitch: false,
  ...over,
});
const open = (id: string, revision = 2, over: Partial<Snapshot> = {}) =>
  snapshot({ openProfile: id, revision, ...over });

async function start(held: Snapshot, respond?: Respond) {
  const host = new FakeHost(held, respond);
  const view = render(<RemoteApp link={host} />);
  await act(async () => {});
  return { host, view };
}

const choices = (host: FakeHost) => host.asked("choose_profile");
const gate = () => screen.queryByRole("heading", { name: "Who's watching?" });
const tile = (name: RegExp | string) => screen.getByRole("button", { name });
const key = (digit: string) => screen.getByRole("button", { name: digit });
const press = async (element: HTMLElement) => {
  await act(async () => {
    fireEvent.click(element);
  });
};
const type = async (pin: string) => {
  for (const digit of pin) {
    await press(key(digit));
  }
};
const unlock = () => screen.getByRole("button", { name: "Unlock" });
const dots = () => screen.getByText(/digits? entered/).closest('[role="status"]')!.textContent;
const publish = async (host: FakeHost, next: Snapshot) => {
  await act(async () => {
    host.publish(next);
  });
};
/** The phone's own Back: the browser pops the sentinel entry. */
const back = async () => {
  await act(async () => {
    window.history.replaceState(null, "");
    window.dispatchEvent(new PopStateEvent("popstate"));
  });
};
const tab = (name: string) => screen.queryByRole("button", { name });

/** A Host whose choice is refused with `error`. */
const refusing =
  (error: ActionError): Respond =>
  (action) =>
    action.type === "choose_profile" ? error : { snapshots: [], answer: null };

/** A Host whose choice does not answer until released. */
function holding() {
  let release: (answer: ActionError | null) => void = () => {};
  const respond: Respond = (action: Action) =>
    action.type === "choose_profile"
      ? new Promise((resolve) => {
          release = (error) => resolve(error ?? { snapshots: [], answer: null });
        })
      : { snapshots: [], answer: null };
  return { respond, release: (error: ActionError | null = null) => release(error) };
}

describe("who is watching, on the phone", () => {
  test("asks after pairing, reads the list, and shows no destination", async () => {
    const { host } = await start(snapshot());

    expect(gate()).toBeInTheDocument();
    expect(host.asked("profiles_opened")).toHaveLength(1);
    expect(tile("Ana")).toBeInTheDocument();
    expect(tile("Beto, needs a PIN")).toBeInTheDocument();
    expect(tab("Library")).toBeNull();
  });

  test("an older Host, one profile or a signed out one changes nothing", async () => {
    const { profiles: _, openProfile: __, ...old } = snapshot();
    for (const held of [
      old as Snapshot,
      snapshot({ profiles: [ana] }),
      snapshot({ protection: { ...NOTHING.protection, tmdbHeld: true } }),
    ]) {
      const { host, view } = await start(held);
      expect(gate()).toBeNull();
      expect(tab("Library")).toBeInTheDocument();
      expect(host.asked("profiles_opened")).toHaveLength(0);
      view.unmount();
    }
  });

  test("a profile with no PIN is one choice, however often it is pressed", async () => {
    const held = holding();
    const { host } = await start(snapshot(), held.respond);

    await act(async () => {
      fireEvent.click(tile("Ana"));
      fireEvent.click(tile("Ana"));
    });
    await press(tile("Caio"));

    expect(choices(host)).toEqual([{ type: "choose_profile", profile: "a" }]);
    expect(screen.getByText("Checking…")).toBeInTheDocument();
  });

  test("a held key is one press", async () => {
    await start(snapshot());
    const event = (repeat: boolean) =>
      fireEvent.keyDown(tile("Ana"), { key: "Enter", repeat });

    expect(event(false)).toBe(true);
    expect(event(true)).toBe(false);

    await press(tile("Beto, needs a PIN"));
    expect(fireEvent.keyDown(key("1"), { key: "Enter", repeat: true })).toBe(false);
  });

  test("a PIN is pressed on keys of our own: no field for a browser to keep or fill", async () => {
    const { host, view } = await start(snapshot());
    await press(tile("Beto, needs a PIN"));

    expect(screen.getByRole("heading", { name: "PIN for Beto" })).toBeInTheDocument();
    expect(view.container.querySelectorAll("input, form")).toHaveLength(0);
    await type("70");

    expect(dots()).toBe("2 digits entered");
    expect(screen.queryByText("70")).toBeNull();
    await press(screen.getByRole("button", { name: "Erase" }));
    expect(dots()).toBe("1 digit entered");
    expect(choices(host)).toHaveLength(0);
  });

  test("Unlock tries once, and the dots go with the refusal", async () => {
    const held = holding();
    const { host } = await start(snapshot(), held.respond);
    await press(tile("Beto, needs a PIN"));
    await press(unlock());
    expect(choices(host)).toHaveLength(0);

    await type("0000");
    await act(async () => {
      fireEvent.click(unlock());
      fireEvent.click(unlock());
    });
    await type("1");
    await press(unlock());

    expect(choices(host)).toEqual([{ type: "choose_profile", profile: "b", pin: "0000" }]);
    expect(dots()).toBe("4 digits entered");
    await act(async () => held.release({ kind: "pin_not_accepted" }));
    expect(screen.getByRole("alert")).toHaveTextContent("PIN not accepted.");
    expect(dots()).toBe("0 digits entered");
  });

  test.each<ActionError["kind"]>([
    "unknown_profile",
    "pin_not_accepted",
    "profile_not_entered",
    "profile_needs_internet",
    "sign_in_again_to_switch",
    "switch_while_playing",
    "secret",
    "store",
    "sync_unavailable",
  ])("says %s in words, under the tiles and under the PIN", async (kind) => {
    const first = await start(snapshot(), refusing({ kind }));
    await press(tile("Ana"));
    expect(screen.getByRole("alert")).toHaveTextContent(explain({ kind }));
    first.view.unmount();

    await start(snapshot(), refusing({ kind }));
    await press(tile("Beto, needs a PIN"));
    await type("1");
    await press(unlock());
    expect(screen.getByRole("alert")).toHaveTextContent(explain({ kind }));
  });

  test.each<ActionError["kind"]>(["profile_changed", "profile_check_running"])(
    "says nothing of %s",
    async (kind) => {
      await start(snapshot(), refusing({ kind }));
      await press(tile("Ana"));
      expect(screen.queryByRole("alert")).toBeNull();
    },
  );

  test("a PIN the Host asks for after all opens the keys", async () => {
    await start(snapshot(), refusing({ kind: "pin_needed" }));
    await press(tile("Ana"));
    expect(screen.getByRole("heading", { name: "PIN for Ana" })).toBeInTheDocument();
  });

  test("with no key to switch with, signing in again is offered and leaves when done", async () => {
    const { host } = await start(snapshot({ signInAgainToSwitch: true }));
    expect(screen.getByText(explain({ kind: "sign_in_again_to_switch" }))).toBeInTheDocument();

    await press(screen.getByRole("button", { name: "Sign in again" }));
    expect(screen.getByTestId("remote-profile-sign-in")).toBeInTheDocument();

    await publish(host, snapshot({ revision: 2 }));
    expect(screen.queryByTestId("remote-profile-sign-in")).toBeNull();
    expect(gate()).toBeInTheDocument();
  });

  test("the keys leave when the profile leaves the list", async () => {
    const { host } = await start(snapshot());
    await press(tile("Beto, needs a PIN"));

    await publish(host, snapshot({ revision: 2, profiles: [ana, caio] }));

    expect(screen.queryByTestId("pin-entry")).toBeNull();
    expect(gate()).toBeInTheDocument();
  });

  test("the phone's Back leaves the keys, and waits while a PIN is checked", async () => {
    const held = holding();
    await start(snapshot(), held.respond);
    await press(tile("Beto, needs a PIN"));
    await back();
    expect(screen.queryByTestId("pin-entry")).toBeNull();
    expect(gate()).toBeInTheDocument();

    await press(tile("Beto, needs a PIN"));
    await type("1");
    await press(unlock());
    await back();
    await press(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByTestId("pin-entry")).toBeInTheDocument();

    await act(async () => held.release({ kind: "pin_not_accepted" }));
    await back();
    expect(screen.queryByTestId("pin-entry")).toBeNull();
  });

  test("choosing lands the phone on the app", async () => {
    const { host } = await start(snapshot());
    await press(tile("Ana"));
    await publish(host, open("a"));

    expect(gate()).toBeNull();
    expect(tab("Library")).toBeInTheDocument();
  });
});

describe("switching profile from the phone", () => {
  const settings = async () => press(screen.getByRole("button", { name: "Settings" }));
  const entry = () => screen.queryByRole("button", { name: /Switch profile/ });
  const playing = (revision: number) =>
    open("a", revision, { playback: { ...NOTHING.playback, state: "paused" } });

  test("Settings offers it where there is another profile to change to", async () => {
    const { host } = await start(open("a"));
    await settings();
    expect(entry()).toHaveTextContent("Ana");

    await publish(host, open("a", 3, { profiles: [ana] }));
    expect(entry()).toBeNull();
  });

  test("opens the chooser as a Level, and Back returns", async () => {
    const { host } = await start(open("a"));
    await settings();
    await press(entry()!);

    expect(gate()).toBeInTheDocument();
    expect(host.asked("profiles_opened")).toHaveLength(1);
    expect(tile("Ana")).toHaveAttribute("aria-current", "true");

    await back();
    expect(gate()).toBeNull();
    expect(entry()).toBeInTheDocument();
  });

  test("the profile already in use just closes it", async () => {
    const { host } = await start(open("a"));
    await settings();
    await press(entry()!);
    await press(tile("Ana"));

    expect(gate()).toBeNull();
    expect(choices(host)).toHaveLength(0);
  });

  test("while something plays or is paused it only says to stop first", async () => {
    const { host } = await start(playing(2));
    await settings();
    await press(entry()!);

    expect(gate()).toBeNull();
    expect(screen.getByRole("alert")).toHaveTextContent(explain({ kind: "switch_while_playing" }));

    await publish(host, open("a", 3));
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("nothing of the last person stays", () => {
  test("a Level, the screen under it and what was typed go with a switch made elsewhere", async () => {
    const { host } = await start(open("a"));
    await press(screen.getByRole("button", { name: "Addons" }));
    fireEvent.change(screen.getByLabelText(/manifest|addon/i, { selector: "input" }), {
      target: { value: "https://example.invalid/manifest.json" },
    });
    await press(screen.getByRole("button", { name: "Settings" }));
    await press(within(screen.getByTestId("settings-category-about")).getByRole("button"));

    await publish(host, open("b", 3));

    expect(screen.queryByTestId("settings-about")).toBeNull();
    await press(screen.getByRole("button", { name: "Addons" }));
    expect(screen.getByLabelText(/manifest|addon/i, { selector: "input" })).toHaveValue("");
  });

  test("a phone browsing when the profile is closed lands on the chooser", async () => {
    const { host } = await start(open("a"));
    await press(screen.getByRole("button", { name: "Settings" }));
    await press(within(screen.getByTestId("settings-category-about")).getByRole("button"));

    await publish(host, snapshot({ revision: 3 }));

    expect(gate()).toBeInTheDocument();
    expect(screen.queryByTestId("settings-about")).toBeNull();
    expect(host.asked("profiles_opened")).toHaveLength(1);
  });

  test("a question refused as the profile changes says nothing", async () => {
    const { host } = await start(open("a"), (action) =>
      action.type === "set_paused" ? { kind: "profile_changed" } : { snapshots: [], answer: null },
    );
    await publish(
      host,
      open("a", 3, { playback: { ...NOTHING.playback, state: "playing" } }),
    );
    await press(screen.getByRole("button", { name: "Pause" }));
    expect(host.asked("set_paused")).toHaveLength(1);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  test("where a Title page was left is not given to the next person", async () => {
    const host = new FakeHost(open("a"));
    const session = new Session(host);
    session.start();
    await act(async () => {});
    const first = renderHook(() => useTitleReturn(session, "level-1"));
    first.result.current.leave(3);
    expect(renderHook(() => useTitleReturn(session, "level-1")).result.current.season).toBe(3);
    first.result.current.leave(3);

    await publish(host, open("b", 3));

    expect(renderHook(() => useTitleReturn(session, "level-1")).result.current.season).toBeNull();
  });
});

describe("a profile that may not manage Addons", () => {
  const addon = {
    ...({} as Snapshot["addons"][number]),
    id: "x",
    name: "Invented",
    enabled: true,
    resources: [],
    types: [],
    catalogs: [],
    idPrefixes: [],
  } as Snapshot["addons"][number];

  test("offers no add, reorder or removal, and still switches one off", async () => {
    await start(open("c", 2, { addons: [addon] }));
    await press(screen.getByRole("button", { name: "Addons" }));

    expect(screen.queryByLabelText(/manifest|addon/i, { selector: "input" })).toBeNull();
    expect(screen.queryByTestId("addons-edit-toggle")).toBeNull();
    expect(screen.queryByTestId("remote-addon-sync")).toBeNull();
    expect(screen.getByRole("switch", { name: "Use Invented" })).toBeInTheDocument();

    await press(screen.getByRole("button", { name: /^Invented/ }));
    expect(screen.queryByRole("button", { name: "Remove" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Move up" })).toBeNull();
    expect(screen.getByRole("switch", { name: "Enabled" })).toBeInTheDocument();
  });

  test("is not offered to keep Addons in step after signing in either", async () => {
    await start(open("c", 2, { addons: [] }));
    await press(screen.getByRole("button", { name: "Settings" }));
    await press(within(screen.getByTestId("settings-category-credentials")).getByRole("button"));

    expect(screen.queryByTestId("remote-addon-sync")).toBeNull();
  });

  test("leaves edit mode when the list says it may no longer manage", async () => {
    const { host } = await start(open("a", 2, { addons: [addon] }));
    await press(screen.getByRole("button", { name: "Addons" }));
    await press(screen.getByTestId("addons-edit-toggle"));
    expect(screen.getByRole("button", { name: /^Remove/ })).toBeInTheDocument();

    await publish(
      host,
      open("a", 3, { addons: [addon], profiles: [{ ...ana, canManageAddons: false }, beto] }),
    );

    expect(screen.queryByRole("button", { name: /^Remove/ })).toBeNull();
  });
});

describe("while a choice is checked in a switch", () => {
  const switching = async (profile: RegExp | string) => {
    const held = holding();
    const started = await start(open("a"), held.respond);
    await press(screen.getByRole("button", { name: "Settings" }));
    await press(screen.getByRole("button", { name: /Switch profile/ }));
    await press(tile(profile));
    return { ...started, held };
  };
  const checkingPin = async () => {
    const at = await switching("Beto, needs a PIN");
    await type("12");
    await press(unlock());
    return at;
  };
  const dockHeld = () => tab("Home")!.closest("[inert]") !== null;

  test("the dock is held, and freed by the answer", async () => {
    const { held } = await checkingPin();
    expect(dockHeld()).toBe(true);

    await act(async () => held.release({ kind: "pin_not_accepted" }));
    expect(dockHeld()).toBe(false);
  });

  test("Escape and Erase do nothing", async () => {
    await checkingPin();

    await act(async () => {
      fireEvent.keyDown(window, { key: "Escape" });
    });
    await press(screen.getByRole("button", { name: "Erase" }));

    expect(screen.getByTestId("pin-entry")).toBeInTheDocument();
    expect(dots()).toBe("2 digits entered");
  });

  test("neither the phone's Back nor the header's leaves a choice with no PIN", async () => {
    await switching("Caio");

    await back();
    await press(screen.getByRole("button", { name: "Back" }));

    expect(gate()).toBeInTheDocument();
    expect(screen.getByText("Checking…")).toBeInTheDocument();
  });
});

describe("what else a choice says", () => {
  test("no more than twelve digits are taken", async () => {
    await start(snapshot());
    await press(tile("Beto, needs a PIN"));
    await type("1234567890123");
    expect(dots()).toBe("12 digits entered");
  });

  test.each([
    ["under the tiles", false],
    ["under the PIN", true],
  ])("a dead key met %s offers to sign in again", async (_, pin) => {
    await start(snapshot(), refusing({ kind: "sign_in_again_to_switch" }));
    await press(tile(pin ? "Beto, needs a PIN" : "Ana"));
    if (pin) {
      await type("1");
      await press(unlock());
    }

    await press(screen.getByRole("button", { name: "Sign in again" }));

    expect(screen.getByTestId("remote-profile-sign-in")).toBeInTheDocument();
  });

  test("a code waited on is not signed in while the Host still holds no key", async () => {
    const needed = { signInAgainToSwitch: true };
    const { host } = await start(snapshot(needed), (action) =>
      action.type === "start_stremio_code"
        ? {
            snapshots: [],
            answer: {
              stremio_code: { code: "ABCD", link: "https://example.invalid/l", waitSeconds: 300 },
            },
          }
        : { snapshots: [], answer: null },
    );
    await press(screen.getByRole("button", { name: "Sign in again" }));
    await press(screen.getByRole("button", { name: "Sign in with a code" }));

    await publish(host, snapshot({ ...needed, revision: 2 }));
    expect(screen.queryByText("Signed in to Stremio.")).toBeNull();

    await publish(host, snapshot({ revision: 3 }));
    expect(screen.queryByTestId("remote-profile-sign-in")).toBeNull();
  });

  test.each([
    ["the PIN was not checked", true],
    ["the profile was not changed", false],
  ])("a dropped connection says %s, and nothing is sent again", async (words, pin) => {
    const { host } = await start(snapshot(), refusing({ kind: "interrupted" }));
    await press(tile(pin ? "Beto, needs a PIN" : "Ana"));
    if (pin) {
      await type("12");
      await press(unlock());
    }

    expect(screen.getByRole("alert")).toHaveTextContent(`The connection dropped, so ${words}. Try again.`);
    expect(choices(host)).toHaveLength(1);
  });

  test("stop first is not said again for the next playback", async () => {
    const paused = { playback: { ...NOTHING.playback, state: "paused" as const } };
    const { host } = await start(open("a", 2, paused));
    await press(screen.getByRole("button", { name: "Settings" }));
    await press(screen.getByRole("button", { name: /Switch profile/ }));
    expect(screen.getByRole("alert")).toBeInTheDocument();

    await publish(host, open("a", 3));
    await publish(host, open("a", 4, paused));

    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("what the phone says about the Addons of a profile", () => {
  const preview = { comingIn: [], goingOut: [], onlyHere: [] };
  const addonsPage = async (held: Snapshot, respond?: Respond) => {
    const started = await start(held, respond);
    await press(screen.getByRole("button", { name: "Addons" }));
    return started;
  };
  const turnOn = async () => {
    await press(screen.getByRole("switch", { name: ADDON_SYNC_TITLE }));
    await press(screen.getByRole("button", { name: ADDON_SYNC_LABELS.confirm }));
  };

  test("the permission and the choice carry the profile they were drawn for", async () => {
    const owed = open("a", 3, { addonSync: { ...NOTHING.addonSync, on: true, choiceOwed: true } });
    const { host } = await addonsPage(open("a"), (action) =>
      action.type === "set_addon_sync"
        ? { snapshots: [owed], answer: { addon_sync_preview: preview } }
        : { snapshots: [], answer: null },
    );
    await turnOn();
    await publish(host, owed);
    await press(screen.getByRole("button", { name: choiceAnswers(preview).join }));

    expect(host.asked("set_addon_sync")).toEqual([
      { type: "set_addon_sync", enabled: true, profile: "a" },
    ]);
    expect(host.asked("choose_addon_sync")).toEqual([
      { type: "choose_addon_sync", choice: "join", shown: [], profile: "a" },
    ]);
  });

  test("a permission for a profile no longer open is dropped quietly", async () => {
    await addonsPage(open("a"), (action) =>
      action.type === "set_addon_sync" ? { kind: "profile_changed" } : { snapshots: [], answer: null },
    );
    await turnOn();

    expect(screen.queryByRole("alert")).toBeNull();
  });

  test("an Addon the profile may not add is said in words", async () => {
    await addonsPage(open("a"), (action) =>
      action.type === "add_addon" ? { kind: "addons_not_allowed" } : { snapshots: [], answer: null },
    );
    fireEvent.change(screen.getByLabelText(/manifest|addon/i, { selector: "input" }), {
      target: { value: "https://example.invalid/manifest.json" },
    });
    await press(screen.getByRole("button", { name: ADDON_SUBMIT }));

    expect(screen.getByText("This profile cannot change its Addons.")).toBeInTheDocument();
  });

  test("an offer made leaves when the list says the profile may not manage", async () => {
    const { host } = await start(open("a"));
    await press(screen.getByRole("button", { name: "Settings" }));
    await press(within(screen.getByTestId("settings-category-credentials")).getByRole("button"));
    expect(screen.getByTestId("remote-addon-sync")).toBeInTheDocument();

    await publish(host, open("a", 3, { profiles: [{ ...ana, canManageAddons: false }, beto] }));

    expect(screen.queryByTestId("remote-addon-sync")).toBeNull();
  });
});

test("a profile that may not manage Addons is told why on their page", async () => {
  await start(open("c", 2, { profiles: [ana, caio] }));
  await press(screen.getByRole("button", { name: "Addons" }));

  expect(screen.getByText(ADDONS_RESTRICTED)).toBeInTheDocument();
});

test("each tile on the phone shows its profile's picture, under the same name", async () => {
  const picture = "https://pictures.example.org/ana.png";
  await start(snapshot({ profiles: [{ ...ana, picture }, beto] }));

  expect(tile("Ana").querySelector("img")?.getAttribute("src")).toBe(picture);
  expect(tile("Ana")).toHaveAccessibleName("Ana");
});
