import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { useLayoutEffect, useRef, type ReactNode } from "react";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, test, vi } from "vitest";

import { ADDON_SYNC_LABELS, ADDON_SYNC_TITLE } from "../../core/addonSync";
import { markNavigation, markPointer } from "../../core/inputModality";
import { NOTHING } from "../../core/testing/snapshot";
import type { Action, AddonSync, AddonSyncPreview, Snapshot } from "../../core/wire";
import { BackTrapContext, type BackTrap } from "../backTrap";
import { ShellContext, type ActionOutcome, type ShellContextValue } from "../context";
import { useListFocusKept } from "../useListFocusKept";
import { MarqueeAddonSync } from "./MarqueeAddonSync";

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});
beforeEach(() => markNavigation());
afterEach(() => {
  cleanup();
  markPointer();
});

const PREVIEW: AddonSyncPreview = {
  comingIn: [{ id: "a", name: "Lantern Shelf" }],
  goingOut: [{ id: "b", name: "Quiet Atlas" }],
  onlyHere: [{ id: "b", name: "Quiet Atlas" }],
};

function host(revision: number, sync: Partial<AddonSync> = {}, signedIn = true): Snapshot {
  return {
    ...NOTHING,
    revision,
    protection: { ...NOTHING.protection, stremioHeld: signedIn },
    addonSync: { ...NOTHING.addonSync, ...sync },
  };
}

const OWED = host(2, { on: true, choiceOwed: true });

/** A screen that opens with focus on the switch. */
function Arrived({ children }: { children: ReactNode }) {
  useLayoutEffect(() => theSwitch().focus(), []);
  return children;
}

function mount(snapshot: Snapshot, screenOf = (sync: ReactNode) => sync) {
  let trap: BackTrap = () => false;
  const ask = vi.fn(async (action: Action): Promise<ActionOutcome> => ({
    response:
      action.type === "set_addon_sync" && action.enabled
        ? { snapshots: [OWED], answer: { addon_sync_preview: PREVIEW } }
        : null,
    error: null,
  }));
  const view = (held: Snapshot) => (
    <ShellContext.Provider value={{ snapshot: held, ask } as unknown as ShellContextValue}>
      <BackTrapContext.Provider
        value={(next) => {
          trap = next;
          return () => {};
        }}
      >
        {screenOf(<MarqueeAddonSync />)}
      </BackTrapContext.Provider>
    </ShellContext.Provider>
  );
  const rendered = render(view(snapshot));
  return {
    publish: (next: Snapshot) => act(async () => rendered.rerender(view(next))),
    back: () => act(async () => void trap()),
    sent: () => ask.mock.calls.map(([action]) => action),
  };
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const theSwitch = () => screen.getByRole("switch", { name: ADDON_SYNC_TITLE });

async function press(element: HTMLElement) {
  act(() => element.focus());
  await act(async () => {
    fireEvent.click(element);
  });
}

describe("turning it on", () => {
  test("takes a second press, and the first one rests on Cancel", async () => {
    const view = mount(host(1));
    await press(theSwitch());
    expect(document.activeElement).toBe(button(ADDON_SYNC_LABELS.cancel));

    await view.back();
    expect(document.activeElement).toBe(theSwitch());
    expect(view.sent()).toEqual([]);
  });

  test("rests on Cancel too where the screen opened on the switch", async () => {
    mount(host(1), (sync) => <Arrived>{sync}</Arrived>);
    expect(document.activeElement).toBe(theSwitch());
    await act(async () => {
      fireEvent.click(theSwitch());
    });
    expect(document.activeElement).toBe(button(ADDON_SYNC_LABELS.cancel));
  });

  test("lands the choice on Join both, and Back leaves it owed", async () => {
    const view = mount(host(1));
    await press(theSwitch());
    await press(button(ADDON_SYNC_LABELS.confirm));
    await view.publish(OWED);
    expect(document.activeElement).toBe(button(ADDON_SYNC_LABELS.join));
    expect(button("Use the account's (removes 1)")).not.toBe(document.activeElement);
    expect(button(ADDON_SYNC_LABELS.turnOff)).toBeTruthy();

    await view.back();
    expect(document.activeElement).toBe(button(ADDON_SYNC_LABELS.look));
    expect(view.sent()).toHaveLength(1);
  });

  test("keeps focus in the section when another client takes the choice", async () => {
    const view = mount(host(1));
    await press(theSwitch());
    await press(button(ADDON_SYNC_LABELS.confirm));
    await view.publish(OWED);
    await view.publish(host(3, { on: true }));
    expect(document.activeElement).toBe(theSwitch());
  });
});

describe("signed out", () => {
  test("leads to the sign-in and offers nothing else", () => {
    mount(host(1, {}, false));
    expect(screen.queryByRole("switch")).toBeNull();
    expect(screen.queryByRole("button", { name: ADDON_SYNC_LABELS.syncNow })).toBeNull();
    expect(button("Sign in with a code")).toBeTruthy();
  });
});

function List({ ids }: { ids: string[] }) {
  const root = useRef<HTMLUListElement | null>(null);
  useListFocusKept(root, ids, "[data-empty]");
  return (
    <ul ref={root}>
      {ids.map((id) => (
        <li key={id} data-addon-id={id}>
          <button data-focusable>{id}</button>
        </li>
      ))}
    </ul>
  );
}

describe("the Addon list under a sync", () => {
  test("keeps focus on its item through a reorder, then on the one in its place", () => {
    const view = render(<List ids={["a", "b", "c"]} />);
    act(() => button("b").focus());

    view.rerender(<List ids={["b", "c", "a"]} />);
    expect(document.activeElement).toBe(button("b"));

    view.rerender(<List ids={["c", "a"]} />);
    expect(document.activeElement).toBe(button("c"));
  });
});

test("is not offered to a profile that may not manage its Addons", () => {
  const kid = { id: "p2", name: "Kid", hasPin: false, canManageAddons: false };
  mount({ ...host(1), openProfile: "p2", profiles: [kid] });
  expect(screen.queryByTestId("addon-sync")).toBeNull();
});
