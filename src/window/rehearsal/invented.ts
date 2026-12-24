/**
 * Invented Titles for judging logos in the rehearsal with no network
 * (`rehearsal.html?titles=invented`): one with a logo, one with none, and one
 * whose logo fails to load. They answer in Cinemeta's shape.
 */

const svg = (width: number, height: number, body: string) =>
  `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}">${body}</svg>`,
  )}`;

const art = (colour: string) =>
  svg(1280, 720, `<rect width="1280" height="720" fill="${colour}"/>`);

const WORDMARK = svg(
  600,
  160,
  `<text x="0" y="120" font-family="serif" font-size="96" font-style="italic" fill="#fff">Paper Lantern</text>`,
);

/** Not a picture: it fails to decode, with nothing asked of a server. */
const BROKEN = "data:image/png;base64,AAAA";

const film = (id: string, name: string, colour: string, logo?: string) => ({
  id,
  type: "movie",
  name,
  poster: art(colour),
  background: art(colour),
  ...(logo ? { logo } : {}),
  description: "An invented film, for the rehearsal.",
  releaseInfo: "2026",
  runtime: "100 min",
});

const FILMS = [
  film("tt9000001", "The Paper Lantern", "#23405a", WORDMARK),
  film("tt9000002", "Quiet Harbour", "#3d2f4f"),
  film("tt9000003", "Glass Orchard", "#2f4a3a", BROKEN),
];

/** What an Addon would answer at `url`, from the invented Titles. */
export function inventedAnswer(url: string): unknown {
  if (url.includes("/catalog/")) {
    return { metas: url.includes("/catalog/movie/") ? FILMS : [], hasMore: false };
  }
  if (url.includes("/meta/")) {
    return { meta: FILMS.find((each) => url.endsWith(`/${each.id}.json`)) };
  }
  return { streams: [] };
}
