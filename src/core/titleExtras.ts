/**
 * What the Title page says from a Title's scores and people (#533). Framework
 * free, so the Remote draws the same answers.
 */

import type { TitleSide } from "./titlePage";
import type { Person, Rating, RatingSource, Title } from "./wire";

type OwnScore = Exclude<RatingSource, "imdb">;

export type TitleScore = { source: OwnScore; label: string; value: string };

const outOf = ({ value, scale }: Rating, to: number) => (value / scale) * to;
const percent = (held: Rating) => `${Math.round(outOf(held, 100))}%`;
const tenths = (to: number) => (held: Rating) => outOf(held, to).toFixed(1);

/** In the order drawn: a short line leaves out the last ones first. */
const SCORES: [OwnScore, string, (held: Rating) => string][] = [
  ["tomatoes", "Rotten Tomatoes", percent],
  ["tomatoesAudience", "Audience", percent],
  ["metacritic", "Metacritic", (held) => String(Math.round(outOf(held, 100)))],
  ["letterboxd", "Letterboxd", tenths(5)],
  ["rogerebert", "Roger Ebert", (held) => `${Math.round(outOf(held, 4) * 2) / 2}/4`],
  ["trakt", "Trakt", percent],
  ["tmdb", "TMDB", tenths(10)],
  ["mal", "MyAnimeList", tenths(10)],
];

/** Every score that is not IMDb's, which keeps its badge. */
export function titleScores(ratings: readonly Rating[]): TitleScore[] {
  return SCORES.flatMap(([source, label, write]) => {
    const held = ratings.find((rating) => rating.source === source);
    return held ? [{ source, label, value: write(held) }] : [];
  });
}

/** What the IMDb badge says: the Title's rating, else the one among its scores. */
export function imdbBadge(
  imdbRating: string | null,
  ratings: readonly Rating[],
): string | null {
  const held = ratings.find((rating) => rating.source === "imdb");
  return imdbRating?.trim() || (held ? tenths(10)(held) : null);
}

/** The most names a crew line says before it stops. */
const CREW_NAMES = 3;

export type CrewLine = {
  label: "Directed by" | "Written by" | "Written and directed by";
  names: string;
};

const namesOf = (people: readonly Person[]) => [
  ...new Set(people.map((person) => person.name.trim()).filter(Boolean)),
];

export function crewLines(
  directors: readonly Person[],
  writers: readonly Person[],
): CrewLine[] {
  const directed = namesOf(directors);
  const written = namesOf(writers);
  const same =
    directed.length > 0 &&
    directed.length === written.length &&
    directed.every((name) => written.includes(name));
  const lines: [CrewLine["label"], string[]][] = same
    ? [["Written and directed by", directed]]
    : [
        ["Directed by", directed],
        ["Written by", written],
      ];
  return lines.flatMap(([label, names]) =>
    names.length ? [{ label, names: names.slice(0, CREW_NAMES).join(", ") }] : [],
  );
}

/** The letters that stand for a person with no photo. */
export function initialsOf(name: string): string {
  const letters = name
    .replace(/\([^)]*\)/g, " ")
    .split(/\s+/)
    .flatMap((word) => word.match(/[\p{L}\p{N}]/u)?.[0] ?? []);
  const ends = letters.length > 1 ? [letters[0], letters[letters.length - 1]] : letters;
  return ends.join("").toUpperCase();
}

/**
 * The tagline and crew: a film's only, since nothing may be added above a
 * series' episodes.
 */
export function titleStory(
  title: Pick<Title, "tagline" | "directors" | "writers">,
  side: TitleSide["kind"],
): { tagline: string | null; crew: CrewLine[] } {
  if (side !== "film") {
    return { tagline: null, crew: [] };
  }
  return {
    tagline: title.tagline?.trim() || null,
    crew: crewLines(title.directors, title.writers),
  };
}
