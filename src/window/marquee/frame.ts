import type { Transition } from "motion/react";

import { fade } from "../../kit/motion";
import { marqueeUnitPx } from "../../core/marqueeLayout";
import { SETTINGS_LEVEL_PREFIX } from "../../core/settingsRegister";
import { DEFAULT_RULES, type Rules } from "../focus";
import type { Destination, ShellLevel } from "../navigation";

/**
 * Marquee frame decisions, kept out of the drawing (ADR-0032).
 *
 * Uses Marquee's own motion presets (`src/kit/motion.ts`) reading
 * `--mq-motion-*` tokens. Under reduced motion, movement snaps (`{ duration: 0 }`)
 * while opacity keeps the one fade (`ADR-0031 §5`).
 */

/** Base cross-fade duration on a destination switch (`docs/design-system.md` §6). */
export const DESTINATION_FADE_SECONDS = 0.24;

export function destinationTransition(): Transition {
  return { duration: DESTINATION_FADE_SECONDS, ease: fade().ease };
}

/** How far a pushed overlay enters from the trailing edge, in px. */
export const LEVEL_PUSH_PX = 24;

/** Which levels enter from the trailing edge; the player and popovers do not. */
export function levelPushed(kind: ShellLevel["kind"]): boolean {
  return kind === "overlay";
}

/** How far an OSD popover rises from its anchor, in px. */
export const POPOVER_RISE_PX = 14;

/** Which levels rise from their anchor. */
export function levelRises(kind: ShellLevel["kind"]): boolean {
  return kind === "popover";
}

/** Whether a level is a Settings sub-level that keeps the nav rail live beside it. */
export function isSettingsLeaf(level: Pick<ShellLevel, "id"> | null | undefined): boolean {
  return level?.id.startsWith(SETTINGS_LEVEL_PREFIX) ?? false;
}

/** Top offset of the Home rows viewport in following mode, in reference units (`marquee.css`). */
export const FOLLOWING_ROWS_TOP_U = 480;

/** Top offset of the Home rows in rotating/page mode, in reference units (`marquee.css`). */
export const ROTATING_ROWS_TOP_U = 636;

/** Distance in reference units between rotating (636u) and following (480u) row tops. */
export const HERO_ROWS_SHIFT_U = ROTATING_ROWS_TOP_U - FOLLOWING_ROWS_TOP_U;

/**
 * Compute `.mq-home.scrollTop` when returning from navigation mode to the
 * pointer page layout so visible rows keep their viewport Y without jumping.
 */
export function pageScrollTopFromNavigation(params: {
  hasHeroStage: boolean;
  rowsScrollTop: number;
  rowsShift: number;
  unitPx: number;
}): number {
  const rowsScrollTop = Math.max(0, params.rowsScrollTop);
  if (!params.hasHeroStage) {
    return rowsScrollTop;
  }
  const shift = Math.max(0, Math.min(1, params.rowsShift));
  return Math.max(0, rowsScrollTop + HERO_ROWS_SHIFT_U * params.unitPx * (1 - shift));
}

/**
 * Compute `.mq-home-rows.scrollTop` when switching from pointer page layout
 * into navigation modality, inverting `pageScrollTopFromNavigation` when
 * following mode shifts the rows viewport up by `HERO_ROWS_SHIFT_U`.
 */
export function navigationScrollTopFromPage(params: {
  hasHeroStage: boolean;
  homeScrollTop: number;
  following: boolean;
  unitPx: number;
}): number {
  const homeScrollTop = Math.max(0, params.homeScrollTop);
  if (!params.hasHeroStage || !params.following) {
    return homeScrollTop;
  }
  return Math.max(0, homeScrollTop - HERO_ROWS_SHIFT_U * params.unitPx);
}

/**
 * Compute the initial `--mq-rows-shift` (`1` = rotating y=636u, `0` = following y=480u)
 * when switching from pointer page layout to navigation so the visible rows stay
 * aligned at frame 0 without jumping.
 */
export function navigationRowsShiftFromPage(params: {
  hasHeroStage: boolean;
  homeScrollTop: number;
  following: boolean;
  unitPx: number;
}): number {
  if (!params.hasHeroStage || !params.following) {
    return 1;
  }
  const shiftPx = HERO_ROWS_SHIFT_U * params.unitPx;
  if (shiftPx <= 0) {
    return 0;
  }
  const homeScrollTop = Math.max(0, params.homeScrollTop);
  return Math.max(0, Math.min(1, 1 - homeScrollTop / shiftPx));
}

/** Reference-frame unit `--mq-u` in CSS pixels (`tokens.css`). */
export { marqueeUnitPx };

/**
 * Settled height of `.mq-home-rows` in `following` mode, so a `rotating` ->
 * `following` scroll clamp uses the `600u` destination viewport rather than
 * the mid-transition `444u` rotating height.
 */
export function followingRowsViewportHeight(params: {
  hasHeroStage: boolean;
  homeHeight: number;
  portClientHeight: number;
  unitPx: number;
}): number {
  if (!params.hasHeroStage || params.homeHeight <= 0) {
    return params.portClientHeight;
  }
  return Math.max(0, params.homeHeight - FOLLOWING_ROWS_TOP_U * params.unitPx);
}

/**
 * How much of a Home row is drawn once it has risen `risen` past where rows
 * rest: it is gone by the end of the `band` above (#492).
 */
export function rowOpacity(risen: number, band: number): number {
  return band > 0 ? 1 - Math.max(0, Math.min(1, risen / band)) : 1;
}

/**
 * The rows whose drawn opacity is not the one asked for, from every row's place
 * read beforehand, so nothing is written between two reads of the layout.
 */
export function rowFades(
  scrollTop: number,
  band: number,
  rows: ReadonlyArray<{ top: number; said: string }>,
): { index: number; opacity: string }[] {
  return rows.flatMap(({ top, said }, index) => {
    const opacity = rowOpacity(scrollTop - (top - band), band);
    const next = opacity < 1 ? String(opacity) : "";
    return next === said ? [] : [{ index, opacity: next }];
  });
}

/** Clamp the Home rows vertical scroll target to `[0, scrollHeight - viewportHeight]`. */
export function clampRowsScrollTop(params: {
  focusedRowId: string | null;
  rowOffsetTop: number;
  scrollHeight: number;
  viewportHeight: number;
}): number {
  if (params.focusedRowId === null) {
    return 0;
  }
  const maxScroll = Math.max(0, params.scrollHeight - params.viewportHeight);
  return Math.max(0, Math.min(params.rowOffsetTop, maxScroll));
}

/** What Back does at a page's root, once the page has no step of its own (#491). */
export type RootBack = "rail" | "home" | "stay";

/**
 * Out of the page to the rail, then to Home, and never out of the app. The rail
 * is a step only while focus is shown: a pointer has none to move (ADR-0037).
 */
export function rootBack({
  destination,
  onRail,
  focusShown,
}: {
  destination: Destination;
  onRail: boolean;
  focusShown: boolean;
}): RootBack {
  if (focusShown && !onRail) {
    return "rail";
  }
  return destination === "home" ? "stay" : "home";
}

/**
 * Marquee's spatial-focus edge rules:
 * - Right from the rail returns to the last content control (or the first when none).
 * - Left/Right from WindowChrome enters the first content control.
 * - Entering a row from outside a row starts at its first card.
 */
export const MARQUEE_RULES: Rules = {
  ...DEFAULT_RULES,
  railExit: "last",
  chromeExit: "hero",
  rowEntry: "first",
};
