/**
 * Which size of an artwork to ask for. TMDB says the size in the address, so a
 * card can ask for the file near what it draws instead of the one it was given:
 * decoding a 4K backdrop is what a 1 GB device cannot afford.
 */

export type ArtKind = "poster" | "backdrop";

/** The widths TMDB has for each kind; past a backdrop's last one is `original`. */
const WIDTHS: Record<ArtKind, readonly number[]> = {
  poster: [185, 342, 500, 780],
  backdrop: [780, 1280],
};

/**
 * How far a small device stretches a backdrop before it asks for the next size
 * up. The next one after 1280 is the 4K file, which it cannot afford to decode
 * for a 1080p screen. A poster is read for its lettering and never stretched.
 */
const SMALL_DEVICE_STRETCH = 1.5;

/** `w342`, or a size cropped to a shape, `w600_and_h900_bestv2`. */
const TMDB = /^(https:\/\/image\.tmdb\.org\/t\/p\/)(original|w\d+(?:_and_h\d+\w*)?)(\/.+)$/;

/**
 * `url` at the size for something drawn `width` CSS pixels wide on a screen of
 * `ratio` device pixels to each. A poster is never asked for larger than its
 * address says; a backdrop is, for the Host's own ask for 780 and fill a window.
 * Any address that is not a sized TMDB image comes back as it was.
 * `smallDevice` is a Host that says what its device can take (ADR-0058 §3).
 */
export function sizedArt<T extends string | null | undefined>(
  url: T,
  kind: ArtKind,
  width: number,
  ratio: number,
  smallDevice = false,
): T | string {
  const match = typeof url === "string" ? TMDB.exec(url) : null;
  if (!match) {
    return url;
  }
  const [, base, given, path] = match;
  const needed = width * ratio;
  const stretch = smallDevice && kind === "backdrop" ? SMALL_DEVICE_STRETCH : 1;
  const fits = WIDTHS[kind].find((size) => size * stretch >= needed);
  const wanted = fits ?? (kind === "backdrop" ? Infinity : WIDTHS.poster.at(-1)!);
  const held = given === "original" ? Infinity : Number.parseInt(given!.slice(1), 10);
  if (wanted === held || (wanted > held && kind === "poster")) {
    return url;
  }
  return `${base}${wanted === Infinity ? "original" : `w${wanted}`}${path}`;
}
