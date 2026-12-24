/**
 * The curated language list, shared by both language preferences.
 *
 * The Host keeps two ordered lists of language tags, Subtitle languages and
 * Audio languages (ADR-0041). This list is what a person picks from for either
 * one; it is a convenience for the person, not a table the Host consults. The
 * Host's own code table (not mpv) does the matching, and it accepts a tag that
 * is not on this list. The list lives in `src/languages.json`, beside the token
 * sheet, because the served companion splices the same JSON in at serve time
 * (#88) — one list, two clients.
 */

import languages from "../languages.json";

/** One language a person can choose, as the picker names it. */
export type Language = {
  /** The language tag, e.g. `pt-BR`. */
  tag: string;
  /** The language as a person reads it. */
  name: string;
  /** Its name in English, as a Stream row says it aloud (#501). */
  english: string;
  /** How a release or an Addon writes it, lower-case and unaccented. */
  words: string[];
};

/** The languages the picker offers, in reading order. */
export const LANGUAGES: readonly Language[] = languages;

/**
 * An empty list, in the picker's words: the Host follows the file instead of
 * choosing by language.
 */
export const FOLLOW_THE_FILE = "Follow the file";

/** What following the file means for the subtitle. */
export const FOLLOW_THE_FILE_SUBTITLE_LINE =
  "The subtitle the file marks as default, if it has one.";

/** What following the file means for the soundtrack. */
export const FOLLOW_THE_FILE_AUDIO_LINE = "The soundtrack the file marks as default.";

/** The name of a tag the list knows, or the tag itself when it does not. */
export function languageName(tag: string): string {
  return LANGUAGES.find((language) => language.tag === tag)?.name ?? tag;
}

/**
 * The languages written without a region, which the picker has no entry for but
 * a Stream's text often says.
 */
export const PLAIN_LANGUAGES: readonly Language[] = [
  { tag: "pt", name: "Português", english: "Portuguese", words: ["portuguese", "portugues", "por"] },
  { tag: "es", name: "Español", english: "Spanish", words: ["spanish", "espanol", "spa"] },
  { tag: "zh", name: "中文", english: "Chinese", words: ["chinese", "chi", "zho"] },
];

/** A tag's name in English, or the tag itself where neither list has it. */
export function englishName(tag: string): string {
  const known = [...LANGUAGES, ...PLAIN_LANGUAGES].find((language) => language.tag === tag);
  return known?.english ?? tag;
}

/**
 * The codes a Track's tag may carry that no list entry spells, as the Host's
 * own table reads them (`host-core`, `tracks.rs`).
 */
const TAG_ALIASES: Record<string, string> = {
  pob: "pt-BR",
  "es-mx": "es-419",
  "zh-cn": "zh-Hans",
  "zh-sg": "zh-Hans",
  chs: "zh-Hans",
  "zh-tw": "zh-Hant",
  "zh-hk": "zh-Hant",
  cht: "zh-Hant",
  iw: "he",
  in: "id",
  nb: "no",
  nob: "no",
  nn: "no",
  nno: "no",
};

/** Tags that say there is no one language to name. */
const NO_LANGUAGE = new Set(["und", "mul", "mis", "zxx"]);

export type TagLanguage = {
  /** As the interface names it; the tag itself where no list has the language. */
  name: string;
  /** Every other way the lists write it, for telling a title that repeats it. */
  also: string[];
};

function entry(tag: string): Language | undefined {
  return [...LANGUAGES, ...PLAIN_LANGUAGES].find((held) => held.tag.toLowerCase() === tag);
}

/**
 * The language a Track's tag names (`eng`, `por-BR`, `pob`), or null where the
 * file named none.
 */
export function tagLanguage(tag: string | null): TagLanguage | null {
  const written = tag?.trim().replace(/_/g, "-") ?? "";
  const lower = written.toLowerCase();
  if (!lower || NO_LANGUAGE.has(lower)) {
    return null;
  }
  const [primary = "", region] = (TAG_ALIASES[lower] ?? lower).toLowerCase().split("-");
  const base = (TAG_ALIASES[primary] ?? primary).toLowerCase();
  const plain = [...LANGUAGES, ...PLAIN_LANGUAGES].find(
    (held) => !held.tag.includes("-") && (held.tag === base || held.words.includes(base)),
  );
  const found =
    entry((TAG_ALIASES[lower] ?? lower).toLowerCase()) ??
    (plain && region ? entry(`${plain.tag}-${region}`) : undefined) ??
    plain;
  if (!found) {
    return { name: written, also: [] };
  }
  return { name: found.name, also: [found.english, found.tag, ...found.words, ...(plain?.words ?? [])] };
}

/** What an empty list means, for each of the Host's two lists (ADR-0041). */
export function followTheFileLine(kind: "subtitle" | "audio"): string {
  return kind === "subtitle" ? FOLLOW_THE_FILE_SUBTITLE_LINE : FOLLOW_THE_FILE_AUDIO_LINE;
}
