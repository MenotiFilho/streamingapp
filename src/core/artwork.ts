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
 * How far a file may be stretched before the next size up is asked for. A
 * backdrop is under scrims, and 1280 across a 1080p screen is not worth the 4K
 * file; a poster is read for its lettering.
 */
const STRETCH: Record<ArtKind, number> = { poster: 1, backdrop: 1.5 };

const TMDB = /^(https:\/\/image\.tmdb\.org\/t\/p\/)(original|w\d+)(\/.+)$/;

/**
 * `url` at the size for something drawn `width` CSS pixels wide on a screen of
 * `ratio` device pixels to each. Never more than the address already asks for,
 * and any address that is not a sized TMDB image comes back as it was.
 */
export function sizedArt<T extends string | null | undefined>(
  url: T,
  kind: ArtKind,
  width: number,
  ratio: number,
): T | string {
  const match = typeof url === "string" ? TMDB.exec(url) : null;
  if (!match) {
    return url;
  }
  const [, base, given, path] = match;
  const needed = width * ratio;
  const fits = WIDTHS[kind].find((size) => size * STRETCH[kind] >= needed);
  const wanted = fits ?? (kind === "backdrop" ? Infinity : WIDTHS.poster.at(-1)!);
  const held = given === "original" ? Infinity : Number(given!.slice(1));
  if (wanted >= held) {
    return url;
  }
  return `${base}w${wanted}${path}`;
}
