/**
 * How a release is named (#438): the tags an Addon or a release writes, and
 * which words of a name are tags and not its Title. Read by the Stream facts
 * and by the Stream languages.
 */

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

export function words(text: string): string[] {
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

export const RESOLUTION = /^(360|480|576|720|1080|1440|2160|4320)[pi]$/;
export const EPISODE = /^(s\d{1,2}(e\d{1,3})*|\d{1,2}x\d{2,3})$/;
export const YEAR = /^(19|20)\d\d$/;

export const SOURCES: Record<string, string> = {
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

export const HDR: ReadonlyArray<[word: string, name: string]> = [
  ["dovi", "Dolby Vision"],
  ["dv", "Dolby Vision"],
  ["hdr10plus", "HDR10+"],
  ["hdr10", "HDR10"],
  ["hlg", "HLG"],
  ["hdr", "HDR"],
];

/** Best first, which is the order two codecs are listed in. */
export const CODECS: ReadonlyArray<[word: string, name: string]> = [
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

export function isTag(word: string): boolean {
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

export const VIDEO_FILE = /\.(mkv|mp4|avi|m4v|mov|ts|m2ts|wmv|webm|iso)\s*$/i;
// The release group, with a tracker's bracket after it: its letters are a name.
const RELEASE_GROUP = /-[a-z0-9]+(?=(\s*\[[^\]]*\])?\s*$)/i;
const COMPOUND_END = /(web-?dl|blu-?ray|dts-?hd(-?ma)?|dts-?x|-rip|-ray|e?-?ac-?3)\s*$/i;

/**
 * The tag words of a release name: what follows its year, or for an episode the
 * first tag no Title would write. With neither, nothing short of such a tag.
 */
export function releaseWords(text: string): string[] {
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
