/**
 * The title model: an opened Title, and the pure decisions a Title screen is
 * drawn from.
 *
 * Opening a Title is a client's own business (ADR-0005): the answer goes to the
 * client that asked, and which Title is open, which season is folded out and
 * which episode is chosen all stay in that client. Nothing here is shared state,
 * and nothing here decides what the Host holds.
 *
 * A meta answer is allowed to be sparse — the Host reads it leniently and gives
 * a Title back however little the Addon said — so the card the client opened it
 * from is the fallback for what the Addon left out. That is what "degrades to
 * what is available" means in the window: the name, the poster and the year a
 * person already saw on the card stand in for what the Addon did not repeat.
 */

import { logoReserve } from "./logoReserve";
import type { Action, MetaPreview, ResumeEntry, Title, TitleKey, TitleStub, Video } from "./wire";

/** The protocol's type for the episodic kind of Title, the one with seasons. */
export const SERIES = "series";

/**
 * What a card may already know about the Title it opens: enough to name it and
 * draw its art when the Host's meta answer is sparse (ADR-0011).
 */
export type TitlePreview = Pick<MetaPreview, "name" | "poster"> &
  Partial<Pick<MetaPreview, "background" | "logo">>;

/** The same, plus the identity a card carries into an Action. */
export type OpenablePreview = TitlePreview &
  Pick<MetaPreview, "id" | "type"> &
  Partial<Pick<MetaPreview, "releaseInfo">>;

/** One season's Videos, in the order the Host listed them. */
export type Season = {
  /** The season number, or `null` for Videos the Addon placed in no season. */
  season: number | null;
  videos: Video[];
};

/**
 * Whether a Title is the episodic kind, which is what decides whether it has
 * seasons to show. A film is the other kind.
 */
export function isSeries(title: Title): boolean {
  return title.type === SERIES;
}

/**
 * A Title's Videos, grouped into seasons, in the order the Host listed them.
 *
 * The Host's order is the order (ADR-0039): the first season to appear is the
 * first group, so the specials — which the Host publishes last — draw their chip
 * last. A Video the Addon placed in no season is a group of its own, where it
 * first appears, rather than dropped.
 */
export function seasonsOf(title: Title): Season[] {
  const seasons = new Map<number | null, Video[]>();
  for (const video of title.videos) {
    const season = video.season ?? null;
    const held = seasons.get(season);
    if (held) {
      held.push(video);
    } else {
      seasons.set(season, [video]);
    }
  }

  return Array.from(seasons, ([season, videos]) => ({ season, videos }));
}

/**
 * How a season is named. A season `0` is a series' specials; no number at all is
 * the Addon not placing a Video in one.
 */
export function seasonName(season: number | null): string {
  if (season === null) {
    return "Videos";
  }
  return season === 0 ? "Specials" : `Season ${season}`;
}

/**
 * How a Video is named on a Title screen: `S2E1`, or the half of it the Addon
 * gave. A Video with neither number is named by its own name alone, which is why
 * this is `null` rather than an empty label.
 */
export function labelOf(video: Video): string | null {
  if (video.season === null && video.episode === null) {
    return null;
  }

  const season = video.season === null ? "" : `S${video.season}`;
  const episode = video.episode === null ? "" : `E${video.episode}`;
  return `${season}${episode}`;
}

/** The months as the programme prints them, the way en-GB abbreviates them. */
const MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

/** The calendar day a clock reads, in this machine's own zone, as `YYYY-MM-DD`. */
function calendarDay(now: Date): string {
  const year = String(now.getFullYear()).padStart(4, "0");
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const day = String(now.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/**
 * The "Airs 12 Nov" mark an announced episode carries, or null where there is
 * nothing to announce.
 *
 * An air date is a calendar day, so the comparison is between days and not
 * instants: an episode that airs later today is not announced. A date that is
 * today or past is not "Airs", and neither is a day the calendar does not have
 * — an air date of the wrong shape is the same as none (#269, ADR-0038's
 * consequence). `today` is injected so the decision stays pure; the caller
 * hands in the machine's own clock.
 */
export function airsNote(video: Video, today: Date): string | null {
  const date = video.airDate;
  if (date === null || !/^\d{4}-\d{2}-\d{2}$/.test(date)) {
    return null;
  }

  const [year, month, day] = date.split("-").map(Number);
  if (year === undefined || month === undefined || day === undefined) {
    return null;
  }
  const parsed = new Date(Date.UTC(year, month - 1, day));
  if (
    parsed.getUTCFullYear() !== year ||
    parsed.getUTCMonth() !== month - 1 ||
    parsed.getUTCDate() !== day
  ) {
    return null;
  }
  if (date <= calendarDay(today)) {
    return null;
  }

  return `Airs ${day} ${MONTHS[month - 1]}`;
}

/**
 * What to call an opened Title.
 *
 * The Host always names one, standing in the Title's id when the Addon named it
 * nothing — and a client that opened it from a card has a better name than an id
 * already in its hand.
 */
export function nameOf(title: Title, preview?: Pick<MetaPreview, "name"> | null): string {
  if (title.name === title.id && preview && preview.name) {
    return preview.name;
  }
  return title.name;
}

/** The same, for the poster and the year a card shows. */
export function posterOf(
  title: Title,
  preview?: Pick<MetaPreview, "poster"> | null,
): string | null {
  return title.poster ?? preview?.poster ?? null;
}

export function releaseOf(
  title: Title,
  preview?: Partial<Pick<MetaPreview, "releaseInfo">> | null,
): string | null {
  return title.releaseInfo ?? preview?.releaseInfo ?? null;
}

/** Where a Title screen's hero art came from, which is also what a test reads. */
export type TitleArtKind = "background" | "poster" | "none";

/** The hero art a Title screen draws, and which part of the fallback gave it. */
export type TitleArt = {
  src: string | null;
  kind: TitleArtKind;
};

/**
 * The art a Title screen draws first: the Title's own backdrop, then the
 * backdrop of the card it was opened from, then either poster. A card's
 * backdrop is 16:9, so it beats a portrait poster when the meta answer is
 * sparse.
 */
export function titleArtOf(
  title: Title,
  preview?: TitlePreview | null,
): TitleArt {
  if (title.background) {
    return { src: title.background, kind: "background" };
  }
  if (preview?.background) {
    return { src: preview.background, kind: "background" };
  }
  const poster = posterOf(title, preview);
  return poster ? { src: poster, kind: "poster" } : { src: null, kind: "none" };
}

/** The protocol's prefix for a TMDB-keyed id: `tmdb:<id>`. */
const TMDB_ID_PREFIX = "tmdb:";

/** The protocol's spelling of a film's TMDB-keyed Video id. */
export function tmdbFilmId(id: number): string {
  return `${TMDB_ID_PREFIX}${id}`;
}

/** TMDB's numeric id, where the id was spelled `tmdb:<id>`. */
export function tmdbIdOf(id: string): number | null {
  if (!id.startsWith(TMDB_ID_PREFIX)) {
    return null;
  }
  const rest = id.slice(TMDB_ID_PREFIX.length);
  return /^\d+$/.test(rest) ? Number(rest) : null;
}

/**
 * The TMDB id a Discovered Title's card names, as the key `open_discovered_title`
 * takes. A card that is not `tmdb:<id>` has no Discovered Title behind it.
 */
export function discoveredKeyOf(
  id: string,
): Extract<TitleKey, { kind: "tmdb" }> | null {
  const tmdb = tmdbIdOf(id);
  return tmdb === null ? null : { kind: "tmdb", id: tmdb };
}

/** What opening a Discovered Title's card asks, or null where it is not one. */
export function discoveredTitleAction(id: string, kind: string): Action | null {
  const key = discoveredKeyOf(id);
  return key === null ? null : { type: "open_discovered_title", key, kind };
}

/**
 * Whether a Watch progress or Continue watching entry names `(type, id)`, either
 * directly or through one of the outside-id aliases the Host published from its
 * kept links (ADR-0048).
 */
export function entryMatchesTitle(
  entry: { title: { type: string; id: string }; aliases?: readonly string[] },
  type: string,
  id: string,
): boolean {
  return (
    entry.title.type === type &&
    (entry.title.id === id || (entry.aliases?.includes(id) ?? false))
  );
}

/**
 * The set of `"movie:<id>"` keys for films marked watched in Watch progress,
 * including every outside-id alias so Catalog cards carrying `tt...` show the
 * Watched mark for progress stored under `tmdb:<id>` (ADR-0048).
 */
export function watchedFilmKeysOf(
  watchProgress: readonly ResumeEntry[],
): Set<string> {
  const set = new Set<string>();
  for (const entry of watchProgress) {
    if (entry.watched && entry.title.type === "movie") {
      set.add(`${entry.title.type}:${entry.title.id}`);
      for (const alias of entry.aliases ?? []) {
        set.add(`${entry.title.type}:${alias}`);
      }
    }
  }
  return set;
}

/**
 * Whether a preview carries the full `MetaPreview` shape the Host's
 * `open_title` Action accepts.
 */
export function isMetaPreview(
  preview: { id: string; type: string; name: string } | null | undefined,
): preview is MetaPreview {
  if (!preview) {
    return false;
  }
  return (
    "poster" in preview &&
    "posterShape" in preview &&
    "releaseInfo" in preview &&
    "imdbRating" in preview &&
    "genres" in preview &&
    Array.isArray(preview.genres) &&
    "description" in preview
  );
}

/**
 * Build the Host's `open_title` Action, carrying the card's `MetaPreview` when
 * the opener holds one and omitting it otherwise (e.g. Continue watching).
 */
export function openTitleAction(
  addon: string,
  title: { type: string; id: string },
  preview?: { id: string; type: string; name: string } | null,
): Extract<Action, { type: "open_title" }> {
  if (isMetaPreview(preview)) {
    return { type: "open_title", addon, title, preview };
  }
  return { type: "open_title", addon, title };
}

/**
 * The logos a Title presented large can draw, best first: its own, then the one
 * of the card it was opened from. With none, or none that loads, the name is drawn.
 */
export function titleLogoCandidates(
  title: Title | null,
  preview?: (Pick<MetaPreview, "logo"> & Partial<Pick<MetaPreview, "id">>) | null,
): (string | null | undefined)[] {
  return [
    title?.logo,
    preview?.logo,
    logoReserve(title?.id, preview?.id, title?.videos[0]?.id),
  ];
}

/** Whether a screen's heading only says again what the logo above it says. */
export function headingRepeatsLogo(
  logo: string | null,
  subject: { heading: string; titleName: string },
): boolean {
  return logo !== null && subject.heading === subject.titleName;
}

/**
 * The least of a Title the Host is told when a Stream is chosen (#29).
 *
 * The client has the Title open — it is the client's own (ADR-0005) — so it
 * hands back the card the Host records Watch progress against, and the Addon a
 * removed one is judged by. The card the client opened it from stands in for
 * whatever a sparse meta answer left out, the same fallback the Title screen
 * uses.
 */
export function titleStubOf(title: Title, preview?: TitlePreview | null): TitleStub {
  const art = titleArtOf(title, preview);
  const background = art.kind === "background" ? art.src : null;
  const logo = title.logo ?? preview?.logo ?? null;
  const id = title.key.kind === "tmdb" ? tmdbFilmId(title.key.id) : title.id;
  const addon = title.key.kind === "tmdb" ? null : title.addon;

  return {
    addon,
    id,
    type: title.type,
    name: nameOf(title, preview),
    poster: posterOf(title, preview),
    // Only carried when there is one: the field is part of the ready card (#73),
    // and a Host that never sent a backdrop has no key to learn.
    ...(background ? { background } : {}),
    // Carried when the Title has a wordmark so Continue watching Wide cards and
    // the Opening surface can draw it offline (ADR-0044 §7).
    ...(logo ? { logo } : {}),
  };
}
