import { describe, expect, it } from "vitest";

import { blankFeed } from "./discover";
import {
  addonDiscoverBody,
  addonDiscoverEmptyCopy,
  addonDiscoverNoCatalogCopy,
  addonDiscoverOnType,
  addonDiscoverPick,
  addonDiscoverRead,
  addonDiscoverView,
  discoverAddonOf,
  type DiscoverAddon,
} from "./marqueeDiscover";
import { NOTHING } from "./testing/snapshot";
import type { AddonCatalog, CatalogExtra, Snapshot } from "./wire";

const extra = (name: string, options: string[] = [], isRequired = false): CatalogExtra => ({
  name,
  isRequired,
  options,
});
const SKIP = extra("skip");

function catalog(type: string, id: string, name: string, ...props: CatalogExtra[]): AddonCatalog {
  return { type, id, name, extra: props };
}

const ADDON: DiscoverAddon = {
  id: "org.example.reel",
  name: "Reel Index",
  catalogs: [
    catalog("movie", "shelf", "Shelf", SKIP),
    catalog("movie", "top", "Popular", extra("genre", ["Drama", "Noir"]), SKIP),
    catalog("movie", "year", "New", extra("genre", ["2026", "2025"], true), SKIP),
    catalog("movie", "find", "Find", extra("search", [], true)),
    catalog("movie", "like", "Alike", extra("similar", [], true)),
    catalog("movie", "cal", "Calendar", extra("calendarVideosIds", ["a"], true)),
    catalog("movie", "bare", "Bare", extra("genre", [], true)),
    catalog("movie", "one-page", "One page", extra("search")),
    catalog("series", "popular", "Popular", extra("genre", ["Drama"]), SKIP),
    catalog("series", "popular-2", "Popular", SKIP),
    catalog("series", "airing", "Airing", extra("genre", ["Day", "Week"], true)),
  ],
};

const view = (
  kind: "movie" | "series" = "movie",
  choice: Parameters<typeof addonDiscoverView>[2] = null,
) => addonDiscoverView(ADDON, kind, choice);

const chose = (catalogId: string, filter: string | null = null) => ({
  addon: ADDON.id,
  catalogId,
  filter,
});

function snapshotWith(inEffect: string | null, enabled = true): Snapshot {
  return {
    ...NOTHING,
    addons: [
      {
        id: ADDON.id,
        name: ADDON.name,
        version: "1.0.0",
        resources: [],
        types: ["movie", "series"],
        catalogs: ADDON.catalogs,
        idPrefixes: [],
        behaviorHints: { configurable: false, configurationRequired: false },
        enabled,
      },
    ],
    metadataSource: { chosen: ADDON.id, inEffect, choices: [ADDON.id] },
  };
}

describe("the source Addon of Discover", () => {
  it("is the Addon in effect, with its name and Catalogs, and none under TMDB", () => {
    expect(discoverAddonOf(snapshotWith(ADDON.id))).toEqual(ADDON);
    expect(discoverAddonOf(snapshotWith(null, false))).toBeNull();
    expect(discoverAddonOf(null)).toBeNull();
  });
});

describe("the Catalogs listed", () => {
  it("lists a type's Catalogs in the Addon's order, leaving out those a person cannot browse", () => {
    expect(view().catalogs.map((option) => option.id)).toEqual([
      "shelf",
      "top",
      "year",
      "one-page",
    ]);
    expect(view().catalog?.id).toBe("shelf");
  });

  it("tells two Catalogs of one name apart by id", () => {
    expect(view("series").catalogs.slice(0, 2)).toEqual([
      { id: "popular", label: "Popular" },
      { id: "popular-2", label: "Popular" },
    ]);
    expect(view("series", chose("popular-2")).catalog?.id).toBe("popular-2");
  });
});

describe("the filter's states", () => {
  it("has no menu without a genre extra", () => {
    expect(view("movie", chose("shelf"))).toMatchObject({ filters: [], filter: null });
  });

  it("starts on All where the genre is optional", () => {
    const shown = view("movie", chose("top"));
    expect(shown.filters.map((option) => option.label)).toEqual(["All", "Drama", "Noir"]);
    expect(shown.filter).toBe("");
  });

  it("starts on the first option where the genre is required, with no All", () => {
    const shown = view("movie", chose("year"));
    expect(shown.filters.map((option) => option.label)).toEqual(["2026", "2025"]);
    expect(shown.filter).toBe("2026");
  });

  it("keeps a filter across Catalogs only where the next one offers it", () => {
    const noir = view("movie", chose("top", "Noir"));
    expect(addonDiscoverPick(noir, { catalogId: "year" })).toEqual(chose("year", "2026"));
    expect(addonDiscoverPick(noir, { filter: "Drama" })).toEqual(chose("top", "Drama"));
  });
});

describe("the read", () => {
  const ask = (filter: string | null, more: { name: string; value: string }[] = []) => ({
    type: "browse_catalog",
    addon: ADDON.id,
    catalog: { type: "movie", id: "top" },
    extra: [...(filter ? [{ name: "genre", value: filter }] : []), ...more],
  });

  it("asks the Catalog with the filter, and no genre for All", () => {
    expect(addonDiscoverRead(view("movie", chose("top")))?.first).toEqual(ask(null));
    expect(addonDiscoverRead(view("movie", chose("top", "Noir")))?.first).toEqual(ask("Noir"));
  });

  it("asks the next page by what the Addon has sent, where the Catalog declares skip", () => {
    const read = addonDiscoverRead(view("movie", chose("top", "Noir")))!;
    expect(read.pageable).toBe(true);
    expect(read.next({ page: 1, offset: 20 })).toEqual(
      ask("Noir", [{ name: "skip", value: "20" }]),
    );
  });

  it("has no next page without skip, and still asks a failed first page again", () => {
    const read = addonDiscoverRead(view("movie", chose("one-page")))!;
    expect(read.pageable).toBe(false);
    expect(read.next({ page: 1, offset: 20 })).toBeNull();
    expect(read.next({ page: 0, offset: 0 })).toEqual(read.first);
  });

  it("keys a feed by the Addon, the Catalog and the filter", () => {
    const key = (shown: ReturnType<typeof view>) => addonDiscoverRead(shown)!.key;
    const other = addonDiscoverView({ ...ADDON, id: "org.example.other" }, "movie", null);
    expect(new Set([
      key(view("movie", chose("top"))),
      key(view("movie", chose("top", "Noir"))),
      key(view("movie", chose("year"))),
      key(view()),
      key(other),
    ]).size).toBe(5);
  });

  it("asks nothing where there is no Catalog", () => {
    expect(addonDiscoverRead(addonDiscoverView({ ...ADDON, catalogs: [] }, "movie", null))).toBeNull();
  });
});

describe("changing Type", () => {
  it("keeps the Catalog of the same name", () => {
    const next = addonDiscoverOnType(view("movie", chose("top", "Drama")), "series");
    expect(next).toEqual(chose("popular", "Drama"));
  });

  it("takes the first where the other type has no such name", () => {
    expect(addonDiscoverOnType(view("movie", chose("year")), "series")).toEqual(
      chose("popular", ""),
    );
  });

  it("keeps the choice where the other type has no Catalog at all", () => {
    const onlyFilms = { ...ADDON, catalogs: ADDON.catalogs.filter((c) => c.type === "movie") };
    const films = addonDiscoverView(onlyFilms, "movie", chose("top", "Noir"));
    expect(addonDiscoverOnType(films, "series")).toEqual(chose("top", "Noir"));
  });
});

describe("the source changing", () => {
  it("ignores a choice made on another Addon", () => {
    const stale = { addon: "org.example.other", catalogId: "year", filter: "2025" };
    expect(view("movie", stale)).toMatchObject({ catalog: { id: "shelf" }, filter: null });
  });

  it("falls back to the first Catalog where the chosen one is gone", () => {
    expect(view("movie", chose("withdrawn", "Noir")).catalog?.id).toBe("shelf");
  });
});

describe("what the grid says", () => {
  it("names the Addon where a type, or every type, has no Catalog", () => {
    const onlyFilms = { ...ADDON, catalogs: ADDON.catalogs.filter((c) => c.type === "movie") };
    const series = addonDiscoverNoCatalogCopy(addonDiscoverView(onlyFilms, "series", null));
    const none = addonDiscoverNoCatalogCopy(
      addonDiscoverView({ ...ADDON, catalogs: [] }, "series", null),
    );
    expect(series.body).toContain("Reel Index");
    expect(none.body).toContain("Reel Index");
    expect(series.title).not.toBe(none.title);
  });

  it("names the filter, or the Addon, for an empty answer", () => {
    expect(addonDiscoverEmptyCopy(view("movie", chose("top", "Noir"))).title).toContain("Noir");
    expect(addonDiscoverEmptyCopy(view("movie", chose("top"))).body).toContain("Reel Index");
  });

  it("does not offer to read on in a Catalog that cannot page", () => {
    const unread = { ...blankFeed(), page: 1 };
    expect(addonDiscoverBody(unread, "ready", true)).toBe("read-on");
    expect(addonDiscoverBody(unread, "ready", false)).toBe("empty");
  });
});
