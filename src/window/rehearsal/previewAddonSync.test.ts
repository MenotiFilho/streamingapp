import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import { NOTICE_REASONS } from "../../core/addonSync";
import { NOTHING } from "../../core/testing/snapshot";
import type { Action, Response, Snapshot } from "../../core/wire";
import { previewAddonSync, previewSyncStart } from "./previewAddonSync";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

function preview(query: string) {
  let held: Snapshot = { ...NOTHING, ...previewSyncStart(query, NOTHING) };
  const change = (patch: (state: Snapshot) => Partial<Snapshot>): Response => {
    held = { ...held, ...patch(held), revision: held.revision + 1 };
    return { snapshots: [held], answer: null };
  };
  const dispatch = async (action: Action) => {
    const answer = previewAddonSync(action, { query, snapshot: () => held, change });
    await vi.runAllTimersAsync();
    return answer;
  };
  return { dispatch, held: () => held };
}

describe("the rehearsal's Addon sync", () => {
  test("starts in the state the address asks for", () => {
    expect(preview("off").held().addonSync.on).toBe(false);
    expect(preview("owed").held().addonSync.choiceOwed).toBe(true);
    expect(preview("failed").held().addonSync.failure).not.toBeNull();
    expect(preview("notices").held().addonSync.notices.map((notice) => notice.reason)).toEqual(
      NOTICE_REASONS,
    );
    expect(preview("empty").held().addons).toEqual([]);
  });

  test("asks for a choice, and Use the account's removes what only the Host had", async () => {
    const host = preview("off");
    const response = await host.dispatch({ type: "set_addon_sync", enabled: true, profile: null });
    const answer = response?.answer;
    if (!answer || !("addon_sync_preview" in answer)) {
      throw new Error("no preview");
    }
    const shown = answer.addon_sync_preview.onlyHere.map((addon) => addon.id);
    expect(shown.length).toBeGreaterThan(0);
    await host.dispatch({ type: "choose_addon_sync", choice: "use_account", shown, profile: null });
    const ids = host.held().addons.map((addon) => addon.id);
    expect(shown.filter((id) => ids.includes(id))).toEqual([]);
    expect(host.held().addonSync).toMatchObject({ choiceOwed: false, running: false });
  });

  test("has long lists", async () => {
    const response = await preview("long").dispatch({ type: "set_addon_sync", enabled: true, profile: null });
    const answer = response?.answer;
    expect(answer && "addon_sync_preview" in answer && answer.addon_sync_preview.comingIn.length)
      .toBeGreaterThan(20);
  });
});
