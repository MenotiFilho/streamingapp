/**
 * Where a Title page was left for another over it (#535). The page under is
 * unmounted, so Back draws it anew: what decides its height and its scroll is
 * kept here, by level.
 */

import { useLayoutEffect, useRef } from "react";

import type { Session } from "../core/session";

type Left = { top: number; season: number | null; rows: Record<string, number> };

const kept = new WeakMap<Session, Map<string, Left>>();

const rowsOf = (page: HTMLElement) =>
  [...page.querySelectorAll<HTMLElement>("[data-kept-scroll]")];

export function useTitleReturn(session: Session, levelId: string) {
  const page = useRef<HTMLElement>(null);
  const left = kept.get(session)?.get(levelId) ?? null;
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
    kept.get(session)?.delete(levelId);
  }, [session, levelId]);

  const leave = (season: number | null) => {
    const levels = kept.get(session) ?? new Map<string, Left>();
    const rows = Object.fromEntries(
      (page.current ? rowsOf(page.current) : []).map((row) => [
        row.dataset.keptScroll ?? "",
        row.scrollLeft,
      ]),
    );
    levels.set(levelId, { top: window.scrollY, season, rows });
    kept.set(session, levels);
  };

  return { page, season: returned.current?.season ?? null, leave };
}
