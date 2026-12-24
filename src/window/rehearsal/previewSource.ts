/**
 * The rehearsal's Addon as the Metadata source (ADR-0054): invented Catalogs
 * and Titles, one Catalog for each shape Discover has to handle. It answers from
 * this window, with no network.
 *
 * `rehearsal.html?source=addon` puts it in effect; `?source=films` gives it no
 * series Catalog, and `?source=empty` none at all.
 */

import type {
  AddonCatalog,
  AddonManifest,
  CatalogExtra,
  CatalogRow,
  Extra,
  Snapshot,
} from "../../core/wire";

const ID = "org.example.reel-index";
const NAME = "Reel Index";
const PAGE = 20;
const TOTAL = 45;
/** The genre that holds no cards, for the empty grid. */
const NO_CARDS = "Lost Reels";

const extra = (name: string, options: string[] = [], isRequired = false): CatalogExtra => ({
  name,
  isRequired,
  options,
});
const SKIP = extra("skip");
const GENRES = extra("genre", ["Drama", "Mystery", "Noir", NO_CARDS]);

const catalog = (
  type: string,
  id: string,
  name: string,
  ...props: CatalogExtra[]
): AddonCatalog => ({ type, id, name, extra: props });

const CATALOGS: AddonCatalog[] = [
  catalog("movie", "popular", "Popular", GENRES, SKIP),
  catalog("movie", "picks", "Staff picks", SKIP),
  catalog("movie", "years", "New", extra("genre", ["2026", "2025", "2024"], true), SKIP),
  catalog(
    "movie",
    "languages",
    "By language",
    extra("genre", ["English", "Portuguese", "Japanese"], true),
    SKIP,
  ),
  catalog("movie", "unsteady", "Unsteady", SKIP),
  catalog("movie", "search", "Search", extra("search", [], true)),
  catalog("movie", "alike", "More like this", extra("similar", [], true)),
  catalog("movie", "calendar", "Calendar", extra("calendarVideosIds", [], true)),
  catalog("series", "popular", "Popular", GENRES, SKIP),
  catalog("series", "picks", "Staff picks", SKIP),
  catalog("series", "airing", "Airing", extra("genre", ["Day", "Week"], true)),
  catalog("series", "picks-2", "Staff picks", SKIP),
];

export const PREVIEW_SOURCE = { id: ID, name: NAME, catalogs: CATALOGS };

function mode(): string | null {
  return typeof window === "undefined"
    ? null
    : new URLSearchParams(window.location.search).get("source");
}

/** The Addon and preference the address asks for, over the preview's Snapshot. */
export function withPreviewSource(snapshot: Snapshot): Snapshot {
  const asked = mode();
  if (asked !== "addon" && asked !== "films" && asked !== "empty") {
    return snapshot;
  }
  const catalogs =
    asked === "empty"
      ? []
      : CATALOGS.filter((held) => asked === "addon" || held.type === "movie");
  const manifest: AddonManifest = {
    id: ID,
    name: NAME,
    version: "1.0.0",
    resources: [
      { name: "catalog", types: null, idPrefixes: null },
      { name: "meta", types: null, idPrefixes: null },
    ],
    types: ["movie", "series"],
    catalogs,
    idPrefixes: ["tmdb:"],
    behaviorHints: { configurable: false, configurationRequired: false },
    enabled: true,
  };
  return {
    ...snapshot,
    addons: [...snapshot.addons, manifest],
    metadataSource: { chosen: ID, inEffect: ID, choices: [ID] },
  };
}

/** TMDB is in effect while the chosen Addon is absent or disabled (ADR-0054). */
export function withSourceInEffect(snapshot: Snapshot): Snapshot {
  const { chosen } = snapshot.metadataSource;
  const enabled = snapshot.addons.some((addon) => addon.id === chosen && addon.enabled);
  return {
    ...snapshot,
    metadataSource: { ...snapshot.metadataSource, inEffect: enabled ? chosen : null },
  };
}

/** Whether a Catalog can be asked without a person's words or dates. */
export function previewSourceAsks(asked: { type: string; id: string }): boolean {
  const declared = CATALOGS.find((held) => held.type === asked.type && held.id === asked.id);
  return Boolean(
    declared?.extra.every((held) => !held.isRequired || held.name === "genre"),
  );
}

let unsteadyAsks = 0;

/** One page of a Catalog; `Unsteady` fails every other first ask. */
export function previewSourceAnswer(asked: {
  catalog: { type: string; id: string };
  extra: Extra[];
}): CatalogRow {
  const { type, id } = asked.catalog;
  const value = (name: string) => asked.extra.find((held) => held.name === name)?.value;
  const declared = CATALOGS.find((held) => held.type === type && held.id === id);
  const genre = value("genre") ?? declared?.extra.find((held) => held.isRequired)?.options[0];
  const skip = Number(value("skip") ?? 0);
  const row = { addon: ID, type, id, name: declared?.name ?? id };

  if (id === "unsteady" && unsteadyAsks++ % 2 === 0) {
    return {
      ...row,
      sent: 0,
      metas: [],
      failure: { kind: "fetch", detail: "503 the Addon did not answer" },
    };
  }
  const left = genre === NO_CARDS ? 0 : Math.max(0, Math.min(PAGE, TOTAL - skip));
  const metas = Array.from({ length: left }, (_, index) => {
    const number = skip + index + 1;
    return {
      id: `reel-${type}-${id}-${genre ?? "all"}-${number}`,
      type,
      name: `${genre ?? row.name} ${type === "movie" ? "Picture" : "Serial"} ${number}`,
      poster: null,
      posterShape: "poster" as const,
      background: null,
      releaseInfo: "2026",
      imdbRating: null,
      genres: [],
      description: "An invented Title of the rehearsal.",
    };
  });
  return { ...row, sent: metas.length, metas, failure: null };
}
