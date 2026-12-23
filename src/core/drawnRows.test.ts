import { describe, expect, it } from "vitest";

import { drawnRows, firstStreams, ROW_BATCH, ROWS_AHEAD, streamPlace } from "./drawnRows";
import type { AddonStreams, Stream } from "./wire";

const stream = (name: string): Stream => ({
  name,
  description: null,
  playback: { kind: "direct", url: `https://example.test/${name}` },
  filename: null,
  bingeGroup: null,
});

const group = (addon: string, count: number): AddonStreams => ({
  addon,
  streams: Array.from({ length: count }, (_, index) => stream(`${addon}-${index}`)),
  failure: null,
});

const sizes = (groups: AddonStreams[]) => groups.map((g) => [g.addon, g.streams.length]);

describe("drawnRows", () => {
  it("is as far as the list has grown", () => {
    expect(drawnRows(ROW_BATCH, -1)).toBe(ROW_BATCH);
  });

  it("reaches past a row that must be drawn, with the rows ahead of it", () => {
    expect(drawnRows(ROW_BATCH, 899)).toBe(900 + ROWS_AHEAD);
  });
});

describe("firstStreams", () => {
  const groups = [group("a", 3), group("down", 0), group("b", 4), group("c", 2), group("none", 0)];

  it("cuts across the groups, leaving out every group past the cut", () => {
    expect(sizes(firstStreams(groups, 5))).toEqual([
      ["a", 3],
      ["down", 0],
      ["b", 2],
    ]);
  });

  it("does not draw the head of a group it has no row for", () => {
    expect(sizes(firstStreams(groups, 3))).toEqual([
      ["a", 3],
      ["down", 0],
    ]);
  });

  it("keeps every group once every row is in", () => {
    expect(sizes(firstStreams(groups, 9))).toEqual(sizes(groups));
  });
});

describe("streamPlace", () => {
  const groups = [group("a", 3), group("b", 4)];

  it("counts a Stream's place through the groups before it", () => {
    expect(streamPlace(groups, (addon, s) => addon === "b" && s.name === "b-2")).toBe(5);
  });

  it("is -1 where none matches", () => {
    expect(streamPlace(groups, () => false)).toBe(-1);
  });
});
