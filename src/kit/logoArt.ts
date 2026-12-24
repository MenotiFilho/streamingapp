import { useEffect, useState } from "react";

import { useArtChain } from "./cards";

/** How many are held: the cards of a few rows, each well under 100 KB. */
const HELD = 60;

type Held = { image: HTMLImageElement; ready: boolean };

const held = new Map<string, Held>();

const isReady = (logo: string) => held.get(logo)?.ready ?? false;

function hold(logo: string, priority: "low" | "auto"): Held {
  const known = held.get(logo);
  if (known) {
    return known;
  }
  const image = new Image();
  const entry: Held = { image, ready: false };
  image.fetchPriority = priority;
  image.decoding = "async";
  image.addEventListener("load", () => {
    entry.ready = true;
  });
  // The next screen to want it asks again.
  image.addEventListener("error", () => held.delete(logo));
  image.src = logo;
  // The browser still had it.
  entry.ready = image.complete && image.naturalWidth > 0;
  held.set(logo, entry);
  const oldest = held.keys().next().value;
  if (held.size > HELD && oldest !== undefined) {
    held.delete(oldest);
  }
  return entry;
}

/**
 * Fetch a logo before the screen that draws it. A card shows only its poster,
 * so without this the logo starts to load when the hero or the Title page is
 * already on screen. It goes after the art that is on screen, by priority.
 */
export function warmLogo(logo: string | null | undefined): void {
  if (logo) {
    hold(logo, "low");
  }
}

/**
 * The logo to draw now, or null while there is none to draw: until it has
 * loaded the caller draws the name in its place, so a slow logo is never an
 * empty space. The report that it did not load is `useArtChain`'s.
 */
export function useLogoArt(
  candidates: ReadonlyArray<string | null | undefined>,
): [string | null, (failedArt: string) => void] {
  const [candidate, fail] = useArtChain(candidates);
  const [loaded, setLoaded] = useState<string | null>(null);

  useEffect(() => {
    if (!candidate) {
      return;
    }
    const { image, ready } = hold(candidate, "auto");
    if (ready) {
      setLoaded(candidate);
      return;
    }
    const onLoad = () => setLoaded(candidate);
    const onError = () => fail(candidate);
    image.addEventListener("load", onLoad);
    image.addEventListener("error", onError);
    return () => {
      image.removeEventListener("load", onLoad);
      image.removeEventListener("error", onError);
    };
  }, [candidate, fail]);

  const drawn = candidate !== null && (loaded === candidate || isReady(candidate));
  return [drawn ? candidate : null, fail];
}
