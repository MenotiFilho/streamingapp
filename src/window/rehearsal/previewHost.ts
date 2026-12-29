/**
 * The preview transport: the rehearsal's live window without a Host.
 *
 * A browser has no Tauri IPC, so on the rehearsal's page (`rehearsal.html`) this
 * transport answers the Actions the browse screens ask — `browse_catalog`,
 * `open_title`, `search_catalogs` and `find_streams` — from two public Addons:
 * Cinemeta for metadata and Torrentio for candidates. It reads the live
 * catalogues, keeps artwork on Metahub's CDN, and invents no posters; the
 * torrent candidates are real. It answers no `play_stream`, so nothing starts
 * playing here. Continue watching is sample progress built from the same live
 * films.
 *
 * It keeps a sample account Library that can be saved to and removed from (#553),
 * signed in unless `?library=signedout`.
 *
 * The utility screens (#147) also take the Actions the Host already has:
 * `add_addon` fetches a real manifest, and the register, preferences,
 * credentials and paired devices are kept in this window and published as
 * Snapshots. The address, pairing code and devices are samples named as such;
 * no new Action is invented, and the preview never runs in Tauri, where the
 * real TauriLink answers with the Host's own state.
 */

import {
  SNAPSHOT_EVENT,
  type Action,
  type AddonManifest,
  type CatalogRow,
  type FeaturedCatalog,
  type LibraryEntry,
  type PlaybackSnapshot,
  type Response,
  type Snapshot,
  type Title,
  type Video,
} from "../../core/wire";
import type { ActionError } from "../../core/errors";
import {
  SUBTITLE_SCALE_MAX,
  SUBTITLE_SCALE_MIN,
  TORRENT_CACHE_MAX_MEGABYTES,
  TORRENT_CACHE_MIN_MEGABYTES,
} from "../../core/controls";
import type { Transport } from "../transport";
import {
  cinemetaPreviews,
  CINEMETA_MOVIE_GENRES,
  CINEMETA_SERIES_GENRES,
  PREVIEW_ADDON,
  previewStream,
  rehearsalChapterAt,
  rehearsalPlayback,
  sampleLibrary,
  sampleResumeEntries,
  type CinemetaMeta,
  type PreviewStream,
} from "./preview";
import { inventedAnswer } from "./invented";
import { previewAddonSync, previewSyncStart } from "./previewAddonSync";
import {
  manifestFrom,
  PREVIEW_ADDRESS,
  PREVIEW_FIREWALL_COMMAND,
  PREVIEW_NAMED_ADDRESS,
  PREVIEW_DEVICES,
  PREVIEW_PAIRING_CODE,
  addonDisabled,
  publishedFeaturedCatalog,
  publishedMetadataSource,
  removedAddon,
  reorderedAddons,
} from "./previewState";
import { previewAccount } from "./previewAccount";
import { previewCode } from "./previewCode";
import { previewProfiles, previewRefusal } from "./previewProfiles";
import { previewDataFile } from "./previewDataFile";
import {
  PREVIEW_SOURCE,
  previewSourceAnswer,
  previewSourceAsks,
  previewSourceChosen,
  previewSourceManifest,
  previewSourceTitle,
} from "./previewSource";

const CINEMETA = "https://v3-cinemeta.strem.io";
const ADDON = PREVIEW_ADDON;

const TORRENTIO = "https://torrentio.strem.fun";
const TORRENTIO_ID = "torrentio";

const SKIP = { name: "skip", isRequired: false, options: [] };
const SEARCH = { name: "search", isRequired: false, options: [] };

function genreExtra(options: readonly string[]) {
  return { name: "genre", isRequired: false, options: [...options] };
}

const CATALOGS = [
  {
    type: "movie",
    id: "top",
    name: "Popular",
    extra: [genreExtra(CINEMETA_MOVIE_GENRES), SEARCH, SKIP],
  },
  {
    type: "movie",
    id: "imdbRating",
    name: "Top Rated",
    extra: [genreExtra(CINEMETA_MOVIE_GENRES), SKIP],
  },
  {
    type: "series",
    id: "top",
    name: "Popular Series",
    extra: [genreExtra(CINEMETA_SERIES_GENRES), SEARCH, SKIP],
  },
  {
    type: "series",
    id: "imdbRating",
    name: "Top Rated Series",
    extra: [genreExtra(CINEMETA_SERIES_GENRES), SKIP],
  },
] as const;

const TORRENTIO_MANIFEST: AddonManifest = {
  id: TORRENTIO_ID,
  name: "Torrentio",
  version: "0.0.14",
  resources: [{ name: "stream", types: ["movie", "series"], idPrefixes: ["tt"] }],
  types: ["movie", "series"],
  catalogs: [],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

type CinemetaPage = {
  metas: CinemetaMeta[];
  hasMore: boolean;
};

const pages = new Map<string, Promise<CinemetaPage>>();

function pageKey(type: string, id: string, skip: number, genre: string | null): string {
  return `${type}/${id}/${skip}/${genre ?? ""}`;
}

async function readJson<T>(url: string): Promise<T> {
  if (rehearsalQuery("titles") === "invented") {
    return inventedAnswer(url) as T;
  }
  const response = await fetch(url, { headers: { Accept: "application/json" } });
  if (!response.ok) {
    throw new Error(`${response.status} ${response.statusText || "the Addon did not answer"}`);
  }
  return (await response.json()) as T;
}

function fetchPage(
  type: string,
  id: string,
  skip: number,
  genre: string | null = null,
): Promise<CinemetaPage> {
  const key = pageKey(type, id, skip, genre);
  const held = pages.get(key);
  if (held) {
    return held;
  }
  const extra = [
    genre ? `genre=${encodeURIComponent(genre)}` : null,
    skip > 0 ? `skip=${skip}` : null,
  ]
    .filter((part): part is string => part !== null)
    .join("&");
  const request = readJson<{ metas?: CinemetaMeta[]; hasMore?: boolean }>(
    `${CINEMETA}/catalog/${type}/${id}${extra ? `/${extra}` : ""}.json`,
  ).then((body) => ({
    metas: Array.isArray(body.metas) ? body.metas : [],
    hasMore: body.hasMore === true,
  }));
  // A failed page is not cached: the next call is a retry, not a permanent hole.
  request.catch(() => pages.delete(key));
  pages.set(key, request);
  return request;
}

function failure(detail: string): ActionError {
  return { kind: "fetch", detail };
}

function answerCatalog(
  action: Extract<Action, { type: "browse_catalog" }>,
): Promise<Response> {
  if (addonDisabled(current?.addons ?? [], action.addon)) {
    return Promise.reject({
      kind: "addon_disabled",
      id: action.addon,
    } satisfies ActionError);
  }
  if (action.addon === PREVIEW_SOURCE.id) {
    // As the Host refuses a Catalog it has no value to ask with, so Home draws no row.
    if (!previewSourceAsks(action.catalog, action.extra)) {
      return Promise.reject({
        kind: "extra",
        detail: "the Catalog needs a value",
      } satisfies ActionError);
    }
    return Promise.resolve({
      snapshots: [],
      answer: { catalogs: [previewSourceAnswer(action)] },
    });
  }
  const skip = Number(action.extra.find((extra) => extra.name === "skip")?.value ?? 0);
  const genre = action.extra.find((extra) => extra.name === "genre")?.value.trim() || null;
  const { type, id } = action.catalog;
  const name = CATALOGS.find((catalog) => catalog.type === type && catalog.id === id)?.name ?? id;
  return fetchPage(type, id, Number.isFinite(skip) ? Math.max(0, skip) : 0, genre)
    .then((page) => {
      const metas = cinemetaPreviews(page.metas, type);
      return {
        snapshots: [],
        answer: {
          catalogs: [
            {
              addon: ADDON,
              type,
              id,
              name,
              sent: page.metas.length,
              metas,
              // The Addon's own `hasMore` is the honest end of the row; a page
              // that filled no items is also an end even when Cinemeta says more.
              failure: null,
            },
          ],
        },
      } satisfies Response;
    })
    .catch((caught: unknown) => ({
      snapshots: [],
      answer: {
        catalogs: [
          {
            addon: ADDON,
            type,
            id,
            name,
            sent: 0,
            metas: [],
            failure: failure(caught instanceof Error ? caught.message : "the Addon did not answer"),
          },
        ],
      },
    }));
}

/**
 * A keyless search, as the Host's `search_catalogs` would answer it: one row
 * per searchable Cinemeta catalogue, in the order the catalogues are declared.
 * The window never sees a Cinemeta URL or field name.
 */
async function answerSearchCatalogs(
  action: Extract<Action, { type: "search_catalogs" }>,
): Promise<Response> {
  if (addonDisabled(current?.addons ?? [], ADDON)) {
    return { snapshots: [], answer: { catalogs: [] } };
  }
  const query = action.query.trim();
  const searchable = CATALOGS.filter((catalog) =>
    catalog.extra.some((extra) => extra.name === "search"),
  );
  const rows = await Promise.all(
    searchable.map(async (catalog): Promise<CatalogRow> => {
      try {
        const body = await readJson<{ metas?: CinemetaMeta[] }>(
          `${CINEMETA}/catalog/${catalog.type}/${catalog.id}/search=${encodeURIComponent(query)}.json`,
        );
        const metas = Array.isArray(body.metas) ? body.metas : [];
        return {
          addon: ADDON,
          type: catalog.type,
          id: catalog.id,
          name: catalog.name,
          sent: metas.length,
          metas: cinemetaPreviews(metas, catalog.type),
          failure: null,
        };
      } catch (caught: unknown) {
        return {
          addon: ADDON,
          type: catalog.type,
          id: catalog.id,
          name: catalog.name,
          sent: 0,
          metas: [],
          failure: failure(caught instanceof Error ? caught.message : "the Addon did not answer"),
        };
      }
    }),
  );
  return { snapshots: [], answer: { catalogs: rows } };
}

/**
 * The Streams a Video has in the preview: Torrentio's real candidates, carried
 * the way the Host carries them. They are torrents, which the Host plays
 * through its Torrent engine; the preview has none, and plays nothing.
 */
async function answerStreams(
  action: Extract<Action, { type: "find_streams" }>,
): Promise<Response> {
  if (addonDisabled(current?.addons ?? [], TORRENTIO_ID)) {
    return { snapshots: [], answer: { streams: [] } };
  }
  const { type, id } = action.video;
  try {
    const body = await readJson<{ streams?: PreviewStream[] }>(
      `${TORRENTIO}/stream/${type}/${id}.json`,
    );
    const streams = (Array.isArray(body.streams) ? body.streams : [])
      .map(previewStream)
      .filter((stream) => stream !== null);
    return {
      snapshots: [],
      answer: { streams: [{ addon: TORRENTIO_ID, streams, failure: null }] },
    };
  } catch (caught: unknown) {
    return {
      snapshots: [],
      answer: {
        streams: [
          {
            addon: TORRENTIO_ID,
            streams: [],
            failure: failure(caught instanceof Error ? caught.message : "the Addon did not answer"),
          },
        ],
      },
    };
  }
}

/**
 * The preview's account Library: the first films of the sample catalogue.
 * The Vite window has no Stremio account, so the rows say they are a rehearsal;
 * the Tauri window asks the Host (#165, ADR-0029).
 */
async function answerLibrary(): Promise<Response> {
  if (sessionExpired) {
    return {
      snapshots: [],
      answer: {
        library: { entries: [], failure: { kind: "library", detail: EXPIRED_DETAIL } },
      },
    };
  }
  try {
    return {
      snapshots: [],
      answer: { library: { entries: [...(await heldLibrary())], failure: null } },
    };
  } catch (caught: unknown) {
    return {
      snapshots: [],
      answer: {
        library: {
          entries: [],
          failure: failure(caught instanceof Error ? caught.message : "the catalogue did not answer"),
        },
      },
    };
  }
}

/** What the rehearsal's account holds; saving and removing change it. */
let libraryRows: LibraryEntry[] | null = null;

async function heldLibrary(): Promise<LibraryEntry[]> {
  if (!libraryRows) {
    const page = await fetchPage("movie", "top", 0);
    // Two of the invented films, so that the third is there to be saved.
    libraryRows = sampleLibrary(page.metas, rehearsalQuery("titles") === "invented" ? 2 : 8);
  }
  return libraryRows;
}

/** Long enough to see the wait. */
const WRITE_MS = 1500;

/** `?library=fail`, `expired` or `unsaveable` refuses the write. */
async function answerLibraryWrite(
  action: Extract<Action, { type: "save_to_library" | "remove_from_library" }>,
): Promise<Response> {
  const rows = await heldLibrary();
  await new Promise((resolve) => setTimeout(resolve, WRITE_MS));
  if (!current?.protection.stremioHeld) {
    return refuse({ kind: "sync_unavailable" });
  }
  if (sessionExpired) {
    return refuse({ kind: "library", detail: EXPIRED_DETAIL });
  }
  const mode = rehearsalQuery("library");
  if (mode === "fail") {
    return refuse({ kind: "library", detail: "Stremio could not be reached" });
  }
  const { type, id } = action.title;
  if (mode === "unsaveable" && action.type === "save_to_library") {
    return refuse({ kind: "unsaveable_title", title: { type, id } });
  }
  libraryRows = rows.filter((row) => row.id !== id || row.type !== type);
  if (action.type === "save_to_library") {
    const { name, poster } = action.title;
    libraryRows.unshift({
      id,
      type,
      name,
      poster,
      posterShape: null,
      mtime: Date.now(),
      videoId: null,
      position: null,
      duration: null,
      continueWatching: false,
    });
  }
  return change((state) => ({ libraryRevision: (state.libraryRevision ?? 0) + 1 }));
}

function videosOf(raw: { videos?: unknown }): Video[] {
  if (!Array.isArray(raw.videos)) {
    return [];
  }
  return raw.videos.flatMap((video) => {
    if (!video || typeof video !== "object") {
      return [];
    }
    const held = video as {
      id?: string;
      name?: string;
      season?: number;
      episode?: number;
      thumbnail?: string;
      released?: string;
      firstAired?: string;
    };
    if (!held.id) {
      return [];
    }
    return [
      {
        id: held.id,
        name: held.name ?? null,
        season: typeof held.season === "number" ? held.season : null,
        episode: typeof held.episode === "number" ? held.episode : null,
        thumbnail: held.thumbnail ?? null,
        // The Host reads the protocol's `released` and Cinemeta's `firstAired`;
        // the preview mirrors it so an announced episode is drawn as one.
        airDate: airDateOf(held.released ?? held.firstAired),
      },
    ];
  });
}

/** The calendar day an ISO 8601 date or instant names, or none. */
function airDateOf(text: string | undefined): string | null {
  if (!text || !/^\d{4}-\d{2}-\d{2}/.test(text)) {
    return null;
  }
  return text.slice(0, 10);
}

const cachedTitles = new Map<string, Title>();

function fallbackTitleFromPreview(
  action: Extract<Action, { type: "open_title" }>,
): Title | null {
  const preview = action.preview;
  if (!preview) {
    return null;
  }
  return {
    addon: action.addon,
    id: action.title.id,
    ratings: [],
    certification: null,
    tagline: null,
    cast: [],
    directors: [],
    writers: [],
    key: { kind: "addon", addon: action.addon, id: action.title.id },
    type: action.title.type,
    name: preview.name || action.title.id,
    poster: preview.poster ?? null,
    background: preview.background ?? null,
    logo: preview.logo ?? null,
    description: preview.description ?? null,
    releaseInfo: preview.releaseInfo ?? null,
    runtime: null,
    imdbRating: preview.imdbRating ?? null,
    genres: preview.genres ?? [],
    videos: [],
  };
}

async function answerOpenTitle(
  action: Extract<Action, { type: "open_title" }>,
): Promise<Response> {
  const { type, id } = action.title;
  const cacheKey = `${type}:${id}`;
  const kept = cachedTitles.get(cacheKey);

  if (addonDisabled(current?.addons ?? [], action.addon)) {
    const fallback = kept ?? fallbackTitleFromPreview(action);
    if (fallback) {
      return { snapshots: [], answer: { title: fallback } };
    }
    return refuse({ kind: "addon_disabled", id: action.addon });
  }
  if (action.addon === PREVIEW_SOURCE.id) {
    const invented = fallbackTitleFromPreview(action);
    return {
      snapshots: [],
      answer: invented ? { title: { ...invented, ...previewSourceTitle(action.title.id) } } : null,
    };
  }
  let body: { meta?: Record<string, unknown> };
  try {
    body = await readJson<{ meta?: Record<string, unknown> }>(
      `${CINEMETA}/meta/${type}/${id}.json`,
    );
  } catch {
    const fallback = kept ?? fallbackTitleFromPreview(action);
    if (fallback) {
      return { snapshots: [], answer: { title: fallback } };
    }
    return { snapshots: [], answer: null };
  }
  const raw = body.meta;
  if (!raw || typeof raw.name !== "string") {
    const fallback = kept ?? fallbackTitleFromPreview(action);
    return { snapshots: [], answer: fallback ? { title: fallback } : null };
  }
  const title: Title = {
    addon: ADDON,
    id,
    ratings: [],
    certification: null,
    tagline: null,
    cast: [],
    directors: [],
    writers: [],
    key: { kind: "addon", addon: ADDON, id },
    type,
    name: raw.name,
    poster: typeof raw.poster === "string" ? raw.poster : null,
    background: typeof raw.background === "string" ? raw.background : null,
    logo: typeof raw.logo === "string" ? raw.logo : null,
    description: typeof raw.description === "string" ? raw.description : null,
    releaseInfo: typeof raw.releaseInfo === "string" ? raw.releaseInfo : null,
    runtime: typeof raw.runtime === "string" ? raw.runtime : null,
    imdbRating: typeof raw.imdbRating === "string" ? raw.imdbRating : null,
    genres: Array.isArray(raw.genres)
      ? raw.genres.filter((genre): genre is string => typeof genre === "string")
      : [],
    videos: videosOf(raw),
  };
  cachedTitles.set(cacheKey, title);
  return { snapshots: [], answer: { title } };
}

/** The player when nothing is playing: the same idle shape every Snapshot carries. */
function idlePlayback(): PlaybackSnapshot {
  return {
    state: "idle",
    autoplay: null,
    picture: "in_window",
    failure: null,
    nowPlaying: null,
    episode: null,
    position: null,
    duration: null,
    buffered: null,
    tracks: [],
    chapters: [],
    chapter: null,
    speed: null,
    volume: null,
    muted: null,
    subtitleDelay: null,
    stalled: false,
    torrent: null,
    crop: null,
    aspect: null,
    resolution: null,
    statistics: null,
  };
}

/** A switch on the rehearsal page's address. */
function rehearsalQuery(name: string): string | null {
  return typeof window === "undefined"
    ? null
    : new URLSearchParams(window.location.search).get(name);
}

const EXPIRED_DETAIL = "Stremio refused the request: Session does not exist";

/** `?library=expired` (or `?session=expired`): signed in, and the account no longer answers. */
let sessionExpired =
  rehearsalQuery("library") === "expired" || rehearsalQuery("session") === "expired";

/** `?account=`: who is signed in, and how the read of it goes. */
async function answerAccount(): Promise<Response> {
  const { answer, afterMs } = previewAccount(rehearsalQuery("account"), sessionExpired);
  await new Promise((done) => setTimeout(done, afterMs));
  return "error" in answer
    ? refuse(answer.error)
    : { snapshots: [], answer: { stremio_account: answer.account } };
}

/** The approval of the code on the screen, on its way. */
let approval: ReturnType<typeof setTimeout> | undefined;

/** A sign-in of any kind, or giving the code up, ends the wait. */
function endCodeWait(): void {
  clearTimeout(approval);
}

function signedIn(): Response {
  endCodeWait();
  sessionExpired = false;
  return change((state) => ({
    protection: { ...state.protection, stremioHeld: true },
    accountRevision: (state.accountRevision ?? 0) + 1,
  }));
}

function rehearsalHoldsTmdbKey(): boolean {
  return rehearsalQuery("gate") !== "tmdb";
}

async function buildSnapshot(): Promise<Snapshot> {
  let watchProgress: Snapshot["watchProgress"] = [];
  try {
    const page = await fetchPage("movie", "top", 0);
    watchProgress = sampleResumeEntries(page.metas, 4);
  } catch {
    // Home can still draw its rows; Continue watching is the only
    // thing that needs this page before the rows arrive.
  }

  const source = previewSourceManifest();
  const snapshot: Snapshot = {
    revision: 1,
    profiles: previewProfiles(rehearsalQuery("profiles")),
    openProfile: rehearsalQuery("open"),
    signInAgainToSwitch: rehearsalQuery("again") !== null,
    playback:
      rehearsalQuery("playing") === null || !watchProgress[0]
        ? idlePlayback()
        : {
            ...rehearsalPlayback(watchProgress[0]!, {
              video: { type: "movie", id: watchProgress[0]!.video.id },
              addon: ADDON,
              name: "Rehearsal",
              description: null,
              filename: null,
              bingeGroup: null,
            }),
            state: "paused",
            picture: "own_window",
          },
    preferences: {
      subtitleLanguages: [],
      audioLanguages: [],
      subtitleColor: "#FFFFFF",
      subtitleScale: 1,
      streamBuffer: { seconds: 300, megabytes: 512 },
      torrentCache: { megabytes: 2000 },
      upNextPlayback: "direct",
      autoplay: true,
      armEnabled: true,
      showAddonText: false,
      showCast: true,
      showMoreLikeThis: true,
    },
    addons: [
      {
        id: ADDON,
        name: "Cinemeta",
        version: "3.0.14",
        resources: [
          { name: "catalog", types: null, idPrefixes: null },
          { name: "meta", types: null, idPrefixes: null },
        ],
        types: ["movie", "series"],
        catalogs: CATALOGS.map((catalog) => ({ ...catalog, extra: [...catalog.extra] })),
        idPrefixes: ["tt"],
        behaviorHints: { configurable: false, configurationRequired: false },
        enabled: true,
      },
      TORRENTIO_MANIFEST,
      source,
    ],
    featuredCatalog: { addon: ADDON, catalog: { type: "movie", id: "top" } },
    metadataSource: publishedMetadataSource(previewSourceChosen(ADDON), [source]),
    addonSync: {
      on: false,
      choiceOwed: false,
      running: false,
      failure: null,
      lastSynced: null,
      notices: [],
    },
    protection: { backend: "file", tmdbHeld: rehearsalHoldsTmdbKey(), stremioHeld: rehearsalQuery("library") !== "signedout" },
    // The preview's sample progress is one Video per Title, so the per-Video
    // list and the per-Title row hold the same cards here, with no Up next to
    // move on to.
    continueWatching: watchProgress.map((entry) => ({ ...entry, upNext: false })),
    watchProgress,
    devices: PREVIEW_DEVICES.map((device) => ({ ...device })),
    pairingCode: PREVIEW_PAIRING_CODE,
    address: PREVIEW_ADDRESS,
    namedAddress: PREVIEW_NAMED_ADDRESS,
    hostVersion: "0.1.0",
    firewallCommand: PREVIEW_FIREWALL_COMMAND,
  };
  return { ...snapshot, ...previewSyncStart(rehearsalQuery("sync"), snapshot) };
}

/**
 * The one Snapshot the preview keeps. A real Host publishes a new revision on
 * every Change; the preview does the same locally so the window's screens read
 * their answers from Snapshots exactly as they do in Tauri.
 */
let current: Snapshot | null = null;
let storedFeaturedCatalog: FeaturedCatalog | null = {
  addon: ADDON,
  catalog: { type: "movie", id: "top" },
};
let booting: Promise<Snapshot> | null = null;
let subscriber: ((event: { payload: Snapshot }) => void) | null = null;

async function ensureSnapshot(): Promise<Snapshot> {
  if (current) {
    return current;
  }
  booting ??= buildSnapshot().then((state) => {
    storedFeaturedCatalog = state.featuredCatalog;
    current = state;
    return state;
  });
  return booting;
}

function publish(next: Snapshot): Response {
  current = next;
  subscriber?.({ payload: next });
  return { snapshots: [next], answer: null };
}

function change(patch: (state: Snapshot) => Partial<Snapshot>): Response {
  if (!current) {
    throw {
      kind: "unreachable",
      detail: "the preview has not read its first Snapshot",
    } satisfies ActionError;
  }
  const next = { ...current, ...patch(current), revision: current.revision + 1 };
  // Recomputed on every Change: disabling or removing an Addon moves it.
  const metadataSource = publishedMetadataSource(next.metadataSource.chosen, next.addons);
  return publish({ ...next, metadataSource });
}

function refuse(error: ActionError): never {
  throw error;
}

/* --------------------------------------------------------------------------
 * The Player OSD rehearsal
 *
 * The plain Vite window has no Host and no mpv, so the rehearsal publishes a
 * Snapshot of a sample Stream and answers the playback Actions the Host already
 * has. Nothing here is a new Action: the OSD sends exactly what it sends in
 * Tauri, and the preview answers it locally. The clock ticks once a second while
 * the sample is playing, so the timecode and the playhead move.
 * -------------------------------------------------------------------------- */

let ticker: ReturnType<typeof setInterval> | null = null;

/** Stop the rehearsal's clock; the preview's link calls this when it closes. */
export function stopTicker(): void {
  if (ticker !== null) {
    clearInterval(ticker);
    ticker = null;
  }
}

function startTicker(): void {
  stopTicker();
  ticker = setInterval(() => {
    const state = current;
    if (!state || state.playback.state !== "playing") {
      stopTicker();
      return;
    }
    const playback = state.playback;
    const duration = playback.duration;
    const position = (playback.position ?? 0) + 1;
    if (duration !== null && position >= duration) {
      change((held) => ({
        playback: {
          ...held.playback,
          state: "ended",
          position: duration,
          buffered: held.playback.buffered
            ? { start: held.playback.buffered.start, end: duration }
            : null,
          chapter: rehearsalChapterAt(held.playback.chapters, duration),
        },
      }));
      stopTicker();
      return;
    }
    change((held) => ({
      playback: {
        ...held.playback,
        position,
        buffered: held.playback.buffered
          ? { start: Math.max(0, position - 900), end: Math.min(duration ?? position, position + 1200) }
          : null,
        chapter: rehearsalChapterAt(held.playback.chapters, position),
      },
    }));
  }, 1000);
}

/**
 * The playback Actions the preview answers while the rehearsal Stream is open.
 * Everything else falls through to the browse/utility handler or the default.
 */
function answerPlayback(action: Action): Response | null {
  if (!current || current.playback.nowPlaying === null) {
    return null;
  }
  const playback = current.playback;

  switch (action.type) {
    case "set_paused": {
      if (playback.state !== "playing" && playback.state !== "paused") {
        return null;
      }
      if (action.paused) {
        stopTicker();
      } else {
        startTicker();
      }
      return change((state) => ({
        playback: { ...state.playback, state: action.paused ? "paused" : "playing" },
      }));
    }

    case "seek": {
      const duration = playback.duration ?? 0;
      const target =
        action.target.kind === "to"
          ? action.target.seconds
          : (playback.position ?? 0) + action.target.seconds;
      const position = Math.min(duration, Math.max(0, target));
      return change((state) => ({
        playback: {
          ...state.playback,
          position,
          buffered: state.playback.buffered
            ? { start: Math.max(0, position - 900), end: Math.min(duration, position + 1200) }
            : null,
          chapter: rehearsalChapterAt(state.playback.chapters, position),
        },
      }));
    }

    case "stop_playback":
      stopTicker();
      return change(() => ({ playback: idlePlayback() }));

    case "set_audio_track":
      return change((state) => ({
        playback: {
          ...state.playback,
          tracks: state.playback.tracks.map((track) =>
            track.kind === "audio"
              ? { ...track, selected: track.id === action.track }
              : track,
          ),
        },
      }));

    case "set_subtitle_track":
      return change((state) => ({
        playback: {
          ...state.playback,
          tracks: state.playback.tracks.map((track) =>
            track.kind === "subtitle"
              ? { ...track, selected: action.track !== null && track.id === action.track }
              : track,
          ),
        },
      }));

    case "set_subtitle_delay":
      return change((state) => ({
        playback: { ...state.playback, subtitleDelay: action.seconds },
      }));

    case "set_speed":
      return change((state) => ({
        playback: { ...state.playback, speed: action.rate },
      }));

    case "set_volume":
      return change((state) => ({
        playback: {
          ...state.playback,
          volume: Math.min(130, Math.max(0, action.level)),
        },
      }));

    case "set_muted":
      return change((state) => ({
        playback: { ...state.playback, muted: action.muted },
      }));

    case "set_chapter": {
      const chapter = playback.chapters.find((held) => held.index === action.index);
      if (!chapter) {
        return null;
      }
      return change((state) => ({
        playback: {
          ...state.playback,
          position: chapter.time,
          chapter: chapter.index,
        },
      }));
    }

    case "set_crop":
      return change((state) => ({
        playback: {
          ...state.playback,
          crop: action.crop.kind === "off" ? null : { ...action.crop },
        },
      }));

    case "autocrop":
      return change((state) => ({
        playback: {
          ...state.playback,
          crop: state.playback.crop
            ? null
            : { width: 1920, height: 800, x: 0, y: 2 },
        },
      }));

    case "set_aspect":
      return change((state) => ({
        playback: { ...state.playback, aspect: action.aspect },
      }));

    case "preview":
      // A Question: no still comes from a preview with no picture behind it.
      return { snapshots: [], answer: { preview: { at: action.at, image: null } } };

    default:
      return null;
  }
}

/** `add_addon`: fetch the real manifest and put it in the preview's register. */
async function addAddon(
  action: Extract<Action, { type: "add_addon" }>,
): Promise<Response> {
  const url = action.url.trim();
  let raw: unknown;
  try {
    raw = await readJson<unknown>(url);
  } catch (caught) {
    return refuse({
      kind: "fetch",
      url,
      detail: caught instanceof Error ? caught.message : "the Addon did not answer",
    });
  }
  const manifest = manifestFrom(url, raw);
  const state = await ensureSnapshot();
  const known = state.addons.some((addon) => addon.id === manifest.id);
  const addons = known
    ? state.addons.map((addon) =>
        addon.id === manifest.id ? { ...manifest, enabled: addon.enabled } : addon,
      )
    : [...state.addons, manifest];
  return publish({
    ...state,
    revision: state.revision + 1,
    addons,
    featuredCatalog: publishedFeaturedCatalog(storedFeaturedCatalog, addons),
  });
}

function reorderAddon(
  action: Extract<Action, { type: "reorder_addon" }>,
): Response {
  const addons = reorderedAddons(current?.addons ?? [], action.id, action.position);
  if (!current || !addons) {
    return refuse({
      kind: "invalid_position",
      id: action.id,
      position: action.position,
      count: current?.addons.length ?? 0,
    });
  }
  return change(() => ({ addons }));
}

function removeAddon(
  action: Extract<Action, { type: "remove_addon" }>,
): Response {
  const addons = removedAddon(current?.addons ?? [], action.id);
  if (!addons) {
    return refuse({ kind: "unknown_addon", id: action.id });
  }
  if (storedFeaturedCatalog?.addon === action.id) {
    storedFeaturedCatalog = null;
  }
  return change(() => ({
    addons,
    featuredCatalog: publishedFeaturedCatalog(storedFeaturedCatalog, addons),
  }));
}

function setFeatured(
  action: Extract<Action, { type: "set_featured_catalog" }>,
): Response {
  const addon = current?.addons.find((held) => held.id === action.addon);
  if (addon && !addon.enabled) {
    return refuse({ kind: "addon_disabled", id: addon.id });
  }
  const catalog = addon?.catalogs.find(
    (held) => held.type === action.catalog.type && held.id === action.catalog.id,
  );
  if (!addon || !catalog) {
    return refuse({
      kind: "unknown_catalog",
      addon: action.addon,
      catalog: { ...action.catalog },
    });
  }
  storedFeaturedCatalog = { addon: action.addon, catalog: { ...action.catalog } };
  return change(() => ({
    featuredCatalog: storedFeaturedCatalog,
  }));
}

function setMetadataSource(
  action: Extract<Action, { type: "set_metadata_source" }>,
): Response {
  const { addon } = action;
  if (addon !== null && !current?.metadataSource.choices.includes(addon)) {
    return refuse({ kind: "not_a_metadata_source", id: addon });
  }
  return change((state) => ({
    metadataSource: { ...state.metadataSource, chosen: addon },
  }));
}

/** The existing utility Actions, answered locally and published as a Snapshot. */
async function dispatch(action: Action): Promise<Response> {
  await ensureSnapshot();
  const playback = answerPlayback(action);
  if (playback !== null) {
    return playback;
  }
  const sync = previewAddonSync(action, {
    query: rehearsalQuery("sync"),
    snapshot: () => current!,
    change,
  });
  if (sync !== null) {
    return sync;
  }
  switch (action.type) {
    case "profiles_opened":
      return { snapshots: [], answer: null };
    case "choose_profile": {
      await new Promise((done) =>
        setTimeout(done, rehearsalQuery("check") === "slow" ? 600_000 : 400),
      );
      const refused = previewRefusal(current!.profiles, action.profile, action.pin);
      return refused ? refuse(refused) : change(() => ({ openProfile: action.profile }));
    }
    case "add_addon":
      return addAddon(action);
    case "reorder_addon":
      return reorderAddon(action);
    case "remove_addon":
      return removeAddon(action);
    case "set_metadata_source":
      return setMetadataSource(action);
    case "set_addon_enabled": {
      if (!current?.addons.some((addon) => addon.id === action.addon)) {
        return refuse({ kind: "unknown_addon", id: action.addon });
      }
      return change((state) => {
        const addons = state.addons.map((addon) =>
          addon.id === action.addon ? { ...addon, enabled: action.enabled } : addon,
        );
        return {
          addons,
          featuredCatalog: publishedFeaturedCatalog(storedFeaturedCatalog, addons),
        };
      });
    }
    case "set_tmdb_key": {
      const trimmed = action.key.trim();
      if (!trimmed) {
        return refuse({ kind: "invalid_tmdb_key", detail: "a key is not empty" });
      }
      if (/\s/.test(trimmed)) {
        return refuse({ kind: "invalid_tmdb_key", detail: "a key carries no spaces" });
      }
      return change((state) => ({
        protection: { ...state.protection, tmdbHeld: true },
      }));
    }
    case "sign_in_stremio": {
      if (!action.email.trim() || !action.password) {
        return refuse({
          kind: "invalid_stremio_login",
          detail: "an email and a password are needed",
        });
      }
      return signedIn();
    }
    case "start_stremio_code": {
      endCodeWait();
      const script = previewCode(rehearsalQuery("code"));
      if (script.approveAfterMs !== null) {
        approval = setTimeout(signedIn, script.approveAfterMs);
      }
      return { snapshots: [], answer: { stremio_code: script.answer } };
    }
    case "cancel_stremio_code":
      endCodeWait();
      return { snapshots: [], answer: null };
    case "sign_out_stremio":
      endCodeWait();
      return change((state) => ({
        protection: { ...state.protection, stremioHeld: false },
      }));
    case "set_subtitle_languages":
    case "set_audio_languages": {
      // The Host's own refusals, in the Host's own order of judging: a bad
      // entry, then a duplicate (case-insensitive), then a fourth.
      const languages = action.languages.map((language) => language.trim());
      const bad = languages.find((language) => !language);
      if (bad !== undefined) {
        return refuse({ kind: "invalid_language", language: bad });
      }
      const seen = new Set<string>();
      for (const language of languages) {
        const key = language.toLowerCase();
        if (seen.has(key)) {
          return refuse({ kind: "duplicate_language", language });
        }
        seen.add(key);
      }
      if (languages.length > 3) {
        return refuse({
          kind: "too_many_languages",
          count: languages.length,
          max: 3,
        });
      }
      const field =
        action.type === "set_subtitle_languages"
          ? "subtitleLanguages"
          : "audioLanguages";
      return change((state) => ({
        preferences: { ...state.preferences, [field]: languages },
      }));
    }
    case "set_subtitle_color": {
      if (!/^#[0-9a-fA-F]{6}$/.test(action.color)) {
        return refuse({ kind: "invalid_subtitle_color", color: action.color });
      }
      return change((state) => ({
        preferences: { ...state.preferences, subtitleColor: action.color.toUpperCase() },
      }));
    }
    case "set_subtitle_scale": {
      if (
        !Number.isFinite(action.scale) ||
        action.scale < SUBTITLE_SCALE_MIN ||
        action.scale > SUBTITLE_SCALE_MAX
      ) {
        return refuse({ kind: "invalid_subtitle_scale", scale: String(action.scale) });
      }
      return change((state) => ({
        preferences: { ...state.preferences, subtitleScale: action.scale },
      }));
    }
    case "set_stream_buffer": {
      if (
        !Number.isFinite(action.seconds) ||
        !Number.isFinite(action.megabytes) ||
        action.seconds <= 0 ||
        action.megabytes <= 0
      ) {
        return refuse({
          kind: "invalid_stream_buffer",
          seconds: String(action.seconds),
          value: String(action.megabytes),
        });
      }
      return change((state) => ({
        preferences: {
          ...state.preferences,
          streamBuffer: { seconds: action.seconds, megabytes: action.megabytes },
        },
      }));
    }
    case "set_torrent_cache": {
      if (
        !Number.isInteger(action.megabytes) ||
        action.megabytes < TORRENT_CACHE_MIN_MEGABYTES ||
        action.megabytes > TORRENT_CACHE_MAX_MEGABYTES
      ) {
        return refuse({
          kind: "invalid_torrent_cache",
          detail: `${action.megabytes} is not a torrent cache size`,
        });
      }
      return change((state) => ({
        preferences: {
          ...state.preferences,
          torrentCache: { megabytes: action.megabytes },
        },
      }));
    }
    case "set_up_next_playback":
      return change((state) => ({
        preferences: { ...state.preferences, upNextPlayback: action.playback },
      }));
    case "set_autoplay":
      return change((state) => ({
        preferences: { ...state.preferences, autoplay: action.autoplay },
      }));
    case "set_show_addon_text":
      return change((state) => ({
        preferences: { ...state.preferences, showAddonText: action.show },
      }));
    case "set_show_cast":
      return change((state) => ({
        preferences: { ...state.preferences, showCast: action.show },
      }));
    case "set_show_more_like_this":
      return change((state) => ({
        preferences: { ...state.preferences, showMoreLikeThis: action.show },
      }));
    case "set_arm_enabled":
      return change((state) => ({
        preferences: { ...state.preferences, armEnabled: action.enabled },
      }));
    case "set_featured_catalog":
      return setFeatured(action);
    case "clear_featured_catalog":
      storedFeaturedCatalog = null;
      return change(() => ({ featuredCatalog: null }));
    case "revoke_device": {
      if (!current?.devices.some((device) => device.id === action.id)) {
        return refuse({ kind: "unknown_device", id: action.id });
      }
      return change((state) => ({
        devices: state.devices.filter((device) => device.id !== action.id),
      }));
    }
    case "library":
      return answerLibrary();
    case "save_to_library":
    case "remove_from_library":
      return answerLibraryWrite(action);
    case "stremio_account":
      return answerAccount();
    case "browse_catalog":
      return answerCatalog(action);
    case "open_title":
      return answerOpenTitle(action);
    case "search_catalogs":
      return answerSearchCatalogs(action);
    case "find_streams":
      return answerStreams(action);
    default:
      return { snapshots: [], answer: null };
  }
}

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (command === "snapshot") {
    return (await ensureSnapshot()) as T;
  }
  if (command === "dispatch") {
    const envelope = args?.envelope as { action?: Action } | undefined;
    if (!envelope?.action) {
      const none: Response = { snapshots: [], answer: null };
      return none as T;
    }
    return (await dispatch(envelope.action)) as T;
  }
  const query = new URLSearchParams(window.location.search);
  const data = previewDataFile(
    command,
    query.get("data"),
    previewProfiles(query.get("profiles")),
    args as Record<string, unknown> | undefined,
  );
  if (data) {
    if ("refusal" in data) {
      throw data.refusal;
    }
    if ("imported" in data && data.imported.tmdbKey) {
      await ensureSnapshot();
      await change((state) => ({
        protection: { ...state.protection, tmdbHeld: true, stremioHeld: true },
      }));
    }
    return data.answer as T;
  }
  const none: Response = { snapshots: [], answer: null };
  return none as T;
}

/** The transport a plain Vite window uses behind the flag. */
export const previewTransport: Transport = {
  invoke,
  listen: async <T>(event: string, handler: (event: { payload: T }) => void) => {
    if (event !== SNAPSHOT_EVENT) {
      return () => undefined;
    }
    // A StrictMode mount/unmount/remount can deliver the first listener's
    // cleanup after the second listener is installed. Only clear the subscriber
    // that this call installed; a stale cleanup must not silence the new one.
    const listener = handler as (event: { payload: Snapshot }) => void;
    subscriber = listener;
    const state = await ensureSnapshot();
    if (subscriber === listener) {
      listener({ payload: state });
    }
    return () => {
      if (subscriber === listener) {
        subscriber = null;
      }
    };
  },
};
