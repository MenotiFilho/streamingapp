import { describe, expect, test } from "vitest";

import { centredScroll } from "./centreInTrack";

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
