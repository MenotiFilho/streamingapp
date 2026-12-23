import { describe, expect, test } from "vitest";

import { heldSeekStep, heldSeekTarget } from "./seek";

describe("the step of a held seek", () => {
  test.each([
    [0, 10],
    [6, 10],
    [7, 30],
    [15, 30],
    [16, 60],
    [37, 60],
    [38, 300],
    [500, 300],
  ])("repeat %i moves %i s", (repeats, seconds) => {
    expect(heldSeekStep(repeats)).toBe(seconds);
  });

  // At the pad's cadence a repeat comes 400 ms in, then every 160 ms.
  test("crosses a two-hour film in roughly ten seconds of holding", () => {
    let at = 0;
    let repeats = 0;
    while (at < 7200) {
      at = heldSeekTarget(at, 1, repeats, 7200 + 30);
      repeats += 1;
    }
    const heldMs = 400 + (repeats - 2) * 160;
    expect(heldMs).toBeGreaterThan(8000);
    expect(heldMs).toBeLessThan(11000);
  });
});

describe("where a held seek lands", () => {
  test("a press moves ten seconds either way", () => {
    expect(heldSeekTarget(100, 1, 0, 3000)).toBe(110);
    expect(heldSeekTarget(100, -1, 0, 3000)).toBe(90);
  });

  test("clamps at the start and never wraps", () => {
    expect(heldSeekTarget(4, -1, 0, 3000)).toBe(0);
    expect(heldSeekTarget(100, -1, 40, 3000)).toBe(0);
    expect(heldSeekTarget(0, -1, 40, 3000)).toBe(0);
  });

  test("a grown step stops short of the end, so holding never finishes the Stream", () => {
    expect(heldSeekTarget(2900, 1, 40, 3000)).toBe(2970);
    expect(heldSeekTarget(2970, 1, 41, 3000)).toBe(2970);
  });

  test("a hold that begins inside the last half minute does not move back", () => {
    expect(heldSeekTarget(2990, 1, 3, 3000)).toBe(2990);
    expect(heldSeekTarget(5, 1, 3, 20)).toBe(5);
  });

  test("a single press keeps the whole Stream in reach", () => {
    expect(heldSeekTarget(2995, 1, 0, 3000)).toBe(3000);
  });
});
