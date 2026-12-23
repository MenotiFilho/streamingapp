/**
 * Search's *Best match* row as both clients read it (#449). It waits for all
 * three answers, or `BEST_MATCH_WAIT_MS` after the first, then shows what
 * matches; the rules are `bestMatch.ts`'s and this holds only the timer.
 */

import { useEffect, useRef, useSyncExternalStore } from "react";

import { linkedIdsOf, rankBestMatches, type BestCard, type SourceRow } from "../bestMatch";
import { searchReads } from "../search";
import type { Session } from "../session";
import type { Snapshot } from "../wire";

export const BEST_MATCH_WAIT_MS = 1500;

const NONE: readonly BestCard[] = [];

export function useBestMatch(
  session: Session,
  snapshot: Snapshot | null,
  query: string | null,
  /** Whether TMDB is asked at all; the rehearsal asks only the Catalogs. */
  tmdb = true,
): readonly BestCard[] {
  const catalogs = useSyncExternalStore(
    session.searchCatalogs.subscribe,
    session.searchCatalogs.getSnapshot,
  );
  const feeds = useSyncExternalStore(session.feeds.subscribe, session.feeds.getSnapshot);
  const shown = useSyncExternalStore(session.searchBest.subscribe, session.searchBest.getSnapshot);

  const answer = query === null ? undefined : catalogs.answers.get(query);
  const reads = query === null || !tmdb ? [] : searchReads(query);
  const tmdbRows = reads.map(({ key }) => ({
    row: feeds.rows.get(key),
    settled: feeds.rows.has(key) && !feeds.reading.has(key),
  }));
  const catalogSettled = answer !== undefined && !catalogs.reading.has(query ?? "");
  const answered = catalogSettled || tmdbRows.some(({ settled }) => settled);
  const settled = catalogSettled && tmdbRows.every((row) => row.settled);

  const rank = () => {
    if (query === null) {
      return NONE;
    }
    const rows: SourceRow[] = [
      ...(answer?.rows ?? []),
      ...tmdbRows.map(({ row }) => ({ addon: null, metas: row?.items ?? [] })),
    ];
    const links = linkedIdsOf([
      ...(snapshot?.watchProgress ?? []),
      ...(snapshot?.continueWatching ?? []),
    ]);
    return rankBestMatches(query, rows, links);
  };
  const latest = useRef(rank);
  latest.current = rank;

  const open = query !== null && shown.has(query);

  // Keyed on the query and not on the answers: a later one must not restart it.
  useEffect(() => {
    if (query === null || open || settled || !answered) {
      return;
    }
    const timer = setTimeout(
      () => session.searchBest.show(query, latest.current()),
      BEST_MATCH_WAIT_MS,
    );
    return () => clearTimeout(timer);
  }, [session, query, open, settled, answered]);

  useEffect(() => {
    if (query !== null && (open || settled)) {
      session.searchBest.show(query, latest.current());
    }
  }, [session, query, open, settled, answer, feeds, snapshot]);

  return (query === null ? undefined : shown.get(query)) ?? NONE;
}
