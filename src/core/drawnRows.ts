/**
 * How many rows of a long Streams list are drawn (#436): a first batch that
 * grows as focus or scroll nears its end. A rule of the list as it is, not of
 * when its Addons answered.
 */

import type { AddonStreams, Stream } from "./wire";

/** Rows drawn at first, and added each time the end comes near. */
export const ROW_BATCH = 60;

/** How many rows from the end focus counts as near it; more than a held key outruns. */
export const ROWS_AHEAD = 10;

/**
 * The rows to draw: as far as the list has `grown`, and past `anchor`, the
 * place of a row that must be there (-1 for none), so it is not at the edge.
 */
export function drawnRows(grown: number, anchor: number): number {
  return anchor < 0 ? grown : Math.max(grown, anchor + 1 + ROWS_AHEAD);
}

/**
 * The first `rows` Streams across the groups. A group past the cut is left out
 * whole, so no head or notice of its own stands where rows are still missing.
 */
export function firstStreams(groups: readonly AddonStreams[], rows: number): AddonStreams[] {
  const drawn: AddonStreams[] = [];
  let left = rows;
  for (const group of groups) {
    const streams = group.streams.slice(0, left);
    if (streams.length === 0 && group.streams.length > 0) {
      break;
    }
    drawn.push({ ...group, streams });
    if (streams.length < group.streams.length) {
      break;
    }
    left -= streams.length;
  }
  return drawn;
}

/** The place of the first matching Stream in the whole list, or -1. */
export function streamPlace(
  groups: readonly AddonStreams[],
  matches: (addon: string, stream: Stream) => boolean,
): number {
  let before = 0;
  for (const group of groups) {
    const at = group.streams.findIndex((stream) => matches(group.addon, stream));
    if (at >= 0) {
      return before + at;
    }
    before += group.streams.length;
  }
  return -1;
}
