/**
 * The part of a Streams list that is drawn, and the ref that grows it as focus
 * or scroll nears its end (#436). The rule is `core/drawnRows`; the watching is
 * the grid's own (`useGridEnd`), a row counting as one of its cards.
 */

import { useState } from "react";

import { drawnRows, firstStreams, ROW_BATCH, ROWS_AHEAD, streamPlace } from "../drawnRows";
import type { AddonStreams, Stream } from "../wire";
import { useGridEnd } from "./useGridEnd";

export function useDrawnStreams(
  groups: readonly AddonStreams[],
  /** Which list this is; another one starts again from its top. */
  list: string | null,
  /** The Stream that must be drawn wherever it stands: the one playing. */
  isAnchor: (addon: string, stream: Stream) => boolean,
) {
  const [held, setHeld] = useState({ list, rows: ROW_BATCH });
  // What was drawn stays drawn: after Stop the anchor goes, its row does not.
  const rows = drawnRows(held.list === list ? held.rows : ROW_BATCH, streamPlace(groups, isAnchor));
  if (held.list !== list || held.rows !== rows) {
    setHeld({ list, rows });
  }

  const total = groups.reduce((sum, group) => sum + group.streams.length, 0);
  const count = Math.min(rows, total);
  const ref = useGridEnd({
    count,
    page: { done: count >= total, failure: null },
    reading: false,
    ahead: ROWS_AHEAD,
    onReach: () => setHeld((now) => ({ ...now, rows: now.rows + ROW_BATCH })),
  });

  return { ref, groups: firstStreams(groups, rows) };
}
