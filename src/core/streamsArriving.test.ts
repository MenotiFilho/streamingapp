import { describe, expect, test } from "vitest";

import { arrivedGroups, settledGroups, waitingLine } from "./streamsArriving";
import type { AddonStreams, Stream } from "./wire";

const STREAM: Stream = {
  name: "A",
  description: null,
  playback: { kind: "direct", url: "https://example.test/a.mkv" },
  filename: null,
  bingeGroup: null,
};

const has = (addon: string): AddonStreams => ({ addon, streams: [STREAM], failure: null });
const empty = (addon: string): AddonStreams => ({ addon, streams: [], failure: null });
const failed = (addon: string): AddonStreams => ({
  addon,
  streams: [],
  failure: { kind: "fetch", detail: "no answer" },
});
const ids = (groups: AddonStreams[]) => groups.map((group) => group.addon);

describe("groups that arrive while other Addons are waited for", () => {
  test("go below the ones shown, whatever their configured place", () => {
    const shown = arrivedGroups([], [has("second")]);
    expect(ids(arrivedGroups(shown, [has("first")]))).toEqual(["second", "first"]);
  });

  test("an Addon that answered nothing or failed is not shown yet", () => {
    expect(arrivedGroups([], [empty("a"), failed("b")])).toEqual([]);
  });

  test("a group told twice is shown once, as the object first drawn", () => {
    const shown = arrivedGroups([], [has("a")]);
    const again = arrivedGroups(shown, [has("a")]);
    expect(again).toHaveLength(1);
    expect(again[0]).toBe(shown[0]);
  });
});

describe("the whole answer", () => {
  test("keeps what is shown where it is, then the rest, the silent ones last", () => {
    const shown = arrivedGroups([], [has("c")]);
    const settled = settledGroups(shown, [failed("a"), has("b"), has("c"), empty("d")]);
    expect(ids(settled)).toEqual(["c", "b", "a", "d"]);
    expect(settled[0]).toBe(shown[0]);
  });

  test("told all at once, is the configured order with the silent ones last", () => {
    expect(ids(settledGroups([], [empty("a"), has("b"), has("c")]))).toEqual(["b", "c", "a"]);
  });
});

test("the waiting line names the Addons, and says nothing when nobody is owed", () => {
  expect(waitingLine([])).toBeNull();
  expect(waitingLine(["One"])).toBe("Waiting for One");
  expect(waitingLine(["One", "Two", "Three"])).toBe("Waiting for One, Two and Three");
});
