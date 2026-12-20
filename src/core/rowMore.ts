/**
 * The card that ends a row: **More** (#412; ADR-0043 §5).
 *
 * A row shows twenty cards, and a press shows twenty more, in place. It first
 * reveals what the Addon already sent, with no Action, and only then asks the
 * row's next page. When nothing is left there is no card. The window and the
 * Remote draw the same decision, so the two cannot disagree about when a row
 * ends.
 *
 * Framework-free (`src/core` per ADR-0035 §1, ADR-0032).
 */

import { HOME_RAIL_ITEMS } from "./homeHero";

/** How many cards a row shows to begin with, and how many a press adds. */
export const ROW_MORE_STEP = HOME_RAIL_ITEMS;

/** What a row holds and how far it has been shown. */
export type RowReach = {
  /** The cards the row holds, whether shown or not. */
  held: number;
  /**
   * How many cards the row is asked to show, or null for every card it holds:
   * a row whose pages are the step itself has none held back.
   */
  shown: number | null;
  /** The row has no more pages: an Addon said so, or a page came back empty. */
  done: boolean;
  /** The row can ask a page at all: a Catalog declares `skip`, a feed is paged. */
  pageable: boolean;
  /** A page of the row is in flight. */
  reading: boolean;
  /** The last page failed, and the cards before it were kept. */
  failed: boolean;
};

/** What the end of a row draws. */
export type RowMore = {
  /** How many of the held cards the row draws. */
  visible: number;
  /** The card that ends the row, or null where the row has nothing left. */
  card: MoreCard | null;
};

export type MoreCard = {
  /** *Try again* names a failed page; the cards already read stay. */
  label: "More" | "Try again";
  /** A page is on its way: the card says so and a press does nothing. */
  busy: boolean;
};

function visibleOf({ held, shown }: RowReach): number {
  return shown === null ? held : Math.min(shown, held);
}

/** What a row draws and whether it ends in a More card. */
export function rowMore(reach: RowReach): RowMore {
  const visible = visibleOf(reach);
  if (visible < reach.held) {
    return { visible, card: { label: "More", busy: false } };
  }
  if (reach.held === 0 || !reach.pageable || reach.done) {
    return { visible, card: null };
  }
  return {
    visible,
    card: { label: reach.failed ? "Try again" : "More", busy: reach.reading },
  };
}

/** What a press on the More card does. */
export type MorePress =
  | { kind: "nothing" }
  /** Show cards already held, with no Action. */
  | { kind: "reveal"; shown: number }
  /** Ask the next page, and show up to `shown` cards when it lands. */
  | { kind: "page"; shown: number | null };

export function pressMore(reach: RowReach): MorePress {
  const { visible, card } = rowMore(reach);
  if (!card) {
    return { kind: "nothing" };
  }
  if (visible < reach.held) {
    return { kind: "reveal", shown: Math.min(visible + ROW_MORE_STEP, reach.held) };
  }
  if (card.busy) {
    return { kind: "nothing" };
  }
  return { kind: "page", shown: reach.shown === null ? null : visible + ROW_MORE_STEP };
}
