/**
 * The audio and subtitle languages a Stream's own words say (#501).
 *
 * Only what is written: a kind comes from a label or a tag and is never
 * inferred, so bare flags and lists are "unsaid". A release name is read after
 * the anchor the other facts use, so a Title's words are not languages.
 */

import { LANGUAGES, englishName, PLAIN_LANGUAGES } from "./languages";
import { EPISODE, isTag, releaseWords, VIDEO_FILE, words, YEAR } from "./releaseTags";
import type { Stream } from "./wire";

export type StreamLanguages = {
  audio: string[];
  subtitles: string[];
  /** Named, with nothing to say whether it is heard or read. */
  unsaid: string[];
  /** More soundtracks than one, whichever they are. */
  audioMark: "Dual" | "Multi" | null;
  multiSubs: boolean;
};

type Kind = "audio" | "subtitles" | "unsaid";

// --- Words --------------------------------------------------------------------

const WORDS = new Map(
  [...LANGUAGES, ...PLAIN_LANGUAGES].flatMap((language) =>
    language.words.map((word) => [word, language.tag] as const),
  ),
);

/** Words that are also ordinary words or names: read only in a list. */
const LIST_ONLY = new Set(["dan", "fin", "vie", "ron", "rum", "nor", "ind", "tha"]);

/**
 * Two-letter codes, read only in a list of languages. Not `uk`, the country, nor
 * `hi`, which marks subtitles for the hard of hearing.
 */
const SHORT = new Map(
  [...LANGUAGES, ...PLAIN_LANGUAGES]
    .map((language) => language.tag.split("-")[0]!)
    .filter((code) => code !== "uk" && code !== "hi")
    .map((code) => [code, code] as const),
);

/** A country's flag, only where the country's language is plain. */
const FLAGS: Record<string, string> = {
  GB: "en", US: "en", AU: "en", BR: "pt-BR", PT: "pt-PT", ES: "es-ES", MX: "es-419",
  FR: "fr", DE: "de", IT: "it", NL: "nl", PL: "pl", RU: "ru", UA: "uk", TR: "tr",
  SA: "ar", IL: "he", JP: "ja", KR: "ko", CN: "zh", TW: "zh", SE: "sv", NO: "no",
  DK: "da", FI: "fi", CZ: "cs", HU: "hu", RO: "ro", GR: "el", ID: "id", VN: "vi", TH: "th",
};

const SPELLINGS: ReadonlyArray<[RegExp, string]> = (
  [
    ["(?:portuguese|portugues)[ ._-]*\\(?(?:brazil(?:ian)?|brasil|br)\\)?|brazilian[ ._-]portuguese|pt[ ._-]?br", "ptbr"],
    ["(?:portuguese|portugues)[ ._-]*\\(?portugal\\)?|pt[ ._-]pt", "ptpt"],
    ["spanish[ ._-]*\\(?(?:latin[ ._-]?america|latino|latam)\\)?|latin(?:[ ._-]american)?[ ._-]spanish|es[-_](?:419|mx|la)", "es419"],
    ["spanish[ ._-]*\\(?spain\\)?|es[-_]es", "eses"],
    ["true[ ._-]?french", "vff"],
    ["dual[ ._-]?audio", "dual"],
    ["multi[ ._-]?audios?", "multi"],
    ["multi(?:ple)?[ ._-]?subs?|msubs?", "multisubs"],
    ["e[ ._-]?subs?", "esub"],
    ["(eng|ita|fre|ger|spa|por)subs?", "$1 sub"],
    ["sub(eng|ita|french)", "sub $1"],
  ] as const
).map(([written, word]) => [
  new RegExp(`(?<![a-z0-9])(?:${written})(?![a-z])`, "gi"),
  ` ${word} `,
]);

function spell(text: string): string {
  return SPELLINGS.reduce(
    (spelled, [pattern, word]) => spelled.replace(pattern, word),
    text.normalize("NFD").replace(/\p{M}/gu, ""),
  );
}

const SUB_WORD = /^(sub|subs|subtitle|subtitles|subbed)$/;
const MARK = /^(dual|multi|multisubs|esub|vostfr|dublado|legendado|legendas|dubbed|vf[fq2]?|sub|subs|subtitle|subtitles|subbed)$/;
const FILLER = /^(and|e|y|audio)$/;

function language(word: string, short: boolean): string | null {
  if (short) {
    return WORDS.get(word) ?? SHORT.get(word) ?? null;
  }
  return LIST_ONLY.has(word) ? null : (WORDS.get(word) ?? null);
}

/** Whether a word belongs in a list of languages or among tags. */
function fits(word: string): boolean {
  return language(word, true) !== null || MARK.test(word) || FILLER.test(word) || isTag(word);
}

// --- Reading ------------------------------------------------------------------

type Found = {
  kinds: Record<Kind, Set<string>>;
  dual: boolean;
  multi: boolean;
  multiSubs: boolean;
};

function readWords(found: Found, tokens: ReadonlyArray<string>, kind: Kind, short: boolean) {
  const at = (index: number) => language(tokens[index] ?? "", short);
  const said: Array<[Kind, string]> = [];
  for (let index = 0; index < tokens.length; index += 1) {
    const word = tokens[index]!;
    const tag = at(index);
    if (tag) {
      said.push([kind, tag]);
    } else if (SUB_WORD.test(word) && kind === "unsaid") {
      let next = index + 1;
      while (at(next)) {
        said.push(["subtitles", at(next)!]);
        next += 1;
      }
      // With none after it, one language before it is what it subtitles; of two
      // or more it does not say which.
      if (next === index + 1 && at(index - 1) && !at(index - 2)) {
        said[said.length - 1] = ["subtitles", at(index - 1)!];
      }
      index = next - 1;
    } else if (word === "vostfr") {
      said.push(["subtitles", "fr"]);
    } else if (/^vf[fq2]?$/.test(word)) {
      said.push(["audio", "fr"]);
    } else if (word === "dublado") {
      said.push(["audio", "pt"]);
    } else if (word === "legendado" || word === "legendas") {
      said.push(["subtitles", "pt"]);
    } else if (word === "esub") {
      said.push(["subtitles", "en"]);
    } else if (word === "multisubs" || (word === "multi" && kind === "subtitles")) {
      found.multiSubs = true;
    } else if (word === "multi") {
      found.multi = true;
    } else if (word === "dual" && kind !== "subtitles") {
      found.dual = true;
    }
  }
  for (const [where, tag] of said) {
    found.kinds[where].add(tag);
  }
}

function readFlags(found: Found, text: string, kind: Kind) {
  for (const flag of text.match(/\p{Regional_Indicator}{2}/gu) ?? []) {
    const country = [...flag]
      .map((letter) => String.fromCharCode(letter.codePointAt(0)! - 0x1f1e6 + 65))
      .join("");
    const tag = FLAGS[country];
    if (tag) {
      found.kinds[kind].add(tag);
    }
  }
}

// What follows these is a Title or a release group; these, a provider or seeders.
const TITLE_MARK = /^(🎬|🏷)/u;
const NOT_WORDS = /^(⚙|🔍|🔎|👤|👥|🌱|🔗|💾|📦)/u;

const AUDIO_LABEL = /^(?:🔊|🗣|🎧|audios?(?: languages?)?\s*:)/iu;
const SUBTITLE_LABEL = /^(?:💬|📝|(?:subs?|subtitles?|legendas?)\s*:)/iu;
const LIST_LABEL = /^(?:🌎|🌍|🌐|(?:languages?|idiomas?)\s*:)/iu;
const SEGMENT_START =
  /(?=\p{Extended_Pictographic})|(?=\b(?:audios?|subs?|subtitles?|legendas?|languages?|idiomas?)\s*:)/iu;

function readSegment(found: Found, segment: string) {
  if (TITLE_MARK.test(segment)) {
    return;
  }
  const label = [AUDIO_LABEL, SUBTITLE_LABEL, LIST_LABEL].find((mark) => mark.test(segment));
  const kind: Kind =
    label === AUDIO_LABEL ? "audio" : label === SUBTITLE_LABEL ? "subtitles" : "unsaid";
  readFlags(found, segment, kind);
  if (NOT_WORDS.test(segment)) {
    return;
  }
  if (label) {
    for (const chunk of segment.replace(label, "").split(/[|•·]/)) {
      const tokens = words(spell(chunk));
      if (tokens.every(fits)) {
        readWords(found, tokens, kind, true);
      }
    }
    return;
  }
  const part = segment.replace(/^[^\p{L}\p{N}[(]+/u, "").trim();
  const tokens = words(spell(part));
  const named = /[a-z][._][a-z0-9]/i.test(part) && !/\s/.test(part);
  const dated = tokens.some(
    (word, index) => EPISODE.test(word) || (index > 0 && YEAR.test(word)),
  );
  if (named || dated || !tokens.every(fits)) {
    readWords(found, releaseWords(spell(part)), "unsaid", false);
    return;
  }
  const languages = tokens.filter((word) => language(word, true)).length;
  const tagged = tokens.some((word) => !language(word, true) && !FILLER.test(word));
  // A word alone may be a Title; a list, or one among tags, is not.
  if (languages >= 2 || tagged || /\p{Regional_Indicator}/u.test(segment)) {
    readWords(found, tokens, "unsaid", languages >= 2 && !tokens.some(isTag));
  }
}

/** Without the plain tag where a regional one of its language is also there. */
function narrowest(tags: Set<string>): string[] {
  return [...tags].filter(
    (tag) => tag.includes("-") || ![...tags].some((other) => other.startsWith(`${tag}-`)),
  );
}

function read(stream: Stream): StreamLanguages {
  const found: Found = {
    kinds: { audio: new Set(), subtitles: new Set(), unsaid: new Set() },
    dual: false,
    multi: false,
    multiSubs: false,
  };
  if (stream.filename) {
    readWords(found, releaseWords(spell(stream.filename)), "unsaid", false);
  }
  // A file line first: it is the Addon naming the file itself.
  const description = (stream.description ?? "").split("\n");
  const lines = [
    ...description.filter((line) => VIDEO_FILE.test(line)),
    ...(stream.name ?? "").split("\n"),
    ...description.filter((line) => !VIDEO_FILE.test(line)),
  ];
  for (const segment of lines.flatMap((line) => line.split(SEGMENT_START))) {
    readSegment(found, segment.trim());
  }
  const audio = narrowest(found.kinds.audio);
  return {
    audio,
    subtitles: narrowest(found.kinds.subtitles),
    unsaid: narrowest(found.kinds.unsaid).filter((tag) => !audio.includes(tag)),
    audioMark: found.multi ? "Multi" : found.dual ? "Dual" : null,
    multiSubs: found.multiSubs,
  };
}

const held = new WeakMap<Stream, StreamLanguages>();

/** Read once per Stream, as its other facts are. */
export function streamLanguages(stream: Stream): StreamLanguages {
  let languages = held.get(stream);
  if (!languages) {
    languages = read(stream);
    held.set(stream, languages);
  }
  return languages;
}

// --- The row ------------------------------------------------------------------

/** The most codes a row shows of one kind; the rest are counted. */
const SHOWN = 3;

export type LanguageGroup = {
  kind: Kind;
  /** Compact: `PT-BR EN FR +2`, or `Dual` / `Multi`. */
  codes: string;
  /** Every language in full, for the accessible name. */
  spoken: string;
};

export type PreferredLanguages = {
  audioLanguages: ReadonlyArray<string>;
  subtitleLanguages: ReadonlyArray<string>;
};

const CODES: Record<string, string> = {
  "es-ES": "ES",
  "es-419": "ES-LA",
  "zh-Hans": "ZH-S",
  "zh-Hant": "ZH-T",
};

/** The person's own languages first, in their order; the rest as written. */
function preferredFirst(tags: string[], preferred: ReadonlyArray<string>): string[] {
  // A plain tag and a regional one of its language answer for each other.
  const same = (tag: string, own: string) =>
    tag === own || own.startsWith(`${tag}-`) || tag.startsWith(`${own}-`);
  const rank = (tag: string) => {
    const at = preferred.findIndex((own) => same(tag, own));
    return at < 0 ? preferred.length : at;
  };
  return [...tags].sort((a, b) => rank(a) - rank(b));
}

export function languageGroups(
  found: StreamLanguages,
  preferred?: PreferredLanguages,
): LanguageGroup[] {
  const audio = preferred?.audioLanguages ?? [];
  const subtitles = preferred?.subtitleLanguages ?? [];
  const group = (
    kind: Kind,
    lead: string,
    tags: string[],
    own: ReadonlyArray<string>,
    mark?: { codes: string; spoken: string } | null,
  ): LanguageGroup[] => {
    if (tags.length === 0) {
      return mark ? [{ kind, ...mark }] : [];
    }
    const ordered = preferredFirst(tags, own);
    const codes = ordered.slice(0, SHOWN).map((tag) => CODES[tag] ?? tag.toUpperCase());
    if (ordered.length > SHOWN) {
      codes.push(`+${ordered.length - SHOWN}`);
    }
    return [{ kind, codes: codes.join(" "), spoken: `${lead} ${ordered.map(englishName).join(", ")}` }];
  };
  return [
    ...group(
      "audio",
      "Audio",
      found.audio,
      audio,
      found.audioMark && { codes: found.audioMark, spoken: `${found.audioMark} audio` },
    ),
    ...group(
      "subtitles",
      "Subtitles",
      found.subtitles,
      subtitles,
      found.multiSubs ? { codes: "Multi", spoken: "Multi subtitles" } : null,
    ),
    ...group("unsaid", "Languages", found.unsaid, [...audio, ...subtitles]),
  ];
}
