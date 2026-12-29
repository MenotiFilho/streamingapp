import { describe, expect, test } from "vitest";

import {
  NOTICE_REASONS,
  addonSyncText,
  addonSyncView,
  choiceAnswers,
  choiceLists,
  lastSyncedText,
  noticeText,
  offeredAfterSignIn,
  rowAfterChange,
  type AddonSyncInput,
} from "./addonSync";
import { NOTHING } from "./testing/snapshot";
import type { AddonSync, AddonSyncPreview, Snapshot } from "./wire";

const PREVIEW: AddonSyncPreview = {
  comingIn: [{ id: "a", name: "Lantern Shelf" }],
  goingOut: [{ id: "b", name: "Quiet Atlas" }],
  onlyHere: [
    { id: "b", name: "Quiet Atlas" },
    { id: "c", name: "Paper Boat" },
  ],
};

function host(sync: Partial<AddonSync> = {}, signedIn = true, revision = 5): Snapshot {
  return {
    ...NOTHING,
    revision,
    protection: { ...NOTHING.protection, stremioHeld: signedIn },
    addonSync: { ...NOTHING.addonSync, ...sync },
  };
}

function view(input: Partial<AddonSyncInput> & { snapshot: Snapshot | null }) {
  return addonSyncView({
    confirming: false,
    asking: false,
    preview: null,
    chosen: null,
    again: null,
    ...input,
  });
}

describe("which state the section is in", () => {
  test("waits for the first Snapshot, and signed out offers only the sign-in", () => {
    expect(view({ snapshot: null }).kind).toBe("waiting");
    expect(view({ snapshot: host({ on: true }, false), asking: true }).kind).toBe("signedOut");
  });

  test("is off until the owner turns it on, with a step between", () => {
    expect(view({ snapshot: host() })).toEqual({ kind: "off", confirming: false });
    expect(view({ snapshot: host(), confirming: true })).toEqual({
      kind: "off",
      confirming: true,
    });
    expect(view({ snapshot: host(), asking: true }).kind).toBe("turningOn");
  });

  test("owes a choice with or without the preview in hand", () => {
    const owed = host({ on: true, choiceOwed: true });
    expect(view({ snapshot: owed }).kind).toBe("owed");
    expect(view({ snapshot: owed, preview: { preview: PREVIEW, from: 4, at: 5 } }).kind).toBe(
      "choosing",
    );
  });

  test("waits for the Snapshot the preview came with", () => {
    expect(view({ snapshot: host(), preview: { preview: PREVIEW, from: 5, at: 6 } }).kind).toBe(
      "turningOn",
    );
  });

  test("drops what a restarted Host never answered", () => {
    const owed = host({ on: true, choiceOwed: true }, true, 1);
    expect(view({ snapshot: owed, preview: { preview: PREVIEW, from: 8, at: 9 } }).kind).toBe(
      "owed",
    );
    expect(view({ snapshot: owed, chosen: { from: 8, at: 9 } }).kind).toBe("owed");
  });

  test("is syncing from the choice until the Host is done with it", () => {
    const owed = host({ on: true, choiceOwed: true });
    expect(view({ snapshot: owed, chosen: { from: 5, at: Infinity } }).kind).toBe("syncing");
    expect(
      view({ snapshot: host({ on: true, choiceOwed: true, running: true }) }).kind,
    ).toBe("syncing");
  });

  test("says syncing, in step or failed once on", () => {
    expect(view({ snapshot: host({ on: true, running: true, failure: "x" }) }).kind).toBe(
      "syncing",
    );
    expect(view({ snapshot: host({ on: true, lastSynced: 7 }) })).toEqual({
      kind: "inStep",
      lastSynced: 7,
    });
    expect(view({ snapshot: host({ on: true, failure: "No." }) })).toEqual({
      kind: "failed",
      failure: "No.",
    });
  });
});

describe("what it says", () => {
  test("before it is on: addresses, the key, and every device", () => {
    const text = addonSyncText(view({ snapshot: host() }), 0).join(" ");
    expect(text).toContain("addresses");
    expect(text).toContain("personal key");
    expect(text).toContain("every device");
  });

  test("a failure in the Host's own words", () => {
    const failed = view({ snapshot: host({ on: true, failure: "Stremio could not be reached." }) });
    expect(addonSyncText(failed, 0)).toContain("Stremio could not be reached.");
  });

  test("when it last synced", () => {
    const now = 1_000_000_000_000;
    expect(lastSyncedText(null, now)).toBe("Not synced since the app started.");
    expect(lastSyncedText(now - 20_000, now)).toBe("Last synced just now.");
    expect(lastSyncedText(now - 60_000, now)).toBe("Last synced 1 minute ago.");
    expect(lastSyncedText(now - 2 * 3_600_000, now)).toBe("Last synced 2 hours ago.");
    expect(lastSyncedText(now - 72 * 3_600_000, now)).toBe("Last synced 3 days ago.");
  });

  test("one sentence of its own for each notice reason", () => {
    const sentences = NOTICE_REASONS.map(noticeText);
    expect(NOTICE_REASONS).toHaveLength(8);
    expect(new Set(sentences).size).toBe(8);
    expect(sentences.every((sentence) => sentence.endsWith("."))).toBe(true);
  });
});

describe("the first-sync choice", () => {
  test("lists by name what comes in, goes out and is removed", () => {
    expect(choiceLists(PREVIEW).map((list) => list.names)).toEqual([
      ["Lantern Shelf"],
      ["Quiet Atlas"],
      ["Quiet Atlas", "Paper Boat"],
    ]);
  });

  test("says on the destructive answer how many it removes", () => {
    expect(choiceAnswers(PREVIEW).useAccount).toBe("Use the account's (removes 2)");
    expect(choiceAnswers({ ...PREVIEW, onlyHere: [] }).useAccount).toBe(
      "Use the account's (removes none)",
    );
  });
});

describe("the offer after a sign-in", () => {
  test("is made on a Host with no Addons that has not turned it on", () => {
    expect(offeredAfterSignIn(host())).toBe(true);
    expect(offeredAfterSignIn(host({ on: true }))).toBe(false);
    expect(offeredAfterSignIn(host({}, false))).toBe(false);
    expect(offeredAfterSignIn({ ...host(), addons: [{ id: "a" } as never] })).toBe(false);
    expect(offeredAfterSignIn(null)).toBe(false);
    const kid = { id: "p2", name: "Kid", hasPin: false, canManageAddons: false };
    expect(offeredAfterSignIn({ ...host(), openProfile: "p2", profiles: [kid] })).toBe(false);
  });
});

describe("the list under a sync", () => {
  test("keeps the row that had focus, or takes the one now in its place", () => {
    expect(rowAfterChange(["a", "b", "c"], ["c", "b", "a"], "a")).toBe("a");
    expect(rowAfterChange(["a", "b", "c"], ["a", "c"], "b")).toBe("c");
    expect(rowAfterChange(["a", "b"], ["a"], "b")).toBe("a");
    expect(rowAfterChange(["a"], [], "a")).toBeNull();
  });
});
