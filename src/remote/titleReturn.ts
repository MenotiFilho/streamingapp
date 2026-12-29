/**
 * Where a Title page was left for another over it (#535). The page under is
 * unmounted, so Back draws it anew: what decides its height and its scroll is
 * kept here, by level.
 */

import { useLayoutEffect, useRef } from "react";

import type { Session } from "../core/session";

type Left = { top: number; season: number | null; rows: Record<string, number> };

const kept = new WeakMap<Session, { person: number; levels: Map<string, Left> }>();

/** Level ids start over with the next profile, so what was left is one person's. */
function levelsOf(session: Session): Map<string, Left> {
  const { person } = session.getState();
  let held = kept.get(session);
  if (held?.person !== person) {
    held = { person, levels: new Map() };
    kept.set(session, held);
  }
  return held.levels;
}

const rowsOf = (page: HTMLElement) =>
  [...page.querySelectorAll<HTMLElement>("[data-kept-scroll]")];

export function useTitleReturn(session: Session, levelId: string) {
  const page = useRef<HTMLElement>(null);
  const left = levelsOf(session).get(levelId) ?? null;
  const returned = useRef(left);

  useLayoutEffect(() => {
    const was = returned.current;
    if (!was || !page.current) {
      // The page scrolls the window, and the last one's offset may still be on it.
      window.scrollTo(0, 0);
      return;
    }
    for (const row of rowsOf(page.current)) {
      row.scrollLeft = was.rows[row.dataset.keptScroll ?? ""] ?? 0;
    }
    window.scrollTo(0, was.top);
    levelsOf(session).delete(levelId);
  }, [session, levelId]);

  const leave = (season: number | null) => {
    const rows = Object.fromEntries(
      (page.current ? rowsOf(page.current) : []).map((row) => [
        row.dataset.keptScroll ?? "",
        row.scrollLeft,
      ]),
    );
    levelsOf(session).set(levelId, { top: window.scrollY, season, rows });
  };

  return { page, season: returned.current?.season ?? null, leave };
}
