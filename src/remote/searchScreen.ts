import { blankFeed, type DiscoverFeed } from "../core/discover";
import { SEARCH_KINDS, type SearchKind } from "../core/search";
import type { CatalogRow } from "../core/wire";
import type { FeedPhase } from "./feed";

/**
 * Search's own decisions and its own copy (#207, ADR-0035 §1).
 *
 * The two kinds and the ask are the core's (`search.ts`), and a search page is
 * a `DiscoverRow` by the core's own type, so the feed is folded and paged by
 * `feedWith` and the feed's phase. What lives here is what only this screen
 * says: the query a submit actually asks, the two blank rows a keyed query
 * fills, and the words a row prints.
 */

/** The label the core gives one kind's row: `Movies` and `Series`. */
export function kindLabel(kind: SearchKind): string {
  return SEARCH_KINDS.find(({ kind: held }) => held === kind)?.label ?? "Movies";
}

/** The lower-case plural a kind's copy uses: `movies` and `series`. */
function kindWords(kind: SearchKind): string {
  return kind === "movie" ? "movies" : "series";
}

/** The two feeds a keyed query is answered with, one per kind, both blank. */
export function blankFeeds(): Record<SearchKind, DiscoverFeed> {
  return { movie: blankFeed(), series: blankFeed() };
}

/**
 * The query a submit asks is the core's (`search.ts`, `queryOf`), so both
 * Search screens read the blank field the same way.
 */

/** The field's hint. */
export function searchPlaceholder(): string {
  return "Search TMDB for a film or a series";
}

/** The one line a keyed kind prints when nothing matched the query. */
export function noMatches(kind: SearchKind, query: string): string {
  return `No ${kindWords(kind)} matched “${query}”.`;
}

/** What a keyed row is doing, in the words its line prints; null while it has cards. */
export function searchNote(
  phase: FeedPhase,
  kind: SearchKind,
  query: string,
): string | null {
  switch (phase) {
    case "reading":
      return `Looking for ${kindWords(kind)}…`;
    case "reading-more":
      return `Looking for more ${kindWords(kind)}…`;
    case "empty":
      return noMatches(kind, query);
    default:
      return null;
  }
}

/** What one Catalog's own row says where its cards would be. */
export function rowNote(row: CatalogRow): string | null {
  if (row.failure) {
    return null;
  }
  if (row.sent === 0) {
    return "This Catalog answered with no match.";
  }
  if (row.metas.length === 0) {
    return "This Catalog sent items the Host could not read.";
  }
  return null;
}
