/**
 * The menu of a card (#457, #553): what it offers, which Action each choice
 * takes, and where focus goes once the card has left its place. Both clients
 * draw it from here.
 */

import { titleStub, type TitleRef } from "./libraryMembership";
import type { Action, ContinueEntry, LibraryEntry, TitleStub } from "./wire";

export type CardMenuChoice = "remove" | "watched" | "library" | "details";

/** The card a menu is about: a Continue watching one, or one of the Library room. */
export type CardSubject =
  | { kind: "continue"; title: TitleRef; name: string; stub: TitleStub; entry: ContinueEntry }
  | { kind: "library"; title: TitleRef; name: string; stub: TitleStub; entry: LibraryEntry };

export function continueSubject(entry: ContinueEntry): CardSubject {
  const { type, id, name } = entry.title;
  return {
    kind: "continue",
    title: { type, id },
    name,
    stub: titleStub(entry.title, id),
    entry,
  };
}

export function librarySubject(entry: LibraryEntry): CardSubject {
  const { type, id, name, poster } = entry;
  return {
    kind: "library",
    title: { type, id },
    name,
    stub: titleStub({ addon: null, type, id, name, poster }, id),
    entry,
  };
}

/** The choices, in order. The Library one is worded by what it would do. */
export function cardMenuOptions(
  kind: CardSubject["kind"],
  libraryLabel: string,
): ReadonlyArray<{ id: CardMenuChoice; label: string }> {
  const library = { id: "library" as const, label: libraryLabel };
  const details = { id: "details" as const, label: "Details" };
  return kind === "library"
    ? [library, details]
    : [
        { id: "remove", label: "Remove from Continue watching" },
        { id: "watched", label: "Mark as watched" },
        library,
        details,
      ];
}

/** The card a Title stands on, whichever Video it shows. */
export function cardKey(title: { type: string; id: string }): string {
  return `${title.type}/${title.id}`;
}

/** The Action a choice takes; `library` is the Library's own, `details` takes none. */
export function cardMenuAction(
  choice: "remove" | "watched",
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
