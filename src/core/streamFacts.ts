/**
 * What a Stream's own words say about its file (#438): resolution, source, HDR,
 * audio and size, read from wherever the Addon put them.
 *
 * A reading for drawing, not a fact the Host owns, so it is the clients' shared
 * core's (ADR-0012 keeps the words verbatim on the wire; ADR-0035 §1). It never
 * guesses: an attribute not read is left out, and a release name's Title is not
 * searched for tags.
 */

import type { Stream } from "./wire";

export type StreamFacts = {
  resolution: string | null;
  source: string | null;
  hdr: string[];
  audio: string | null;
  size: string | null;
  /** The debrid mark in the Addon's name for it; null where it marks neither. */
  cached: boolean | null;
};

// --- Spellings ----------------------------------------------------------------

/** A tag written several ways, turned into one word before the text is split. */
const SPELLINGS: ReadonlyArray<[string, string]> = [
  ["web[ ._-]?dl", "webdl"],
  ["web[ ._-]?rip", "webrip"],
  ["bd[ ._-]?remux", "bluray remux"],
  ["blu[ ._-]?ray", "bluray"],
  ["b[dr][ ._-]?rip", "bdrip"],
  ["dvd[ ._-]?rip", "dvdrip"],
  ["dvd[ ._-]?scr(?:eener)?", "screener"],
  ["hd[ ._-]?cam|cam[ ._-]?rip", "cam"],
  ["hd[ ._-]?ts|tele[ ._-]?sync|ts[ ._-]?rip", "telesync"],
  ["hd[ ._-]?tc|tele[ ._-]?cine", "telecine"],
  ["dolby[ ._-]?vision|do[ ._-]?vi", "dovi"],
  ["hdr[ ._-]?10[ ._-]?(?:\\+|plus|p)", "hdr10plus"],
  ["hdr[ ._-]?10", "hdr10"],
  ["dts[ ._:-]?hd[ ._-]?ma(?:ster)?|dts[ ._-]?ma", "dtshdma"],
  ["dts[ ._:-]?hd", "dtshd"],
  ["dts[ ._:-]?x(?![0-9])", "dtsx"],
  ["true[ ._-]?hd", "truehd"],
  ["dolby[ ._-]?digital[ ._-]?(?:\\+|plus)|dd\\+|ddp|e[ ._-]?ac[ ._-]?3", "ddplus"],
  ["dolby[ ._-]?digital|ac[ ._-]?3", "dd"],
  ["h[ ._]?26([45])", "h26$1"],
];

const SPELLING_RULES = SPELLINGS.map(
  ([written, word]) =>
    // Bounded on the left by a non-letter, and on the right by one too, except
    // that a channel count may follow a codec without a space (`DDP5.1`).
    [new RegExp(`(?<![a-z0-9])(?:${written})(?![a-z])`, "gi"), ` ${word} `] as const,
);

const CHANNELS = /(?<![a-z0-9])(2\.0|5\.1|6\.1|7\.1)(?:ch)?(?![a-z0-9]|\s*[kmgt]i?b)/gi;

function words(text: string): string[] {
  let spelled = text;
  for (const [pattern, word] of SPELLING_RULES) {
    spelled = spelled.replace(pattern, word);
  }
  // `dd5.1` and `aac2.0` part from their channels, which keep their dot.
  spelled = spelled
    .toLowerCase()
    .replace(/(?<![a-z0-9])(dd|aac|flac|dts|opus|lpcm)(?=\d\.\d)/g, "$1 ")
    .replace(CHANNELS, " ch$1 ")
    .replace(/(?<!ch\d)\./g, " ");
  return spelled.split(/[^a-z0-9.]+/).filter(Boolean);
}

// --- What each word means -----------------------------------------------------

const RESOLUTION = /^(360|480|576|720|1080|1440|2160|4320)[pi]$/;
const EPISODE = /^(s\d{1,2}(e\d{1,3})*|\d{1,2}x\d{2,3})$/;
const YEAR = /^(19|20)\d\d$/;

const SOURCES: Record<string, string> = {
  bluray: "BluRay",
  bdrip: "BluRay",
  webdl: "WEB-DL",
  webrip: "WEBRip",
  web: "WEB",
  hdtv: "HDTV",
  dvd: "DVD",
  dvdrip: "DVD",
  cam: "CAM",
  telesync: "TS",
  ts: "TS",
  telecine: "TC",
  screener: "SCR",
  scr: "SCR",
};

const HDR: ReadonlyArray<[word: string, name: string]> = [
  ["dovi", "Dolby Vision"],
  ["dv", "Dolby Vision"],
  ["hdr10plus", "HDR10+"],
  ["hdr10", "HDR10"],
  ["hlg", "HLG"],
  ["hdr", "HDR"],
];

/** Best first, which is the order two codecs are listed in. */
const CODECS: ReadonlyArray<[word: string, name: string]> = [
  ["truehd", "TrueHD"],
  ["dtsx", "DTS:X"],
  ["dtshdma", "DTS-HD MA"],
  ["dtshd", "DTS-HD"],
  ["flac", "FLAC"],
  ["lpcm", "PCM"],
  ["pcm", "PCM"],
  ["dts", "DTS"],
  ["ddplus", "DD+"],
  ["dd", "DD"],
  ["aac", "AAC"],
  ["opus", "Opus"],
];

/** Words that mark a segment as tags without being read themselves. */
const NEUTRAL =
  /^(\d+|[kmgt]i?b|ch\d\.\d|sdr|hevc|avc|x26[45]|h26[45]|av1|xvid|10bit|8bit|bit|atmos|hybrid|imax|remastered|repack|proper|extended|uncut|multi|dual|audio|3d|amzn|nf|dsnp|atvp|hmax|p2p|rd|tb|ad|pm|hd|\+)$/;

/** Written by no film's name, so it may be read where there is no year to go by. */
const UNAMBIGUOUS = /^(webdl|webrip|bluray|bdrip|hdtv|dvdrip|remux)$/;

function isTag(word: string): boolean {
  return (
    RESOLUTION.test(word) ||
    NEUTRAL.test(word) ||
    word === "4k" ||
    word === "uhd" ||
    word === "remux" ||
    word in SOURCES ||
    HDR.some(([tag]) => tag === word) ||
    CODECS.some(([tag]) => tag === word)
  );
}

// --- Which words of a text are tags ------------------------------------------

const VIDEO_FILE = /\.(mkv|mp4|avi|m4v|mov|ts|m2ts|wmv|webm|iso)\s*$/i;
// The release group, with a tracker's bracket after it: its letters are a name.
const RELEASE_GROUP = /-[a-z0-9]+(?=(\s*\[[^\]]*\])?\s*$)/i;
const COMPOUND_END = /(web-?dl|blu-?ray|dts-?hd(-?ma)?|dts-?x|-rip|-ray|e?-?ac-?3)\s*$/i;

/**
 * The tag words of a release name: what follows its year, or for an episode the
 * first tag no Title would write. With neither, nothing short of such a tag.
 */
function releaseWords(text: string): string[] {
  let name = text.replace(VIDEO_FILE, "").replace(/^\s*\[[^\]]*\]\s*/, "");
  if (!COMPOUND_END.test(name)) {
    name = name.replace(RELEASE_GROUP, "");
  }
  const all = words(name);
  const unambiguous = (word: string) => RESOLUTION.test(word) || UNAMBIGUOUS.test(word);
  const from = (start: number) => {
    const at = all.findIndex((word, index) => index >= start && unambiguous(word));
    return at < 0 ? [] : all.slice(at);
  };

  const episode = all.findIndex((word) => EPISODE.test(word));
  if (episode >= 0) {
    return from(episode + 1);
  }
  const resolution = all.findIndex((word) => RESOLUTION.test(word));
  const before = resolution < 0 ? all.length : resolution;
  for (let index = before - 1; index > 0; index -= 1) {
    if (YEAR.test(all[index]!)) {
      return all.slice(index + 1);
    }
  }
  return from(0);
}

/** A segment of an Addon's line: all tags, or a release name read from its anchor. */
function segmentWords(segment: string): string[] {
  const all = words(segment);
  // Dots and underscores for spaces is how a release is named, never a badge.
  const named = /[a-z][._][a-z0-9]/i.test(segment.trim()) && !/\s/.test(segment.trim());
  const dated = all.some((word, index) => EPISODE.test(word) || (index > 0 && YEAR.test(word)));
  if (!named && !dated && all.every(isTag)) {
    return all;
  }
  return releaseWords(segment.trim());
}

// What follows these marks is a Title, a group, a provider or seeders.
const SKIPPED = /^(🎬|🏷|⚙|🔍|🔎|👤|👥|🌱|🔗)/u;
const SIZE_MARK = /^(💾|📦)/u;
const SEGMENT_START = /(?=\p{Extended_Pictographic})|[|•·]/u;

function lineWords(line: string): string[] {
  return line.split(SEGMENT_START).flatMap((segment) => {
    const part = segment.trim();
    if (SKIPPED.test(part) || SIZE_MARK.test(part)) {
      return [];
    }
    return segmentWords(part.replace(/^[^\p{L}\p{N}[(]+/u, ""));
  });
}

// --- One place's reading ------------------------------------------------------

type Reading = {
  resolution: string | null;
  source: string | null;
  hdr: string[];
  codecs: string[];
  atmos: boolean;
  channels: string | null;
};

/** The one value said, or none: two different ones is not a reading. */
function only(values: Iterable<string>): string | null {
  const distinct = [...new Set(values)];
  return distinct.length === 1 ? distinct[0]! : null;
}

function resolutionOf(tags: ReadonlyArray<string>): string | null {
  const lines = tags.filter((word) => RESOLUTION.test(word));
  if (lines.length === 0) {
    return tags.includes("4k") || tags.includes("uhd") ? "4K" : null;
  }
  // An explicit one outranks `UHD`, which names the disc a 1080p came off.
  return only(lines.map((word) => (word === "2160p" ? "4K" : word)));
}

function sourceOf(tags: ReadonlyArray<string>): string | null {
  let sources = tags.flatMap((word) => (word in SOURCES ? [SOURCES[word]!] : []));
  if (sources.includes("WEB-DL") || sources.includes("WEBRip")) {
    sources = sources.filter((source) => source !== "WEB");
  }
  if (tags.includes("remux")) {
    if (sources.some((source) => source !== "BluRay")) {
      return null;
    }
    return sources.length > 0 ? "BluRay REMUX" : "REMUX";
  }
  return only(sources);
}

function readingOf(tags: ReadonlyArray<string>): Reading {
  let hdr = [...new Set(HDR.flatMap(([word, name]) => (tags.includes(word) ? [name] : [])))];
  if (hdr.includes("HDR10") || hdr.includes("HDR10+")) {
    hdr = hdr.filter((name) => name !== "HDR");
  }
  return {
    resolution: resolutionOf(tags),
    source: sourceOf(tags),
    hdr,
    codecs: [...new Set(CODECS.flatMap(([word, name]) => (tags.includes(word) ? [name] : [])))],
    atmos: tags.includes("atmos"),
    channels: only(tags.flatMap((word) => (word.startsWith("ch") ? [word.slice(2)] : []))),
  };
}

/** The first place that says any; its plain `HDR` takes the kind a later one names. */
function hdrOf(readings: ReadonlyArray<Reading>): string[] {
  const hdr = readings.find((reading) => reading.hdr.length > 0)?.hdr ?? [];
  const kinds = readings
    .map((reading) => reading.hdr.filter((name) => name.startsWith("HDR10")))
    .find((names) => names.length > 0);
  return kinds ? hdr.flatMap((name) => (name === "HDR" ? kinds : [name])) : hdr;
}

function audioOf(readings: ReadonlyArray<Reading>): string | null {
  const [first, ...rest] = readings.find((reading) => reading.codecs.length > 0)?.codecs ?? [];
  const atmos = readings.some((reading) => reading.atmos) ? "Atmos" : null;
  const channels = readings.find((reading) => reading.channels)?.channels ?? null;
  const codecs = [[first, atmos].filter(Boolean).join(" "), ...rest].filter(Boolean).join(" + ");
  return [codecs, channels].filter(Boolean).join(" ") || null;
}

// --- Size ---------------------------------------------------------------------

const MARKED_SIZE = /(?:💾|📦|\bsize\s*:)\s*([\d.,]+)\s*([KMGT]i?B|B)\b/iu;
const SIZE_UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

/** A size in bytes the way Addons write one: `86.4 GB`, by 1024. */
export function formatBytes(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < SIZE_UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${unit === 0 ? value : Number(value.toFixed(value < 10 ? 2 : 1))} ${SIZE_UNITS[unit]}`;
}

function sizeOf(stream: Stream): string | null {
  // The Addon's number is the file's own; a written one may be a whole pack's.
  if (stream.videoSize) {
    return formatBytes(stream.videoSize);
  }
  const written = MARKED_SIZE.exec(`${stream.description ?? ""}\n${stream.name ?? ""}`);
  return written ? `${written[1]} ${written[2]}` : null;
}

// --- The Stream ---------------------------------------------------------------

function cachedOf(name: string): boolean | null {
  if (/⏳|⬇|\[[a-z]{2,4} download\]/iu.test(name)) {
    return false;
  }
  return /⚡|\[[A-Z]{2,4}\+\]/u.test(name) ? true : null;
}

function read(stream: Stream): StreamFacts {
  const lines = (stream.description ?? "").split("\n").map((line) => line.trim());
  const isFile = (line: string) => VIDEO_FILE.test(line);
  // Most particular first: the file (its own name, then a file line of the
  // description), the Addon's badges, then the rest it wrote, which for a season
  // pack describes the pack.
  const places = [
    stream.filename ? releaseWords(stream.filename) : [],
    lines.filter(isFile).flatMap(lineWords),
    (stream.name ?? "").split("\n").flatMap(lineWords),
    lines.filter((line) => !isFile(line)).flatMap(lineWords),
  ];
  const readings = places.map(readingOf);
  return {
    resolution: readings.find((reading) => reading.resolution)?.resolution ?? null,
    source: readings.find((reading) => reading.source)?.source ?? null,
    hdr: hdrOf(readings),
    audio: audioOf(readings),
    size: sizeOf(stream),
    cached: cachedOf(stream.name ?? ""),
  };
}

const held = new WeakMap<Stream, StreamFacts>();

/** Read once per Stream: a list of 1400 is drawn again on every change. */
export function streamFacts(stream: Stream): StreamFacts {
  let facts = held.get(stream);
  if (!facts) {
    facts = read(stream);
    held.set(stream, facts);
  }
  return facts;
}

// --- The row ------------------------------------------------------------------

export type StreamFactsRow = {
  /** The resolution, for the tier box. */
  tier: string | null;
  /** Source and HDR; audio and size where neither was read. */
  headline: string | null;
  /** Audio and size. */
  details: string | null;
  cached: "Cached" | "Not cached" | null;
  /** Everything the Addon wrote: the step that keeps it readable. */
  fullText: string;
  /** The accessible name: the facts in the row's order, then the Addon. */
  label: string;
};

/**
 * Everything the Addon wrote about a Stream, in a few lines: its name for it,
 * its description, and the filename where the description does not carry it.
 */
export function streamFullText(stream: Stream): string {
  const flow = (text: string | null) =>
    (text ?? "")
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean)
      .join(" · ");
  const description = flow(stream.description);
  const stem = stream.filename?.replace(VIDEO_FILE, "");
  const file = stem && !description.includes(stem) ? stream.filename : null;
  return [flow(stream.name), description, file].filter(Boolean).join("\n");
}

/** A Stream's name on a standard row: without the icon an Addon writes before it. */
export function releaseName(name: string): string {
  return name.replace(/^(?:\p{Extended_Pictographic}\uFE0F?\s*)+(?=\S)/u, "");
}

/**
 * The standard row of a Stream, or null where the Addon's own text is drawn:
 * the owner asked for it, or neither a resolution nor a source was read — the
 * two that tell Streams apart, without which a row would say less than the
 * words it replaces.
 */
export function streamFactsRow(
  stream: Stream,
  { ownText, addon }: { ownText: boolean; addon: string },
): StreamFactsRow | null {
  if (ownText) {
    return null;
  }
  const facts = streamFacts(stream);
  if (!facts.resolution && !facts.source) {
    return null;
  }
  const join = (parts: ReadonlyArray<string | null>) => parts.filter(Boolean).join(" · ") || null;
  const picture = join([facts.source, ...facts.hdr]);
  const rest = join([facts.audio, facts.size]);
  const cached = facts.cached === null ? null : facts.cached ? "Cached" : "Not cached";
  return {
    tier: facts.resolution,
    headline: picture ?? rest,
    details: picture ? rest : null,
    cached,
    fullText: streamFullText(stream),
    label: [
      facts.resolution,
      facts.source,
      ...facts.hdr,
      facts.audio,
      facts.size,
      cached,
      addon,
    ]
      .filter(Boolean)
      .join(", "),
  };
}
