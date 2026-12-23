/**
 * The menu of a Continue watching card (#457): what it offers, which Action
 * each choice takes, and where focus goes once the card has left its place.
 * Both clients draw it from here.
 */

import type { Action } from "./wire";

export type CardMenuChoice = "remove" | "watched" | "details";

export const CARD_MENU: ReadonlyArray<{ id: CardMenuChoice; label: string }> = [
  { id: "remove", label: "Remove from Continue watching" },
  { id: "watched", label: "Mark as watched" },
  { id: "details", label: "Details" },
];

/** The card a Title stands on, whichever Video it shows. */
export function cardKey(title: { type: string; id: string }): string {
  return `${title.type}/${title.id}`;
}

/** The Action a choice takes; `details` opens the Title and takes none. */
export function cardMenuAction(
  choice: Exclude<CardMenuChoice, "details">,
  title: { type: string; id: string },
): Action {
  return {
    type: choice === "remove" ? "remove_from_continue_watching" : "mark_watched",
    title: { type: title.type, id: title.id },
  };
}

/** The neighbour of `left` in its row: the next card, else the previous one. */
export function landingKey(keys: readonly string[], left: string): string | null {
  const at = keys.indexOf(left);
  return at < 0 ? null : (keys[at + 1] ?? keys[at - 1] ?? null);
}
