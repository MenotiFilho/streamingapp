/**
 * A row opened as a whole grid, *See all* (#391; ADR-0036 §5, restored by
 * ADR-0043 §3).
 *
 * The grid holds no cards of its own. It names the row it was opened from and
 * reads that row from the Session store the row itself reads, so a page the grid
 * asks lands in the row, and Back keeps it. These are the decisions the grid is
 * drawn from: which row, which cards, whether another page is due, and which
 * store is asked for it.
 *
 * Framework-free (`src/core` per ADR-0035 §1, ADR-0032).
 */

import { keyOf, pageable, type Row } from "./browse";
import type { CatalogSearchSnapshot, CatalogSearchStore } from "./catalogSearch";
import { blankFeed } from "./discover";
import type { ActionError } from "./errors";
import type { FeedSnapshot, FeedStore } from "./feedStore";
import { gridPaging, type GridPaging } from "./gridPaging";
import { addonLabel } from "./home";
import { HOME_RAIL_ITEMS } from "./homeHero";
import type { HomeSnapshot, HomeStore } from "./homeStore";
import { marqueeTmdbUnplayable } from "./marqueeDiscover";
import { SEARCH_KINDS, searchFeedKey, type SearchKind } from "./search";
import type { ContinueEntry, MetaPreview, Snapshot } from "./wire";

/** The row a grid was opened from, named by what its own store holds it under. */
export type RowGridSource =
  | { kind: "home"; rowKey: string; name: string }
  | { kind: "continue" }
  /** One Addon Catalog's answer to a query; `title` is the head the row printed. */
  | { kind: "search-catalog"; query: string; rowKey: string; title: string }
  | { kind: "search-tmdb"; query: string; feedKind: SearchKind };

/** What the stores hold, as the grid reads them on every render. */
export type RowGridState = {
  snapshot: Snapshot | null;
  home: HomeSnapshot;
  feeds: FeedSnapshot;
  search: CatalogSearchSnapshot;
};

/**
 * The cards, by how one opens: a Catalog's through the Addon that answered, a
 * Discovered Title through whichever Addon can resolve it, and a Continue
 * watching entry as its row opens it.
 */
export type RowGridCards =
  | { kind: "catalog"; addon: string; metas: readonly MetaPreview[] }
  | { kind: "discovered"; feedKind: SearchKind; metas: readonly MetaPreview[] }
  | { kind: "continue"; entries: readonly ContinueEntry[] };

/** One grid, decided from its source and what the stores hold. */
export type RowGridView = {
  title: string;
  /** The head's second line: who the row is from, and the query it answered. */
  subtitle: string | null;
  /** Who a failed page is named after. */
  answerer: string;
  cards: RowGridCards;
  count: number;
  paging: GridPaging;
  failure: ActionError | null;
  /** Whether the failed ask can be pressed for again, and the words for it. */
  retry: string | null;
  /** Whether there is nothing to draw yet because an answer is on its way. */
  loading: boolean;
  /** The quiet line a grid with nothing to draw prints, or null. */
  note: string | null;
};

const TRY_AGAIN = "Try again";

/** A row with no cards has nothing a grid could add, so it offers no *See all*. */
export function offersSeeAll(count: number): boolean {
  return count > 0;
}

/**
 * What a Home row draws: its first twenty Titles, until a grid has read a later
 * page into it. From then on it draws everything it holds, so Back shows the
 * pages the grid read.
 */
export function homeRailItems(row: Row, paged: boolean): MetaPreview[] {
  return paged ? row.metas : row.metas.slice(0, HOME_RAIL_ITEMS);
}

/** A level with no next page: nothing to ask, nothing in flight. */
function onePage(count: number, failure: ActionError | null): GridPaging {
  return gridPaging({ done: true, failure, pageable: false, reading: false, count });
}

export function rowGridView(source: RowGridSource, state: RowGridState): RowGridView {
  switch (source.kind) {
    case "home":
      return homeGrid(source, state);
    case "continue":
      return continueGrid(state);
    case "search-catalog":
      return searchCatalogGrid(source, state);
    case "search-tmdb":
      return searchTmdbGrid(source, state);
  }
}

function homeGrid(
  source: Extract<RowGridSource, { kind: "home" }>,
  { snapshot, home }: RowGridState,
): RowGridView {
  const row = home.rows.find((held) => keyOf(held) === source.rowKey) ?? null;
  if (!row) {
    // The Catalog went while the grid was open: its Addon was removed or disabled.
    return {
      title: source.name,
      subtitle: null,
      answerer: source.name,
      cards: { kind: "catalog", addon: "", metas: [] },
      count: 0,
      paging: onePage(0, null),
      failure: null,
      retry: null,
      loading: false,
      note: "This row is no longer on Home.",
    };
  }
  const label = addonLabel(snapshot, row.addon);
  const reading = home.paging.has(source.rowKey);
  const canPage = pageable(snapshot, row);
  const count = row.metas.length;
  const loading = reading && count === 0;
  return {
    title: row.name,
    subtitle: label,
    answerer: label,
    cards: { kind: "catalog", addon: row.addon, metas: row.metas },
    count,
    paging: gridPaging({
      done: row.done,
      failure: row.failure,
      pageable: canPage,
      reading,
      count,
    }),
    failure: row.failure,
    // A Catalog with no `skip` has only the page Home already asks again on return.
    retry: row.failure && canPage ? TRY_AGAIN : null,
    loading,
    note:
      count === 0 && !loading && !row.failure
        ? "The Addon answered with no Titles in this Catalog."
        : null,
  };
}

function continueGrid({ snapshot }: RowGridState): RowGridView {
  const entries = snapshot?.continueWatching ?? [];
  const loading = snapshot === null;
  return {
    title: "Continue watching",
    subtitle: null,
    answerer: "Continue watching",
    cards: { kind: "continue", entries },
    count: entries.length,
    paging: onePage(entries.length, null),
    failure: null,
    retry: null,
    loading,
    note: entries.length === 0 && !loading ? "Nothing to continue." : null,
  };
}

function searchCatalogGrid(
  source: Extract<RowGridSource, { kind: "search-catalog" }>,
  { snapshot, search }: RowGridState,
): RowGridView {
  const answer = search.answers.get(source.query);
  const reading = search.reading.has(source.query);
  const row = answer?.rows?.find((held) => keyOf(held) === source.rowKey) ?? null;
  const addon = row?.addon ?? "";
  const label = row ? addonLabel(snapshot, row.addon) : "Catalogs";
  const failure = row?.failure ?? answer?.failure ?? null;
  const count = row?.metas.length ?? 0;
  const loading = reading && count === 0;
  return {
    title: source.title,
    subtitle: row ? `${label} · “${source.query}”` : `“${source.query}”`,
    answerer: label,
    cards: { kind: "catalog", addon, metas: row?.metas ?? [] },
    count,
    // A keyless search is one page from each Catalog; there is no next one.
    paging: onePage(count, failure),
    failure,
    retry: failure ? "Search again" : null,
    loading,
    note:
      count === 0 && !loading && !failure ? "This Catalog sent no Titles for the query." : null,
  };
}

function searchTmdbGrid(
  source: Extract<RowGridSource, { kind: "search-tmdb" }>,
  { feeds }: RowGridState,
): RowGridView {
  const key = searchFeedKey(source.query, source.feedKind);
  const feed = feeds.rows.get(key) ?? blankFeed();
  const reading = feeds.reading.has(key);
  const label =
    SEARCH_KINDS.find((entry) => entry.kind === source.feedKind)?.label ?? source.feedKind;
  const count = feed.items.length;
  const loading = reading && count === 0;
  const paging = gridPaging({
    done: feed.done,
    failure: feed.failure,
    pageable: feeds.rows.has(key),
    reading,
    count,
  });
  return {
    title: label,
    subtitle: `TMDB · “${source.query}”`,
    answerer: "TMDB",
    cards: { kind: "discovered", feedKind: source.feedKind, metas: feed.items },
    count,
    paging,
    failure: feed.failure,
    retry: feed.failure ? TRY_AGAIN : null,
    loading,
    note: paging.empty ? "TMDB sent no Titles for the query." : null,
  };
}

/** The Session stores a grid's rows live in. */
export type RowGridStores = {
  home: HomeStore;
  feeds: FeedStore;
  searchCatalogs: CatalogSearchStore;
};

/**
 * Ask the row's own store for what comes next, or for what failed: the next
 * page where the row has pages, the query again where it has one answer. The
 * stores drop a second ask while one is running.
 */
export function rowGridMore(source: RowGridSource, stores: RowGridStores): void {
  switch (source.kind) {
    case "home":
      stores.home.page(source.rowKey);
      return;
    case "search-tmdb":
      stores.feeds.more(searchFeedKey(source.query, source.feedKind));
      return;
    case "search-catalog":
      stores.searchCatalogs.retry(source.query);
      return;
    case "continue":
      return;
  }
}

/** Whether a card carries the unplayable mark (ADR-0020). */
export function rowGridUnplayable(
  cards: Exclude<RowGridCards, { kind: "continue" }>,
  snapshot: Snapshot | null,
  learned: ReadonlySet<string>,
  id: string,
): boolean {
  return cards.kind === "discovered"
    ? marqueeTmdbUnplayable(snapshot?.addons ?? null, cards.feedKind, learned, id)
    : learned.has(id);
}

/** How a Continue watching entry opens its Title: through its Addon, or by discovery. */
export function continueOpening(entry: ContinueEntry) {
  const { title } = entry;
  return {
    addon: title.addon || null,
    preview: {
      id: title.id,
      type: title.type,
      name: title.name,
      poster: title.poster,
      background: title.background,
    },
  };
}
