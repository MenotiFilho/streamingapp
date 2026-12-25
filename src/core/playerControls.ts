/**
 * What the Player lacks, and so what neither client draws (ADR-0057 §2).
 */

import type { PlaybackSnapshot, PlayerControl } from "./wire";

/** A menu of either player: only these names can be left with no control. */
export type MenuName = string;

type Lacks = Pick<PlaybackSnapshot, "lacks">;

/** Whether the Player has the control. An older Host names none lacking. */
export function hasControl(playback: Lacks, control: PlayerControl): boolean {
  return !playback.lacks?.includes(control);
}

/** Whether a menu still has something to press. */
export function menuOffered(playback: Lacks, menu: MenuName): boolean {
  switch (menu) {
    case "picture":
      return (
        hasControl(playback, "crop") ||
        hasControl(playback, "autocrop") ||
        hasControl(playback, "aspect")
      );
    case "speed":
      return hasControl(playback, "speed");
    case "chapters":
      return hasControl(playback, "chapters");
    default:
      return true;
  }
}
