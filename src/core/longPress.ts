/**
 * A finger held still on a card (#457). The DOM half is
 * `src/core/react/useLongPress.ts`.
 */

import { DRAG_SLOP } from "./input";

export const LONG_PRESS_MS = 500;

/** Whether a held finger has moved too far to still be a press: it is scrolling. */
export function pressMoved(
  from: { x: number; y: number },
  to: { x: number; y: number },
): boolean {
  return Math.hypot(to.x - from.x, to.y - from.y) > DRAG_SLOP;
}
