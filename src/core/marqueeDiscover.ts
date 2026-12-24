/**
 * Pure decisions for Marquee Discover (`14.jpg`, `14b.jpg`):
 * single-kind Type picker (ADR-0043 amendment to ADR-0036 §1), per-kind Genre
 * and Sort options passed to `discover` (with live Cinemeta fallback for the
 * plain-Vite rehearsal), filter reconciliation on Type switch, and empty states.
 *
 * Framework-free (`src/core` per ADR-0035 §1, ADR-0032).
 */

import { SKIP, declaredCatalogs } from "./browse";
import {
  MOVIE,
  genresOf,
  type DiscoverFeed,
  type DiscoverKind,
  type DiscoverSource,
  type FeedState,
} from "./discover";
import { SERIES } from "./title";
import type { Action, AddonCatalog, Extra, Snapshot } from "./wire";

export type DiscoverTypeOption = {
  id: DiscoverKind;
  label: string;
};

/** The two kinds Discover switches between, one at a time (ADR-0043 §4). */
export const DISCOVER_TYPES: readonly DiscoverTypeOption[] = [
  { id: MOVIE, label: "Movies" },
  { id: SERIES, label: "Series" },
];

export type DiscoverSortKey = "popular" | "rating" | "newest" | "votes" | "title";

export type DiscoverSortOption = {
  id: DiscoverSortKey;
  label: string;
  /** TMDB `sort_by` value passed in `Action::Discover`, or `null` in preview. */
  sort: string | null;
  /** Preview Cinemeta catalog id used when `source === "preview"`. */
  previewCatalogId?: string;
};

const HOST_MOVIE_SORTS: readonly DiscoverSortOption[] = [
  { id: "popular", label: "Most popular", sort: "popularity.desc" },
  { id: "rating", label: "Highest rated", sort: "vote_average.desc" },
  { id: "newest", label: "Newest", sort: "primary_release_date.desc" },
  { id: "votes", label: "Most voted", sort: "vote_count.desc" },
  { id: "title", label: "Title (A–Z)", sort: "title.asc" },
];

const HOST_SERIES_SORTS: readonly DiscoverSortOption[] = [
  { id: "popular", label: "Most popular", sort: "popularity.desc" },
  { id: "rating", label: "Highest rated", sort: "vote_average.desc" },
  { id: "newest", label: "Newest", sort: "first_air_date.desc" },
  { id: "votes", label: "Most voted", sort: "vote_count.desc" },
  { id: "title", label: "Title (A–Z)", sort: "name.asc" },
];

const PREVIEW_SORTS: readonly DiscoverSortOption[] = [
  { id: "popular", label: "Most popular", sort: null, previewCatalogId: "top" },
  { id: "rating", label: "Highest rated", sort: null, previewCatalogId: "imdbRating" },
];

/**
 * Valid Sort choices for the active source and kind.
 * Host sorts map 1:1 to `tmdb.rs`'s per-kind `MOVIE_SORTS` / `TV_SORTS` enums.
 */
export function discoverSortOptions(
  source: DiscoverSource,
  kind: DiscoverKind,
): readonly DiscoverSortOption[] {
  if (source === "preview") {
    return PREVIEW_SORTS;
  }
  return kind === SERIES ? HOST_SERIES_SORTS : HOST_MOVIE_SORTS;
}

export const ALL_GENRES_OPTION_ID = "all";

export type DiscoverGenreOption = {
  id: string;
  label: string;
  tmdbId: number | null;
  previewName: string | null;
};

/**
 * Genre choices for the active source and single kind: `All genres` first,
 * followed by TMDB's list for that kind (or Cinemeta's genres in rehearsal).
 */
export function discoverGenreOptions(
  source: DiscoverSource,
  kind: DiscoverKind,
  previewGenres: readonly string[] = [],
): DiscoverGenreOption[] {
  const all: DiscoverGenreOption = {
    id: ALL_GENRES_OPTION_ID,
    label: "All genres",
    tmdbId: null,
    previewName: null,
  };
  if (source === "preview") {
    return [
      all,
      ...previewGenres.map((name) => ({
        id: name,
        label: name,
        tmdbId: null,
        previewName: name,
      })),
    ];
  }
  return [
    all,
    ...genresOf(kind).map((genre) => ({
      id: String(genre.id),
      label: genre.name,
      tmdbId: genre.id,
      previewName: null,
    })),
  ];
}

export type DiscoverFilterState = {
  kind: DiscoverKind;
  genreId: string;
  sortId: DiscoverSortKey;
};

export const INITIAL_DISCOVER_FILTERS: DiscoverFilterState = {
  kind: MOVIE,
  genreId: ALL_GENRES_OPTION_ID,
  sortId: "popular",
};

/**
 * Reconcile Genre and Sort when switching Type (`movie` <-> `series`).
 * Keeps selections that exist in the new kind (including semantic sorts like
 * `newest` -> `first_air_date.desc` / `primary_release_date.desc`), and resets
 * kind-specific genres (like `Horror` or `Kids`) back to `All genres`.
 */
export function reconcileDiscoverFilters(params: {
  nextKind: DiscoverKind;
  genreId: string;
  sortId: DiscoverSortKey;
  source: DiscoverSource;
  previewGenres?: readonly string[];
}): DiscoverFilterState {
  const genres = discoverGenreOptions(params.source, params.nextKind, params.previewGenres);
  const sorts = discoverSortOptions(params.source, params.nextKind);
  const keepGenre = genres.some((option) => option.id === params.genreId);
  const keepSort = sorts.some((option) => option.id === params.sortId);
  return {
    kind: params.nextKind,
    genreId: keepGenre ? params.genreId : ALL_GENRES_OPTION_ID,
    sortId: keepSort ? params.sortId : "popular",
  };
}

/** Session `FeedStore` key for one (source, kind, genre, sort) combination. */
export function marqueeDiscoverFeedKey(params: {
  source: DiscoverSource;
  kind: DiscoverKind;
  genreId: string;
  sortId: DiscoverSortKey;
}): string {
  return `marquee-discover/${params.source}/${params.kind}/${params.genreId}/${params.sortId}`;
}

export type MarqueeDiscoverRead = {
  key: string;
  first: Action;
  next: (row: { page: number; offset: number }) => Action | null;
};

/**
 * One Catalog's asks: the first page, then `skip` by what the Addon has sent.
 * One that does not page has no next page, and a failed first page is still
 * asked again.
 */
function catalogRead(params: {
  key: string;
  addon: string;
  catalog: { type: string; id: string };
  extra: Extra[];
  pages: boolean;
}) {
  const ask = (offset: number): Action => ({
    type: "browse_catalog",
    addon: params.addon,
    catalog: params.catalog,
    extra: [
      ...params.extra,
      ...(offset > 0 ? [{ name: SKIP, value: String(offset) }] : []),
    ],
  });
  return {
    key: params.key,
    first: ask(0),
    next: (row: { page: number; offset: number }) =>
      params.pages || row.offset === 0 ? ask(row.offset) : null,
  };
}

/** Build the first and next-page Actions for the chosen Discover filters. */
export function marqueeDiscoverRead(params: {
  source: DiscoverSource;
  kind: DiscoverKind;
  genre: DiscoverGenreOption;
  sort: DiscoverSortOption;
  previewAddonId: string;
}): MarqueeDiscoverRead {
  const key = marqueeDiscoverFeedKey({
    source: params.source,
    kind: params.kind,
    genreId: params.genre.id,
    sortId: params.sort.id,
  });

  if (params.source === "preview") {
    return catalogRead({
      key,
      addon: params.previewAddonId,
      catalog: { type: params.kind, id: params.sort.previewCatalogId ?? "top" },
      extra: params.genre.previewName
        ? [{ name: "genre", value: params.genre.previewName }]
        : [],
      pages: true,
    });
  }

  const askPage = (page: number): Action => ({
    type: "discover",
    kind: params.kind,
    page,
    ...(params.genre.tmdbId === null ? {} : { genre: params.genre.tmdbId }),
    ...(params.sort.sort === null ? {} : { sort: params.sort.sort }),
  });

  return {
    key,
    first: askPage(1),
    next: (row) => askPage(row.page + 1),
  };
}

/** Empty-result copy when Discover answers with zero items. */
export function discoverEmptyCopy(genre: DiscoverGenreOption): {
  title: string;
  body: string;
} {
  if (genre.id !== ALL_GENRES_OPTION_ID) {
    return {
      title: `Nothing in ${genre.label}`,
      body: "Choose another genre or sort to see more titles.",
    };
  }
  return {
    title: "Nothing is screening here",
    body: "TMDB returned no titles for this selection.",
  };
}

/** What the grid under the filters draws; a failure's notice is drawn beside it. */
export type DiscoverGridBody = "cards" | "loading" | "empty" | "read-on" | "none";

/**
 * Nothing is "empty" until the feed says so: before the first read there is
 * nothing to draw. A page that answered with no readable card leaves a feed that
 * can still page on, with no card for the grid's own paging to approach.
 */
export function discoverGridBody(feed: DiscoverFeed, state: FeedState): DiscoverGridBody {
  if (feed.items.length > 0) {
    return "cards";
  }
  if (state === "reading") {
    return "loading";
  }
  if (state === "empty") {
    return "empty";
  }
  return !feed.failure && feed.page > 0 && !feed.done ? "read-on" : "none";
}

/** Copy for a page that answered with nothing the Host could read. */
export function discoverReadOnCopy(): { title: string; body: string; actionLabel: string } {
  return {
    title: "Nothing to show yet",
    body: "This page held no titles the Host could read.",
    actionLabel: "Read on",
  };
}

/* --------------------------------------------------------------------------
 * An Addon as the Metadata source (ADR-0054 §4)
 *
 * Discover is then that Addon's own Catalogs. The choice made there is kept
 * apart from TMDB's Genre and Sort, and names the Addon it was made on, so a
 * change of source starts again without anything having to reset it.
 * -------------------------------------------------------------------------- */

/** The source Addon, as Discover reads it. */
export type DiscoverAddon = { id: string; name: string; catalogs: AddonCatalog[] };

/** The Addon Discover is drawn from, or `null` where TMDB is in effect. */
export function discoverAddonOf(snapshot: Snapshot | null): DiscoverAddon | null {
  const id = snapshot?.metadataSource.inEffect;
  const addon = snapshot?.addons.find((held) => held.id === id);
  if (!addon) {
    return null;
  }
  return {
    id: addon.id,
    name: addon.name,
    catalogs: declaredCatalogs(snapshot)
      .filter((declared) => declared.addon === addon.id)
      .map((declared) => declared.catalog),
  };
}

/** What a person chose: a Catalog, and the filter's option where it has one. */
export type AddonDiscoverChoice = {
  addon: string;
  catalogId: string;
  filter: string | null;
};

/** The filter's id for no genre at all; an Addon's option is never blank. */
const ALL_OPTION = "";

export type AddonDiscoverOption = { id: string; label: string };

/** Discover over one Addon: what the two menus offer and what is chosen. */
export type AddonDiscoverView = {
  addon: DiscoverAddon;
  kind: DiscoverKind;
  catalogs: AddonDiscoverOption[];
  catalog: AddonCatalog | null;
  /** Empty where the Catalog has no `genre` to choose, and no menu is drawn. */
  filters: AddonDiscoverOption[];
  /** The chosen filter's id, or `null` where there is no menu. */
  filter: string | null;
};

const genreOf = (catalog: AddonCatalog) => catalog.extra.find((prop) => prop.name === "genre");

/** A person can only answer a required extra by picking a `genre` it offers. */
function browsable(catalog: AddonCatalog): boolean {
  return catalog.extra.every(
    (prop) => !prop.isRequired || (prop.name === "genre" && prop.options.length > 0),
  );
}

function catalogsOf(addon: DiscoverAddon, kind: DiscoverKind): AddonCatalog[] {
  return addon.catalogs.filter((catalog) => catalog.type === kind && browsable(catalog));
}

function filtersOf(catalog: AddonCatalog | null): AddonDiscoverOption[] {
  const genre = catalog ? genreOf(catalog) : undefined;
  if (!genre || genre.options.length === 0) {
    return [];
  }
  const options = genre.options.map((option) => ({ id: option, label: option }));
  return genre.isRequired ? options : [{ id: ALL_OPTION, label: "All" }, ...options];
}

/** The option to show: the one asked for where it is offered, else the first. */
function filterIn(catalog: AddonCatalog | null, wanted: string | null): string | null {
  const options = filtersOf(catalog);
  return (options.find((option) => option.id === wanted) ?? options[0])?.id ?? null;
}

export function addonDiscoverView(
  addon: DiscoverAddon,
  kind: DiscoverKind,
  choice: AddonDiscoverChoice | null,
): AddonDiscoverView {
  const offered = catalogsOf(addon, kind);
  const mine = choice?.addon === addon.id ? choice : null;
  const catalog =
    offered.find((held) => held.id === mine?.catalogId) ?? offered[0] ?? null;
  return {
    addon,
    kind,
    catalogs: offered.map((held) => ({ id: held.id, label: held.name })),
    catalog,
    filters: filtersOf(catalog),
    filter: filterIn(catalog, mine?.filter ?? null),
  };
}

/** The choice after picking a Catalog or a filter from the view's menus. */
export function addonDiscoverPick(
  view: AddonDiscoverView,
  picked: { catalogId?: string; filter?: string },
): AddonDiscoverChoice {
  const catalogId = picked.catalogId ?? view.catalog?.id ?? "";
  const catalog = catalogsOf(view.addon, view.kind).find((held) => held.id === catalogId);
  return {
    addon: view.addon.id,
    catalogId,
    filter: filterIn(catalog ?? null, picked.filter ?? view.filter),
  };
}

/**
 * The choice after switching Type: the Catalog of the same name where the other
 * type has one, else its first. A type with no Catalog keeps the choice, so
 * switching back finds it.
 */
export function addonDiscoverOnType(
  view: AddonDiscoverView,
  nextKind: DiscoverKind,
): AddonDiscoverChoice {
  const offered = catalogsOf(view.addon, nextKind);
  const named = offered.filter((held) => held.name === view.catalog?.name);
  const catalog = named.find((held) => held.id === view.catalog?.id) ?? named[0] ?? offered[0];
  if (!catalog) {
    return addonDiscoverPick(view, {});
  }
  return {
    addon: view.addon.id,
    catalogId: catalog.id,
    filter: filterIn(catalog, view.filter),
  };
}

/** The asks for the view's Catalog, or `null` where there is none to ask. */
export function addonDiscoverRead(
  view: AddonDiscoverView,
): (MarqueeDiscoverRead & { pageable: boolean }) | null {
  const { addon, catalog, filter } = view;
  if (!catalog) {
    return null;
  }
  const pageable = catalog.extra.some((prop) => prop.name === SKIP);
  return {
    ...catalogRead({
      key: `marquee-discover/addon/${JSON.stringify([addon.id, view.kind, catalog.id, filter])}`,
      addon: addon.id,
      catalog: { type: catalog.type, id: catalog.id },
      extra: filter ? [{ name: "genre", value: filter }] : [],
      pages: pageable,
    }),
    pageable,
  };
}

/** `discoverGridBody`, where a Catalog that cannot page has nothing to read on to. */
export function addonDiscoverBody(
  feed: DiscoverFeed,
  state: FeedState,
  pageable: boolean,
): DiscoverGridBody {
  const body = discoverGridBody(feed, state);
  return body === "read-on" && !pageable ? "empty" : body;
}

export function addonDiscoverEmptyCopy(view: AddonDiscoverView): { title: string; body: string } {
  if (view.filter) {
    return {
      title: `Nothing in ${view.filter}`,
      body: `Choose another filter or catalog to see more from ${view.addon.name}.`,
    };
  }
  return {
    title: "Nothing is screening here",
    body: `${view.addon.name} returned no titles for this selection.`,
  };
}

/** Where the view has no Catalog to show, of this type or of either. */
export function addonDiscoverNoCatalogCopy(view: AddonDiscoverView): {
  title: string;
  body: string;
} {
  const { name } = view.addon;
  const any = DISCOVER_TYPES.some(({ id }) => catalogsOf(view.addon, id).length > 0);
  if (!any) {
    return { title: "Nothing to browse", body: `${name} has no catalog to browse here.` };
  }
  const kind = view.kind === MOVIE ? "movie" : "series";
  return { title: `No ${kind} catalog`, body: `${name} has no ${kind} catalog to browse here.` };
}
