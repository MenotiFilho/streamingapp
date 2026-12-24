/**
 * The rehearsal's Addon as the Metadata source (ADR-0054): invented Catalogs
 * and Titles, one Catalog for each shape Discover has to handle. It answers from
 * this window, with no network.
 *
 * It is configured and can be chosen in Settings. `rehearsal.html?source=addon`
 * boots with it in effect; `?source=films` also gives it no series Catalog, and
 * `?source=empty` none at all. `?source=ineligible` boots with an Addon chosen
 * that does not qualify, the one state the screens cannot reach by themselves.
 *
 * For the Title page (#533), Discover's Catalog **Staff picks** leads with:
 * - films: *The Paper Lighthouse* (every fact), then *Staff picks Picture 2* (none);
 * - series: *Harbour of Clocks* (cast and scores), then *Harbour of Quiet Clocks*
 *   (the same seasons and synopsis with no facts, to compare positions).
 *
 * For *More like this* (#534) those four are keyed by TMDB, as the Host keys a
 * Title. The first of each kind has a row, and so does every card in it, to any
 * depth. *Staff picks Picture 2* is the one whose ask fails, and *Harbour of
 * Quiet Clocks* the one it answers empty.
 */

import type {
  AddonCatalog,
  AddonManifest,
  CatalogExtra,
  CatalogRow,
  Extra,
  MetaPreview,
  Person,
  Rating,
  Title,
  Video,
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
  catalog("series", "alike", "More like this", extra("similar", [], true)),
];

export const PREVIEW_SOURCE = { id: ID, name: NAME, catalogs: CATALOGS };

function mode(): string | null {
  return typeof window === "undefined"
    ? null
    : new URLSearchParams(window.location.search).get("source");
}

/** A portrait drawn here, so the rehearsal fetches nothing. */
function portrait(hue: number): string {
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="276" height="350">` +
    `<rect width="276" height="350" fill="hsl(${hue} 35% 32%)"/>` +
    `<circle cx="138" cy="135" r="62" fill="hsl(${hue} 40% 68%)"/>` +
    `<path d="M38 350c0-90 45-135 100-135s100 45 100 135z" fill="hsl(${hue} 40% 55%)"/></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

/** A bright backdrop, the hard case for the words over it. */
const BACKDROP = `data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080">' +
    '<rect width="1920" height="1080" fill="#d9c7a3"/>' +
    '<circle cx="1450" cy="330" r="220" fill="#fff6dc"/></svg>',
)}`;

const CAST: [string, string][] = [
  ["Orla Fennick", "Wren"],
  ["Tobiah Marsk", "The Keeper"],
  ["Ilse Vantongeren", "Margit"],
  ["Cassio Durell", "Pell"],
  ["Nnamdi Okorafor-Vale", "Inspector Hale"],
  ["Juno Ashgrove", "Young Wren"],
  ["Percival Ondine", "The Ferryman who never gives his name"],
  ["Mirela Stroud", "Dot"],
  ["Anselm Kray", "Bram"],
  ["Sunniva Holt", "The Cartographer"],
  ["Dario Lenz", "Oskar"],
  ["Petra Quillon", "Nan"],
  ["Ruben Achterberg", "The Porter"],
];

/** The third has no photo and the fifth one that does not load. */
const cast: Person[] = CAST.map(([name, character], index) => ({
  name,
  character,
  photo:
    index === 2 ? null : index === 4 ? "data:image/png;base64,broken" : portrait(index * 47),
  tmdbId: null,
}));

const crew = (name: string): Person => ({ name, character: null, photo: null, tmdbId: null });

const score = (source: Rating["source"], value: number, scale: number): Rating => ({
  source,
  value,
  scale,
});

const RATINGS: Rating[] = [
  score("imdb", 7.9, 10),
  score("tomatoes", 83, 100),
  score("tomatoesAudience", 85, 100),
  score("metacritic", 73, 100),
  score("letterboxd", 4.2, 5),
  score("rogerebert", 3.5, 4),
  score("trakt", 87, 100),
  score("tmdb", 8.2, 10),
  score("mal", 8.7, 10),
];

const FILM_SYNOPSIS =
  "On a coast where the lamps are folded from paper, a keeper's daughter finds that one " +
  "of them has started answering ships that sank forty years ago. To learn who is calling " +
  "she has to row past the breakwater with a borrowed map, a stubborn inspector and a " +
  "ferryman who will not say his name, before the autumn storms put every light out and " +
  "leave the town with nothing but the version of the story it prefers to tell.";

const SERIES_SYNOPSIS =
  "Every clock in a harbour town loses the same hour each night, and only the woman who " +
  "repairs them notices. Season by season she traces the missing time through ledgers, " +
  "tide tables and the memories of neighbours who swear that nothing is wrong, and finds " +
  "that someone has been living in it.";

const EPISODES: Video[] = [1, 2, 3].flatMap((season) =>
  Array.from({ length: 10 }, (_, index) => ({
    id: `reel-harbour:${season}:${index + 1}`,
    name: `The ${["First", "Second", "Third"][season - 1]} Tide, part ${index + 1}`,
    season,
    episode: index + 1,
    thumbnail: null,
    airDate: `202${season + 2}-03-${String(index + 1).padStart(2, "0")}`,
    description: "Another hour goes missing, and somebody remembers it differently.",
  })),
);

const series = (name: string): Partial<Title> => ({
  name,
  description: SERIES_SYNOPSIS,
  releaseInfo: "2023–",
  runtime: "52 min",
  imdbRating: "8.4",
  genres: ["Drama", "Mystery"],
  videos: EPISODES,
});

/** A Title keyed as the Host keys one, so *More like this* can be asked. */
const onTmdb = (tmdb: number): Partial<Title> => ({
  addon: null,
  id: `tmdb:${tmdb}`,
  key: { kind: "tmdb", id: tmdb },
});

const FILM: Partial<Title> = {
  description: FILM_SYNOPSIS,
  background: BACKDROP,
  releaseInfo: "2025",
  runtime: "128 min",
  genres: ["Drama", "Mystery"],
  ratings: RATINGS,
  certification: "PG-13",
  tagline: "Some lights are waiting for an answer.",
  cast,
  directors: [crew("Hollis Vane")],
  writers: [crew("Hollis Vane"), crew("Ada Merriwether")],
};

const TOLD_SERIES: Partial<Title> = {
  ratings: RATINGS.slice(1),
  certification: "TV-14",
  tagline: "Never drawn on a series.",
  cast,
  directors: [crew("Hollis Vane")],
};

/** The Titles with every fact, which are each other's *More like this*. */
const ALIKE: Record<string, [number, string][]> = {
  movie: [
    "The Paper Lighthouse",
    "The Salt Atlas",
    "A Ferry at Dusk",
    "The Borrowed Map",
    "Breakwater",
    "The Last Lamp",
    "Tide Ledger",
    "An Inspector in Autumn",
    "The Quiet Cartographer",
    "Storm Season",
  ].map((name, index) => [9001 + index, name]),
  series: [
    "Harbour of Clocks",
    "The Missing Hour",
    "Ledgers of the Tide",
    "The Night Repairer",
    "Neighbours' Accounts",
    "Low Water",
    "The Pendulum House",
    "Winding Day",
    "Harbour Lights",
  ].map((name, index) => [9101 + index, name]),
};

/** *Staff picks Picture 2*, whose ask fails. */
const FAILS = 9201;
/** *Harbour of Quiet Clocks*, which nothing is like. */
const EMPTY = 9202;

/** The cards of **Staff picks** that open with more than a card says. */
const PICKS: Record<string, Partial<Title>> = {
  "reel-movie-picks-all-1": { name: "The Paper Lighthouse", ...FILM, ...onTmdb(9001) },
  "reel-movie-picks-all-2": onTmdb(FAILS),
  "reel-series-picks-all-1": {
    ...series("Harbour of Clocks"),
    ...TOLD_SERIES,
    ...onTmdb(9101),
  },
  "reel-series-picks-all-2": { ...series("Harbour of Quiet Clocks"), ...onTmdb(EMPTY) },
};

for (const [type, titles] of Object.entries(ALIKE)) {
  for (const [tmdb, name] of titles) {
    PICKS[`tmdb:${tmdb}`] = {
      ...(type === "movie" ? FILM : { ...series(name), ...TOLD_SERIES }),
      name,
      ...onTmdb(tmdb),
    };
  }
}

/** What opening a card adds to it. */
export function previewSourceTitle(id: string): Partial<Title> {
  return PICKS[id] ?? {};
}

/** The Addon, with the Catalogs the address asks for. */
export function previewSourceManifest(): AddonManifest {
  const asked = mode();
  const catalogs =
    asked === "empty"
      ? []
      : CATALOGS.filter((held) => asked !== "films" || held.type === "movie");
  return {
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
}

/** The source the address asks for: this Addon, `ineligible`, or `null` for TMDB. */
export function previewSourceChosen(ineligible: string): string | null {
  const asked = mode();
  if (asked === "ineligible") {
    return ineligible;
  }
  return asked === "addon" || asked === "films" || asked === "empty" ? ID : null;
}

/** Whether a Catalog can be asked without a person's words or dates. */
export function previewSourceAsks(
  asked: { type: string; id: string },
  extra: readonly Extra[] = [],
): boolean {
  const declared = CATALOGS.find((held) => held.type === asked.type && held.id === asked.id);
  return Boolean(
    declared?.extra.every(
      (held) =>
        !held.isRequired ||
        held.name === "genre" ||
        extra.some((sent) => sent.name === held.name && held.name === "similar"),
    ),
  );
}

let unsteadyAsks = 0;

const preview = (id: string, type: string, name: string): MetaPreview => ({
  id,
  type,
  name,
  poster: null,
  posterShape: "poster",
  background: null,
  releaseInfo: "2026",
  imdbRating: null,
  genres: [],
  description: "An invented Title of the rehearsal.",
});

const alikeCards = (type: string): MetaPreview[] =>
  (ALIKE[type] ?? []).map(([tmdb, name]) => preview(`tmdb:${tmdb}`, type, name));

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

  const similar = id === "alike" ? value("similar") : undefined;
  if ((id === "unsteady" && unsteadyAsks++ % 2 === 0) || similar === `tmdb:${FAILS}`) {
    return {
      ...row,
      sent: 0,
      metas: [],
      failure: { kind: "fetch", detail: "503 the Addon did not answer" },
    };
  }
  if (similar !== undefined) {
    // The Title itself is among them, as an Addon may send it.
    const metas = similar === `tmdb:${EMPTY}` ? [] : alikeCards(type);
    return { ...row, sent: metas.length, metas, failure: null };
  }
  const left = genre === NO_CARDS ? 0 : Math.max(0, Math.min(PAGE, TOTAL - skip));
  const metas = Array.from({ length: left }, (_, index) => {
    const number = skip + index + 1;
    const card = `reel-${type}-${id}-${genre ?? "all"}-${number}`;
    return preview(
      card,
      type,
      PICKS[card]?.name ??
        `${genre ?? row.name} ${type === "movie" ? "Picture" : "Serial"} ${number}`,
    );
  });
  return { ...row, sent: metas.length, metas, failure: null };
}
