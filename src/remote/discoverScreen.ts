import { DISCOVER_ROWS, type DiscoverKind } from "../core/discover";
import { rowTagOf } from "../core/homeProgramme";
import type { FeedPhase } from "./feed";

/**
 * Discover's own decisions and its own copy (#207, ADR-0036 §1).
 *
 * The genres, the ask, the kinds, the feed and the "no counterpart" line are
 * the core's (`discover.ts`); what lives here is what only this screen says —
 * the words a feed prints while it reads, comes back empty, or has no
 * counterpart in its kind, and the tag beside its head. The feed's own paging
 * decisions are `feed.ts`'s, because the search screen reads the same rule
 * rather than growing a second copy of it.
 */

/** A feed's head: the kind it holds, in the plural a rail prints. */
export function feedTitle(kind: DiscoverKind): string {
  return DISCOVER_ROWS.find((row) => row.kind === kind)?.label ?? "Movies";
}

/**
 * What Discover says where a feed is reading or came back empty. A failure is
 * the Host's own words through `explain`, so it is not here.
 */
export function discoverNote(
  phase: FeedPhase,
  genre: string | null,
): string | null {
  switch (phase) {
    case "reading":
      return "Reading the programme…";
    case "reading-more":
      return "Reading on…";
    case "empty":
      return genre
        ? `Nothing is screening under ${genre}. Choose another genre.`
        : "Nothing is screening in this feed.";
    default:
      return null;
  }
}

/**
 * Why a row is drawn empty is the core's one sentence (`discover.ts`,
 * `discoverNoCounterpart`); the screen only reads it.
 */

/** A feed's bookkeeping: the filter that made it, or Trending, and the count. */
export function discoverTag(
  kind: DiscoverKind,
  genre: string | null,
  count: number,
): string {
  return rowTagOf(genre ?? "Trending", kind, count);
}
