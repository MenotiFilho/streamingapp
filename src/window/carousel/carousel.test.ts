import { describe, expect, test } from "vitest";

import { DRAG_SLOP } from "../../core/input";
import {
  IDLE,
  arrowPlacement,
  arrowTarget,
  arrowsOffered,
  dragEnd,
  dragMove,
  dragPress,
  glideOwnsTrack,
  releaseVelocity,
  restStops,
  wheelScroll,
  type Drag,
} from "./carousel";

const MAX = 2000;
const CARDS = [0, 250, 500, 750, 1000, 1250, 1500, 1750, 2100, 2400];
const STOPS = restStops(CARDS, MAX);

function press(x = 500, y = 100, scrollLeft = 600): Drag {
  return dragPress({ pointerType: "mouse", button: 0 }, { x, y, scrollLeft });
}

/** Drag from a press through the points, one every 16ms, returning the drag and the last offset. */
function drag(from: Drag, points: [number, number][], start = 0, max = MAX) {
  let state = from;
  let t = start;
  let scrollLeft: number | null = null;
  for (const [x, y] of points) {
    t += 16;
    const move = dragMove(state, { x, y, t }, max);
    state = move.drag;
    scrollLeft = move.scrollLeft ?? scrollLeft;
  }
  return { state, scrollLeft, t };
}

describe("restStops", () => {
  test("rests at each card and at the end, never past it", () => {
    expect(STOPS).toEqual([0, 250, 500, 750, 1000, 1250, 1500, 1750, 2000]);
  });

  test("a track that does not overflow rests at its start only", () => {
    expect(restStops([0, 200], 0)).toEqual([0]);
  });
});

describe("a press", () => {
  test("only the primary button of a mouse starts a drag", () => {
    expect(dragPress({ pointerType: "touch", button: 0 }, { x: 1, y: 1, scrollLeft: 0 })).toBe(IDLE);
    expect(dragPress({ pointerType: "pen", button: 0 }, { x: 1, y: 1, scrollLeft: 0 })).toBe(IDLE);
    expect(dragPress({ pointerType: "mouse", button: 2 }, { x: 1, y: 1, scrollLeft: 0 })).toBe(IDLE);
  });

  test("within the slop it is still a press: nothing moves, nothing is taken", () => {
    const move = dragMove(press(), { x: 500 + DRAG_SLOP, y: 100, t: 16 }, MAX);
    expect(move.drag.phase).toBe("pressed");
    expect(move.scrollLeft).toBeNull();
    expect(move.capture).toBe(false);
  });

  test("past the slop and sideways it takes the pointer and scrolls from the press", () => {
    const move = dragMove(press(500, 100, 600), { x: 460, y: 104, t: 16 }, MAX);
    expect(move.drag.phase).toBe("dragging");
    expect(move.capture).toBe(true);
    expect(move.scrollLeft).toBe(640);
  });

  test("past the slop and mostly up or down it is left to the page", () => {
    const move = dragMove(press(), { x: 505, y: 140, t: 16 }, MAX);
    expect(move.drag.phase).toBe("declined");
    expect(move.capture).toBe(false);
    const later = dragMove(move.drag, { x: 300, y: 140, t: 32 }, MAX);
    expect(later.scrollLeft).toBeNull();
    expect(dragEnd(later.drag, { t: 48, scrollLeft: 600 }, STOPS).dragged).toBe(false);
  });

  test("the track follows the pointer and stops at its ends", () => {
    const begun = drag(press(500, 100, 600), [[490, 100]]);
    expect(drag(begun.state, [[0, 100]], begun.t).scrollLeft).toBe(1100);
    expect(drag(begun.state, [[5000, 100]], begun.t).scrollLeft).toBe(0);
    expect(drag(begun.state, [[0, 100]], begun.t, 800).scrollLeft).toBe(800);
  });

  test("a press that is released unmoved is not a drag", () => {
    expect(dragEnd(press(), { t: 50, scrollLeft: 600 }, STOPS)).toEqual({
      dragged: false,
      settleAt: null,
    });
  });

  test("a drag out and back is a drag, wherever it ends", () => {
    const out = drag(press(500, 100, 600), [[450, 100], [400, 100], [450, 100], [500, 100]]);
    const end = dragEnd(out.state, { t: out.t + 200, scrollLeft: 600 }, STOPS);
    expect(end.dragged).toBe(true);
  });
});

describe("a release", () => {
  test("set down slowly it settles on the nearest card", () => {
    const moved = drag(press(500, 100, 600), [[480, 100], [380, 100]]);
    // 100px dragged: 700, then at rest for longer than a fling's last gasp.
    const end = dragEnd(moved.state, { t: moved.t + 300, scrollLeft: 700 }, STOPS);
    expect(end).toEqual({ dragged: true, settleAt: 750 });
  });

  test("a fling carries on to a card ahead of it", () => {
    // 600px in 96ms towards the start of the row: finger rightwards.
    const moved = drag(press(100, 100, 1500), [[160, 100], [260, 100], [360, 100], [460, 100], [560, 100], [700, 100]]);
    const velocity = releaseVelocity(
      (moved.state as Extract<Drag, { phase: "dragging" }>).samples,
      moved.t + 4,
    );
    expect(velocity).toBeLessThan(-1);
    const end = dragEnd(moved.state, { t: moved.t + 4, scrollLeft: 900 }, STOPS);
    expect(end.settleAt).toBeLessThan(900);
    expect(STOPS).toContain(end.settleAt);
  });

  test("a fling is not carried past the ends", () => {
    const moved = drag(press(900, 100, 100), [[800, 100], [600, 100], [300, 100], [0, 100]]);
    const end = dragEnd(moved.state, { t: moved.t + 4, scrollLeft: 1000 }, STOPS);
    expect(end.settleAt).toBeLessThanOrEqual(MAX);
  });

  test("a pointer that waited before it lifted throws nothing", () => {
    const moved = drag(press(900, 100, 100), [[800, 100], [600, 100], [300, 100]]);
    const samples = (moved.state as Extract<Drag, { phase: "dragging" }>).samples;
    expect(releaseVelocity(samples, moved.t + 500)).toBe(0);
    expect(releaseVelocity([], 10)).toBe(0);
  });
});

describe("arrows", () => {
  const track = { scrollLeft: 600, clientWidth: 1000, scrollWidth: 3000 };

  test("one for each way the track can go", () => {
    expect(arrowsOffered(track, "pointer")).toEqual({ start: true, end: true });
    expect(arrowsOffered({ ...track, scrollLeft: 0 }, "pointer")).toEqual({
      start: false,
      end: true,
    });
    expect(arrowsOffered({ ...track, scrollLeft: 2000 }, "pointer")).toEqual({
      start: true,
      end: false,
    });
  });

  test("a track that fits has none, and a fraction short of an end counts as at it", () => {
    expect(arrowsOffered({ scrollLeft: 0, clientWidth: 1000, scrollWidth: 1000 }, "pointer")).toEqual({
      start: false,
      end: false,
    });
    expect(arrowsOffered({ ...track, scrollLeft: 1999.4 }, "pointer").end).toBe(false);
  });

  test("navigation modality offers none", () => {
    expect(arrowsOffered(track, "navigation")).toEqual({ start: false, end: false });
  });

  test("a press goes one screenful, on a card", () => {
    expect(arrowTarget(0, "end", 1000, STOPS)).toBe(1000);
    expect(arrowTarget(1000, "end", 900, STOPS)).toBe(1750);
    expect(arrowTarget(1000, "start", 900, STOPS)).toBe(250);
  });

  test("a press always moves, even when a card is wider than the screenful", () => {
    expect(arrowTarget(0, "end", 100, STOPS)).toBe(250);
    expect(arrowTarget(1500, "start", 100, STOPS)).toBe(1250);
  });

  test("the last press lands on the end, and none is left to press there", () => {
    expect(arrowTarget(1500, "end", 1000, STOPS)).toBe(2000);
    expect(arrowTarget(2000, "end", 1000, STOPS)).toBe(2000);
    expect(arrowTarget(250, "start", 1000, STOPS)).toBe(0);
  });
});

describe("where the arrows sit", () => {
  const input = {
    carousel: { left: 0, top: 100, right: 1920, bottom: 500 },
    track: { left: 0, top: 100, right: 1920, bottom: 500 },
    card: { left: 168, top: 124, right: 376, bottom: 436 },
    viewportWidth: 1920,
    strip: 120,
    gap: 8,
    size: 56,
  };

  test("the left one clears the rail's hover strip", () => {
    expect(arrowPlacement(input).left).toBeGreaterThanOrEqual(120);
  });

  test("they sit level with the middle of the first card, inside the right edge", () => {
    const placed = arrowPlacement(input);
    expect(placed.top).toBe(280 - 28 - 100);
    expect(placed.right + 56).toBeLessThanOrEqual(1920 - 8);
  });

  test("a track that starts right of the strip keeps to its own edge", () => {
    const placed = arrowPlacement({
      ...input,
      carousel: { ...input.carousel, left: 300 },
      track: { ...input.track, left: 300 },
    });
    expect(placed.left).toBe(8);
  });

  test("a track wider than the window stops at the window's edge", () => {
    const placed = arrowPlacement({
      ...input,
      track: { ...input.track, right: 2400 },
    });
    expect(placed.right + 56).toBe(1920 - 8);
  });

  test("with no card it centres on the track", () => {
    expect(arrowPlacement({ ...input, card: null }).top).toBe(300 - 28 - 100);
  });
});

describe("the wheel", () => {
  const wheel = (deltaX: number, deltaY: number, shiftKey = false, deltaMode = 0) => ({
    deltaX,
    deltaY,
    deltaMode,
    shiftKey,
  });

  test("a plain vertical wheel is the page's", () => {
    expect(wheelScroll(wheel(0, 120), 1000)).toBeNull();
    expect(wheelScroll(wheel(3, 120), 1000)).toBeNull();
  });

  test("shift+wheel scrolls the row, as deltaY or as deltaX", () => {
    expect(wheelScroll(wheel(0, 120, true), 1000)).toBe(120);
    expect(wheelScroll(wheel(120, 0, true), 1000)).toBe(120);
    expect(wheelScroll(wheel(0, -120, true), 1000)).toBe(-120);
  });

  test("a sideways gesture scrolls the row without a key", () => {
    expect(wheelScroll(wheel(-40, 6), 1000)).toBe(-40);
  });

  test("notches in lines and pages are read as pixels", () => {
    expect(wheelScroll(wheel(0, 3, true, 1), 1000)).toBe(120);
    expect(wheelScroll(wheel(0, 1, true, 2), 1000)).toBe(1000);
  });

  test("a nothing-delta moves nothing", () => {
    expect(wheelScroll(wheel(0, 0, true), 1000)).toBeNull();
  });
});

describe("a glide something else took over", () => {
  test("it owns the track while the track is where it left it", () => {
    expect(glideOwnsTrack(500, 500.4)).toBe(true);
    expect(glideOwnsTrack(500, 380)).toBe(false);
  });
});
