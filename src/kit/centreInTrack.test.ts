import { describe, expect, test } from "vitest";

import { centredScroll, cutEdges } from "./centreInTrack";

describe("the chosen item of a sideways strip", () => {
  const track = { clientWidth: 300, scrollWidth: 3000 };

  test("sits in the middle of the track", () => {
    expect(centredScroll(track, { left: 1500, width: 100 })).toBe(1400);
  });

  test("near either end, the strip stops at its end", () => {
    expect(centredScroll(track, { left: 0, width: 100 })).toBe(0);
    expect(centredScroll(track, { left: 2900, width: 100 })).toBe(2700);
  });

  test("a strip that fits does not scroll", () => {
    expect(centredScroll({ clientWidth: 300, scrollWidth: 300 }, { left: 200, width: 100 })).toBe(0);
  });
});

describe("which edges of a scrolling list are cut", () => {
  test.each([
    ["a list that fits", 0, 400, { above: false, below: false }],
    ["its top", 0, 900, { above: false, below: true }],
    ["its middle", 250, 900, { above: true, below: true }],
    ["its end, a fraction short", 499.6, 900, { above: true, below: false }],
  ])("at %s", (_, scrollTop, scrollHeight, edges) => {
    expect(cutEdges({ scrollTop, clientHeight: 400, scrollHeight })).toEqual(edges);
  });
});
