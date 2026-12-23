/**
 * The carousel's decisions: how a sideways track answers a mouse drag, a fling,
 * an arrow and the wheel (#411).
 *
 * Every number the track's `scrollLeft` is asked to take is decided here and
 * the DOM half (`Carousel.tsx`) only feeds it measurements and writes the
 * answer. The track keeps its own scroll: `reveal.ts` and the D-pad write the
 * same property, which is why nothing here moves a transform.
 */

import { DRAG_SLOP } from "../../core/input";

/** Where a track can rest: scroll offsets with a card at the leading margin, ascending. */
export type Stops = readonly number[];

/** The scroll offsets one track can take, from its measurements. */
export type TrackScroll = {
  scrollLeft: number;
  clientWidth: number;
  scrollWidth: number;
};

/** The farthest a track scrolls. */
export function maxScroll({ clientWidth, scrollWidth }: Omit<TrackScroll, "scrollLeft">): number {
  return Math.max(0, scrollWidth - clientWidth);
}

function clamp(value: number, max: number): number {
  return Math.min(Math.max(value, 0), max);
}

/**
 * The offsets a track comes to rest at: each card's own, then the end of the
 * track, so the last cards are reachable even when no card can reach the
 * leading margin. Offsets past the end collapse into it.
 */
export function restStops(cardOffsets: readonly number[], max: number): Stops {
  const stops = new Set<number>([0]);
  for (const offset of cardOffsets) {
    if (offset > 0 && offset < max) {
      stops.add(Math.round(offset));
    }
  }
  if (max > 0) {
    stops.add(Math.round(max));
  }
  return [...stops].sort((a, b) => a - b);
}

function nearest(target: number, stops: Stops): number {
  let best = stops[0] ?? 0;
  for (const stop of stops) {
    if (Math.abs(stop - target) < Math.abs(best - target)) {
      best = stop;
    }
  }
  return best;
}

// ---------------------------------------------------------------------------
// Drag
// ---------------------------------------------------------------------------

/** A pointer position and when it was seen, in ms. */
export type Sample = { x: number; t: number };

/**
 * Where a press on a track stands. `pressed` has not moved far enough to be
 * anything; `dragging` has taken the pointer; `declined` moved mostly across
 * and belongs to the page.
 */
export type Drag =
  | { phase: "idle" }
  | { phase: "pressed"; x: number; y: number; scrollLeft: number }
  | { phase: "dragging"; x: number; scrollLeft: number; samples: readonly Sample[] }
  | { phase: "declined" };

export const IDLE: Drag = { phase: "idle" };

/** How long the finger's last moves speak for its speed, in ms. */
export const VELOCITY_WINDOW_MS = 100;

/** Stopped for this long before the release, and the release throws nothing. */
export const REST_BEFORE_RELEASE_MS = 80;

/** Slower than this (px/ms) is a placement, not a fling; it only settles. */
export const FLING_MIN = 0.15;

/** How far ahead of the release a fling looks for its card, in ms of speed. */
export const GLIDE_REACH_MS = 320;

/** Drag a mouse press: only the primary button of a mouse starts one. */
export function dragPress(
  event: { pointerType: string; button: number },
  at: { x: number; y: number; scrollLeft: number },
): Drag {
  if (event.pointerType !== "mouse" || event.button !== 0) {
    return IDLE;
  }
  return { phase: "pressed", ...at };
}

export type DragMove = {
  drag: Drag;
  /** The track's new offset, or null when it stays. */
  scrollLeft: number | null;
  /** Whether the track takes the pointer now: the move just became a drag. */
  capture: boolean;
};

/**
 * One pointer move. The press becomes a drag once it passes the slop and is
 * mostly sideways; one that goes up or down first is left to the page, so a
 * scroll that starts on a card never grabs the row.
 */
export function dragMove(
  drag: Drag,
  at: { x: number; y: number; t: number },
  max: number,
): DragMove {
  if (drag.phase === "pressed") {
    const dx = at.x - drag.x;
    const dy = at.y - drag.y;
    if (Math.hypot(dx, dy) <= DRAG_SLOP) {
      return { drag, scrollLeft: null, capture: false };
    }
    if (Math.abs(dx) <= Math.abs(dy)) {
      return { drag: { phase: "declined" }, scrollLeft: null, capture: false };
    }
    // The origin is the press, not the point the slop was passed at, so the
    // row does not jump by the slop when it takes hold.
    return {
      drag: {
        phase: "dragging",
        x: drag.x,
        scrollLeft: drag.scrollLeft,
        samples: [{ x: at.x, t: at.t }],
      },
      scrollLeft: clamp(drag.scrollLeft - dx, max),
      capture: true,
    };
  }
  if (drag.phase === "dragging") {
    return {
      drag: {
        ...drag,
        samples: [...drag.samples, { x: at.x, t: at.t }].filter(
          (sample) => at.t - sample.t <= VELOCITY_WINDOW_MS,
        ),
      },
      scrollLeft: clamp(drag.scrollLeft - (at.x - drag.x), max),
      capture: false,
    };
  }
  return { drag, scrollLeft: null, capture: false };
}

/**
 * How fast the track was moving at the release, in px/ms of scroll offset
 * (positive is towards the end). A pointer that stopped before it lifted
 * throws nothing.
 */
export function releaseVelocity(samples: readonly Sample[], now: number): number {
  const last = samples.at(-1);
  if (!last || now - last.t > REST_BEFORE_RELEASE_MS) {
    return 0;
  }
  const recent = samples.filter((sample) => last.t - sample.t <= VELOCITY_WINDOW_MS);
  const first = recent[0];
  if (!first || last.t === first.t) {
    return 0;
  }
  return -(last.x - first.x) / (last.t - first.t);
}

export type DragEnd = {
  /** Whether the press was a drag, and so whether the click after it is its own. */
  dragged: boolean;
  /** Where the track settles, or null when it was not dragged. */
  settleAt: number | null;
};

/**
 * A release. A drag settles with a card at the leading margin: the nearest to
 * where a fling would carry it, or to where it stands when it was only set
 * down.
 */
export function dragEnd(
  drag: Drag,
  at: { t: number; scrollLeft: number },
  stops: Stops,
): DragEnd {
  if (drag.phase !== "dragging") {
    return { dragged: false, settleAt: null };
  }
  const velocity = releaseVelocity(drag.samples, at.t);
  const reach = Math.abs(velocity) < FLING_MIN ? 0 : velocity * GLIDE_REACH_MS;
  return { dragged: true, settleAt: nearest(at.scrollLeft + reach, stops) };
}

// ---------------------------------------------------------------------------
// Arrows
// ---------------------------------------------------------------------------

/** Within this many px of an end counts as at it; scroll offsets can be fractional. */
export const EDGE_EPSILON = 2;

export type ArrowEdges = { start: boolean; end: boolean };

/**
 * Which arrows a track offers: one for each way it can still go, and none in
 * navigation modality, where the D-pad and the keys are the way along and the
 * pointer is not.
 */
export function arrowsOffered(
  track: TrackScroll,
  modality: "pointer" | "navigation",
): ArrowEdges {
  if (modality === "navigation") {
    return { start: false, end: false };
  }
  const max = maxScroll(track);
  return {
    start: track.scrollLeft > EDGE_EPSILON,
    end: max - track.scrollLeft > EDGE_EPSILON,
  };
}

/**
 * Where an arrow's press takes a track: one screenful, on a card. Forwards it
 * is the last stop within a screenful; if none is that far it is the next one,
 * so a press always moves.
 */
export function arrowTarget(
  from: number,
  direction: "start" | "end",
  screenful: number,
  stops: Stops,
): number {
  if (direction === "end") {
    const ahead = stops.filter((stop) => stop > from + EDGE_EPSILON);
    const within = ahead.filter((stop) => stop <= from + screenful);
    return within.at(-1) ?? ahead[0] ?? from;
  }
  const behind = stops.filter((stop) => stop < from - EDGE_EPSILON);
  const within = behind.filter((stop) => stop >= from - screenful);
  return within[0] ?? behind.at(-1) ?? from;
}

/** A rectangle in client coordinates. */
export type Box = { left: number; top: number; right: number; bottom: number };

/** The arrows' offsets within the carousel's box, in px. */
export type ArrowPlacement = { left: number; right: number; top: number };

/**
 * Where the two arrows sit, as offsets within the carousel's own box: vertically
 * level with the middle of the first card, horizontally just inside the
 * track's visible edges. The left one also clears the nav rail's collapsed
 * strip, which opens the rail under a pointer: an arrow there would be
 * unreachable without opening it.
 */
export function arrowPlacement(input: {
  carousel: Box;
  track: Box;
  card: Box | null;
  viewportWidth: number;
  strip: number;
  gap: number;
  size: number;
}): ArrowPlacement {
  const { carousel, track, card, viewportWidth, strip, gap, size } = input;
  const leftEdge = Math.max(track.left, strip) + gap;
  const rightEdge = Math.min(track.right, viewportWidth) - gap - size;
  const box = card ?? track;
  const middle = (box.top + box.bottom) / 2;
  return {
    left: leftEdge - carousel.left,
    right: Math.max(leftEdge, rightEdge) - carousel.left,
    top: middle - size / 2 - carousel.top,
  };
}

// ---------------------------------------------------------------------------
// Wheel
// ---------------------------------------------------------------------------

/** What a wheel notch reads as, per `WheelEvent.deltaMode`. */
const LINE_PX = 40;

/**
 * How far a wheel event moves a track sideways, or null when it is the page's.
 * A sideways gesture (more across than down) and Shift+wheel are the track's;
 * a plain vertical wheel keeps scrolling the page.
 */
export function wheelScroll(
  event: { deltaX: number; deltaY: number; deltaMode: number; shiftKey: boolean },
  pageWidth: number,
): number | null {
  const unit = event.deltaMode === 1 ? LINE_PX : event.deltaMode === 2 ? pageWidth : 1;
  const across = Math.abs(event.deltaX) > Math.abs(event.deltaY);
  if (across) {
    return event.deltaX * unit;
  }
  if (event.shiftKey && event.deltaY !== 0) {
    return event.deltaY * unit;
  }
  return null;
}

// ---------------------------------------------------------------------------
// A glide that something else has taken over
// ---------------------------------------------------------------------------

/**
 * Whether the track is where the glide last put it. A reveal, a wheel notch or
 * the browser's own scroll writes `scrollLeft` too, and a glide that keeps
 * writing would drag the track back from where focus took it.
 */
export function glideOwnsTrack(written: number, scrollLeft: number): boolean {
  return Math.abs(scrollLeft - written) <= EDGE_EPSILON;
}

// ---------------------------------------------------------------------------
// A row following focus (#487)
// ---------------------------------------------------------------------------

/**
 * Whether a reveal glides or places the row at once. A move in a direction
 * glides. Any other reveal glides only in a row that has already shown a card
 * (*More*): a row just drawn, or come back to, is placed.
 */
export function revealGlides(walked: boolean, shownBefore: boolean): boolean {
  return walked || shownBefore;
}

/**
 * Where a glide that replaces a running one starts from. Presses faster than
 * the spring would leave the row further behind each time and the focused card
 * off screen, so it is never more than `reach` short of where it is going.
 */
export function glideFrom(scrollLeft: number, to: number, reach: number): number {
  return Math.min(Math.max(scrollLeft, to - reach), to + reach);
}
