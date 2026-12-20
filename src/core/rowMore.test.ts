import { describe, expect, test } from "vitest";

import { pressMore, rowMore, ROW_MORE_STEP, type RowReach } from "./rowMore";

const reach = (over: Partial<RowReach> = {}): RowReach => ({
  held: 100,
  shown: ROW_MORE_STEP,
  done: false,
  pageable: true,
  reading: false,
  failed: false,
  ...over,
});

describe("rowMore", () => {
  test("shows the cards asked for and ends in More while the Addon's page holds more", () => {
    expect(rowMore(reach())).toEqual({ visible: 20, card: { label: "More", busy: false } });
  });

  test("shows no more than it holds", () => {
    expect(rowMore(reach({ held: 12 })).visible).toBe(12);
  });

  test("a row that holds every card asks its next page, and is busy while it reads", () => {
    const all = reach({ held: 20 });
    expect(rowMore(all).card).toEqual({ label: "More", busy: false });
    expect(rowMore({ ...all, reading: true }).card).toEqual({ label: "More", busy: true });
  });

  test("has no card where nothing is left", () => {
    expect(rowMore(reach({ held: 20, done: true })).card).toBeNull();
    expect(rowMore(reach({ held: 20, pageable: false })).card).toBeNull();
    expect(rowMore(reach({ held: 0 })).card).toBeNull();
  });

  test("an unpageable row still offers the cards it holds back", () => {
    expect(rowMore(reach({ held: 45, pageable: false, done: true })).card).toEqual({
      label: "More",
      busy: false,
    });
  });

  test("a failed page turns the card into Try again and keeps the cards", () => {
    const failed = reach({ held: 20, failed: true });
    expect(rowMore(failed)).toEqual({ visible: 20, card: { label: "Try again", busy: false } });
  });

  test("cards held back come before a failed page is asked again", () => {
    expect(rowMore(reach({ failed: true })).card?.label).toBe("More");
  });

  test("a row with no limit shows everything it holds", () => {
    expect(rowMore(reach({ held: 40, shown: null })).visible).toBe(40);
  });
});

describe("pressMore", () => {
  test("reveals what is held, with no page asked", () => {
    expect(pressMore(reach())).toEqual({ kind: "reveal", shown: 40 });
  });

  test("reveals only up to what is held", () => {
    expect(pressMore(reach({ held: 30 }))).toEqual({ kind: "reveal", shown: 30 });
  });

  test("asks the next page once everything held is shown, aiming twenty on", () => {
    expect(pressMore(reach({ held: 20 }))).toEqual({ kind: "page", shown: 40 });
    expect(pressMore(reach({ held: 40, shown: 40, failed: true }))).toEqual({
      kind: "page",
      shown: 60,
    });
  });

  test("a row with no limit just asks", () => {
    expect(pressMore(reach({ held: 20, shown: null }))).toEqual({ kind: "page", shown: null });
  });

  test("does nothing while a page is on its way, and when the row is exhausted", () => {
    expect(pressMore(reach({ held: 20, reading: true }))).toEqual({ kind: "nothing" });
    expect(pressMore(reach({ held: 20, done: true }))).toEqual({ kind: "nothing" });
  });
});
