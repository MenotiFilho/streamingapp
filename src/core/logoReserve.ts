/**
 * The logo tried where a Title's own is missing, does not load or turns out
 * blank: metahub's, the art host Cinemeta draws from, which files one under an
 * IMDb id. `null` where no id names one; a Title it has none for answers 404,
 * and the name stays (#540).
 */
export function logoReserve(...ids: ReadonlyArray<string | null | undefined>): string | null {
  for (const id of ids) {
    // A series' Video is `tt…:season:episode`, and says its Title's id too.
    const imdb = /^tt\d+(?=$|:)/.exec(id ?? "")?.[0];
    if (imdb) {
      return `https://images.metahub.space/logo/medium/${imdb}/img`;
    }
  }
  return null;
}
