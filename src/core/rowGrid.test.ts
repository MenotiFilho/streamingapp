import { describe, expect, test, vi } from "vitest";

import type { Row } from "./browse";
import type { CatalogSearchStore } from "./catalogSearch";
import type { ActionError } from "./errors";
import type { FeedRow, FeedStore } from "./feedStore";
import { HOME_RAIL_ITEMS } from "./homeHero";
import type { HomeStore } from "./homeStore";
import {
  continueOpening,
  homeRailItems,
  offersSeeAll,
  rowGridMore,
  rowGridUnplayable,
  rowGridView,
  type RowGridSource,
  type RowGridState,
} from "./rowGrid";
import { searchFeedKey } from "./search";
import type { AddonManifest, CatalogRow, ContinueEntry, MetaPreview, Snapshot } from "./wire";

function metas(count: number): MetaPreview[] {
  return Array.from({ length: count }, (_, index) => ({
    id: `tt${index}`,
    type: "movie",
    name: `Title ${index}`,
    poster: null,
    posterShape: null,
    background: null,
    releaseInfo: null,
    imdbRating: null,
    genres: [],
    description: null,
  }));
}

const ADDON: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "1.0.0",
  resources: [{ name: "catalog", types: ["movie"], idPrefixes: ["tt"] }],
  types: ["movie"],
  catalogs: [
    {
      type: "movie",
      id: "top",
      name: "Popular",
      extra: [{ name: "skip", isRequired: false, options: [], optionsLimit: 0 }],
    },
    { type: "movie", id: "fixed", name: "Fixed", extra: [] },
  ],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

const SNAPSHOT = { addons: [ADDON], continueWatching: [] } as unknown as Snapshot;

function row(overrides: Partial<Row> = {}): Row {
  return {
    addon: "cinemeta",
    type: "movie",
    id: "top",
    name: "Popular",
    metas: metas(30),
    offset: 30,
    failure: null,
    done: false,
    ...overrides,
  };
}

function state(overrides: Partial<RowGridState> = {}): RowGridState {
  return {
    snapshot: SNAPSHOT,
    home: { rows: [], answered: new Set(), paging: new Set(), paged: new Set() },
    feeds: { rows: new Map(), reading: new Set() },
    search: { answers: new Map(), reading: new Set() },
    ...overrides,
  };
}

function homeState(held: Row, reading = false): RowGridState {
  return state({
    home: {
      rows: [held],
      answered: new Set(),
      paging: new Set(reading ? [`${held.addon}/${held.type}/${held.id}`] : []),
      paged: new Set(),
    },
  });
}

const HOME: RowGridSource = { kind: "home", rowKey: "cinemeta/movie/top", name: "Popular" };

describe("what a Home row draws", () => {
  test("stops at twenty until a grid has read a later page, then draws all it holds", () => {
    const held = row();

    expect(homeRailItems(held, false)).toHaveLength(HOME_RAIL_ITEMS);
    expect(homeRailItems(held, true)).toHaveLength(30);
  });

  test("offers See all wherever there is a card", () => {
    expect(offersSeeAll(0)).toBe(false);
    expect(offersSeeAll(1)).toBe(true);
  });
});

describe("a Home Catalog row's grid", () => {
  test("draws the row's whole source under the row's name, and pages on", () => {
    const view = rowGridView(HOME, homeState(row()));

    expect(view.title).toBe("Popular");
    expect(view.subtitle).toBe("Cinemeta");
    expect(view.cards).toMatchObject({ kind: "catalog", addon: "cinemeta" });
    expect(view.count).toBe(30);
    expect(view.paging.page).toEqual({ done: false, failure: null });
  });

  test("a Catalog without skip has no next page", () => {
    const view = rowGridView(
      { kind: "home", rowKey: "cinemeta/movie/fixed", name: "Fixed" },
      homeState(row({ id: "fixed" })),
    );

    expect(view.paging.page).toBeNull();
  });

  test("a failed page keeps the cards and is the person's to ask again", () => {
    const failure: ActionError = { kind: "catalog", detail: "down" };
    const view = rowGridView(HOME, homeState(row({ failure })));

    expect(view.count).toBe(30);
    expect(view.failure).toEqual(failure);
    expect(view.retry).toBe("Try again");
    expect(view.paging.page?.failure).toEqual(failure);
  });

  test("a row that left Home says so and asks nothing", () => {
    const view = rowGridView(HOME, state());

    expect(view.title).toBe("Popular");
    expect(view.count).toBe(0);
    expect(view.paging.page).toBeNull();
    expect(view.note).toBe("This row is no longer on Home.");
  });
});

describe("the Continue watching grid", () => {
  test("draws every entry on one page", () => {
    const entries = [{ video: { id: "a" } }, { video: { id: "b" } }] as ContinueEntry[];
    const view = rowGridView(
      { kind: "continue" },
      state({ snapshot: { ...SNAPSHOT, continueWatching: entries } }),
    );

    expect(view.title).toBe("Continue watching");
    expect(view.cards).toEqual({ kind: "continue", entries });
    expect(view.paging.page).toBeNull();
  });

  test("says when nothing is left in it", () => {
    expect(rowGridView({ kind: "continue" }, state()).note).toBe("Nothing to continue.");
  });
});

describe("an Addon Catalog search row's grid", () => {
  const answer: CatalogRow = {
    addon: "cinemeta",
    type: "movie",
    id: "top",
    name: "Popular",
    sent: 2,
    metas: metas(2),
    failure: null,
  };
  const source: RowGridSource = {
    kind: "search-catalog",
    query: "hunger",
    rowKey: "cinemeta/movie/top",
    title: "Movies",
  };

  test("draws that Catalog's one page of that query", () => {
    const view = rowGridView(
      source,
      state({
        search: {
          answers: new Map([["hunger", { rows: [answer], failure: null }]]),
          reading: new Set(),
        },
      }),
    );

    expect(view.title).toBe("Movies");
    expect(view.subtitle).toBe("Cinemeta · “hunger”");
    expect(view.count).toBe(2);
    expect(view.paging.page).toBeNull();
    expect(view.retry).toBeNull();
  });

  test("is loading while the query is asked again", () => {
    const view = rowGridView(
      source,
      state({ search: { answers: new Map(), reading: new Set(["hunger"]) } }),
    );

    expect(view.loading).toBe(true);
    expect(view.note).toBeNull();
  });
});

describe("a TMDB search row's grid", () => {
  const source: RowGridSource = { kind: "search-tmdb", query: "hunger", feedKind: "series" };
  const feed: FeedRow = {
    items: metas(20),
    page: 1,
    done: false,
    failure: null,
    offset: 20,
  };

  test("shares the row's feed and pages on while the feed does", () => {
    const view = rowGridView(
      source,
      state({
        feeds: {
          rows: new Map([[searchFeedKey("hunger", "series"), feed]]),
          reading: new Set(),
        },
      }),
    );

    expect(view.title).toBe("Series");
    expect(view.subtitle).toBe("TMDB · “hunger”");
    expect(view.count).toBe(20);
    expect(view.cards.kind).toBe("discovered");
    expect(view.paging.page).toEqual({ done: false, failure: null });
  });
});

describe("asking the row's store for more", () => {
  test("pages the store the row lives in, and repeats a keyless query", () => {
    const stores = {
      home: { page: vi.fn() } as unknown as HomeStore,
      feeds: { more: vi.fn() } as unknown as FeedStore,
      searchCatalogs: { retry: vi.fn() } as unknown as CatalogSearchStore,
    };

    rowGridMore(HOME, stores);
    rowGridMore({ kind: "search-tmdb", query: "q", feedKind: "movie" }, stores);
    rowGridMore({ kind: "search-catalog", query: "q", rowKey: "k", title: "Movies" }, stores);
    rowGridMore({ kind: "continue" }, stores);

    expect(stores.home.page).toHaveBeenCalledExactlyOnceWith("cinemeta/movie/top");
    expect(stores.feeds.more).toHaveBeenCalledExactlyOnceWith(searchFeedKey("q", "movie"));
    expect(stores.searchCatalogs.retry).toHaveBeenCalledExactlyOnceWith("q");
  });
});

describe("the unplayable mark", () => {
  const learned = new Set(["tt1"]);

  test("marks a Catalog card the client learned is unplayable", () => {
    const cards = { kind: "catalog", addon: "cinemeta", metas: [] } as const;

    expect(rowGridUnplayable(cards, SNAPSHOT, learned, "tt1")).toBe(true);
    expect(rowGridUnplayable(cards, SNAPSHOT, learned, "tt2")).toBe(false);
  });

  test("marks a Discovered Title no configured Addon could play", () => {
    const cards = { kind: "discovered", feedKind: "movie", metas: [] } as const;

    // The only Addon here serves Catalogs, no Streams.
    expect(rowGridUnplayable(cards, SNAPSHOT, new Set(), "tmdb:1")).toBe(true);
  });
});

describe("opening a Continue watching entry", () => {
  const entry = {
    title: {
      addon: "cinemeta",
      id: "tt1",
      type: "series",
      name: "One",
      poster: null,
      background: null,
    },
  } as ContinueEntry;

  test("goes through its Addon where it has one, and by discovery where not", () => {
    expect(continueOpening(entry).addon).toBe("cinemeta");
    expect(
      continueOpening({ ...entry, title: { ...entry.title, addon: "" } }).addon,
    ).toBeNull();
  });
});
