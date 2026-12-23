/**
 * The name a phone pairs under, read off its user agent: `Chrome on Android`.
 *
 * Most browsers also say they are the ones they are built on, so both lists are
 * tried in order: whoever only claims to be Chrome or Safari comes first. No
 * version and no model, which would name the phone more than the owner asked.
 */
const BROWSERS: ReadonlyArray<readonly [string, RegExp]> = [
  ["Edge", /Edg(e|A|iOS)?\//],
  ["Opera", /(OPR|OPT|OPiOS)\//],
  ["Samsung Internet", /SamsungBrowser\//],
  ["Firefox", /(Firefox|FxiOS)\//],
  ["Chrome", /(Chrome|CriOS)\//],
  ["Safari", /Version\/[\d.]+ (Mobile\/\w+ )?Safari\//],
];

// iOS says "like Mac OS X", and Android says "Linux": both come before those.
const SYSTEMS: ReadonlyArray<readonly [string, RegExp]> = [
  ["iPad", /iPad/],
  ["iPhone", /iPhone|iPod/],
  ["Android", /Android/],
  ["Windows", /Windows/],
  ["macOS", /Macintosh/],
  ["Linux", /Linux/],
];

/** `touchPoints` finds the iPad: it says it is a Mac, and no Mac has a touch screen. */
export function deviceName(userAgent: string, touchPoints = 0): string {
  const named = (list: typeof BROWSERS) => list.find(([, mark]) => mark.test(userAgent))?.[0];
  // Safari's mark is also the old Android browser's, which is not Safari.
  const found = named(BROWSERS);
  const browser = found === "Safari" && !/Macintosh|iPhone|iPad|iPod/.test(userAgent) ? undefined : found;
  const said = named(SYSTEMS);
  const system = said === "macOS" && touchPoints > 1 ? "iPad" : said;
  if (browser && system) {
    return `${browser} on ${system}`;
  }
  return browser ?? system ?? "Phone";
}
