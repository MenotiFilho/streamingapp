import { act, renderHook } from "@testing-library/react";
import { describe, expect, test, vi } from "vitest";

import type { ActionOutcome } from "../answers";
import { NOTHING } from "../testing/snapshot";
import type { Action, AddonSync, AddonSyncPreview, Snapshot } from "../wire";
import { useAddonSync } from "./useAddonSync";

const PREVIEW: AddonSyncPreview = {
  comingIn: [],
  goingOut: [{ id: "b", name: "Quiet Atlas" }],
  onlyHere: [{ id: "b", name: "Quiet Atlas" }],
};

function host(revision: number, sync: Partial<AddonSync> = {}): Snapshot {
  return {
    ...NOTHING,
    revision,
    protection: { ...NOTHING.protection, stremioHeld: true },
    addonSync: { ...NOTHING.addonSync, ...sync },
  };
}

function answered(snapshot: Snapshot, preview?: AddonSyncPreview): ActionOutcome {
  return {
    response: {
      snapshots: [snapshot],
      answer: preview ? { addon_sync_preview: preview } : null,
    },
    error: null,
  };
}

function mount(snapshot: Snapshot, answers: ActionOutcome[] = [], visit = false) {
  const ask = vi.fn(
    async (_action: Action): Promise<ActionOutcome> =>
      answers.shift() ?? { response: null, error: null },
  );
  const view = renderHook(
    (held: Snapshot) => useAddonSync({ ask, snapshot: held, visit }),
    { initialProps: snapshot },
  );
  const sent = () => ask.mock.calls.map(([action]) => action);
  return { ...view, sent };
}

describe("the permission", () => {
  test("takes a second press, and cancelling sends nothing", async () => {
    const { result, sent } = mount(host(1));
    act(() => result.current.toggle());
    expect(result.current.view).toEqual({ kind: "off", confirming: true });
    act(() => result.current.cancel());
    expect(sent()).toEqual([]);
  });

  test("is turned off at once", async () => {
    const { result, sent } = mount(host(1, { on: true }));
    await act(async () => result.current.toggle());
    expect(sent()).toEqual([{ type: "set_addon_sync", enabled: false, profile: null }]);
  });
});

describe("the choice", () => {
  test("is answered with the Addons that were shown as removable", async () => {
    const owed = host(2, { on: true, choiceOwed: true });
    const { result, rerender, sent } = mount(host(1), [answered(owed, PREVIEW)]);
    act(() => result.current.toggle());
    await act(() => result.current.turnOn());
    rerender(owed);
    expect(result.current.view.kind).toBe("choosing");

    await act(() => result.current.choose("use_account"));
    expect(sent()[1]).toEqual({
      type: "choose_addon_sync",
      choice: "use_account",
      shown: ["b"],
      profile: null,
    });
  });

  test("is asked for again when the Host could not carry it out", async () => {
    const owed = host(2, { on: true, choiceOwed: true });
    const running = host(3, { on: true, choiceOwed: true, running: true });
    const failed = host(4, { on: true, choiceOwed: true, failure: "No." });
    const { result, rerender, sent } = mount(owed, [
      answered(owed, PREVIEW),
      answered(running),
      answered(host(5, { on: true, choiceOwed: true }), PREVIEW),
    ]);
    await act(() => result.current.look());
    await act(() => result.current.choose("join"));
    rerender(running);
    expect(result.current.view.kind).toBe("syncing");
    await act(async () => rerender(failed));
    rerender(host(5, { on: true, choiceOwed: true }));

    expect(sent()[2]).toEqual({ type: "set_addon_sync", enabled: true, profile: null });
    expect(result.current.view).toMatchObject({ kind: "choosing", again: true, failure: "No." });
  });

  test("is put aside without a word to the Host", async () => {
    const owed = host(1, { on: true, choiceOwed: true });
    const { result, sent } = mount(owed, [answered(owed, PREVIEW)]);
    await act(() => result.current.look());
    act(() => result.current.dismiss());
    expect(result.current.view.kind).toBe("owed");
    expect(sent()).toHaveLength(1);
  });
});

describe("opening the Addons page", () => {
  test("tells the Host once a visit, and only while on", async () => {
    const on = mount(host(1, { on: true }), [], true);
    await act(async () => on.rerender(host(2, { on: true })));
    expect(on.sent()).toEqual([{ type: "addons_opened" }]);

    const off = mount(host(1), [], true);
    await act(async () => off.rerender(host(2, { on: true })));
    expect(off.sent()).toEqual([]);
  });
});

describe("the profile a dialog was drawn for", () => {
  const of = (openProfile: string, snapshot: Snapshot) => ({ ...snapshot, openProfile });

  test("is named by the confirmation, though another came in front", async () => {
    const { result, rerender, sent } = mount(of("p1", host(1)));
    act(() => result.current.toggle());
    rerender(of("p2", host(2)));
    await act(() => result.current.turnOn());
    expect(sent()).toEqual([{ type: "set_addon_sync", enabled: true, profile: "p1" }]);
  });

  test("is named by the choice, and its lists are dropped under another", async () => {
    const owed = of("p1", host(2, { on: true, choiceOwed: true }));
    const { result, sent } = mount(owed, [answered(owed, PREVIEW)]);
    await act(() => result.current.look());
    await act(() => result.current.choose("join"));
    expect(sent()[1]).toMatchObject({ type: "choose_addon_sync", profile: "p1" });

    const other = mount(owed, [answered(owed, PREVIEW)]);
    await act(() => other.result.current.look());
    await act(async () => other.rerender(of("p2", host(3, { on: true, choiceOwed: true }))));
    expect(other.result.current.view.kind).toBe("owed");
  });
});
