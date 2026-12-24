/** How many are held: the cards of a few rows, each well under 100 KB. */
const HELD = 60;

const held = new Map<string, HTMLImageElement>();

/**
 * Fetch a logo before the screen that draws it. A card shows only its poster,
 * so without this the logo starts to load when the hero or the Title page is
 * already on screen, and comes in late. After the art that is on screen, by
 * priority; the images held are the ones the browser keeps at hand.
 */
export function warmLogo(logo: string | null | undefined): void {
  if (!logo || held.has(logo)) {
    return;
  }
  const image = new Image();
  image.fetchPriority = "low";
  image.decoding = "async";
  image.src = logo;
  held.set(logo, image);
  const oldest = held.keys().next().value;
  if (held.size > HELD && oldest !== undefined) {
    held.delete(oldest);
  }
}
