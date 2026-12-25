import { useEffect, useState } from "react";

import { useArtChain } from "./cards";

/** How many are held: the cards of a few rows, each well under 100 KB. */
const HELD = 60;

/** Told on the held image once it is known whether there is a logo to draw. */
const READY = "logo-ready";
const GONE = "logo-gone";

/** What a loaded logo turned out to be, from its pixels. */
export type LogoLook = "drawn" | "dark" | "blank";

/** What an `<img>` of the logo takes; `data-tone` has a near-black one drawn white. */
export type LogoArt = {
  src: string;
  crossOrigin?: "anonymous";
  "data-tone"?: "dark";
};

type Held = { image: HTMLImageElement; art: LogoArt | null; gone: boolean };

const held = new Map<string, Held>();

const SAMPLE = { width: 64, height: 32 };

/**
 * Judge a logo by its RGBA pixels. A file with nothing drawn in it loads like
 * any other and would leave an empty space. Near-black is by the strongest
 * channel, not by luminance: a deep red one reads well on the canvas.
 */
export function lookOfLogo(pixels: ArrayLike<number>): LogoLook {
  const strongest: number[] = [];
  for (let at = 0; at + 3 < pixels.length; at += 4) {
    if (pixels[at + 3]! > 64) {
      strongest.push(Math.max(pixels[at]!, pixels[at + 1]!, pixels[at + 2]!));
    }
  }
  if (strongest.length === 0) {
    return "blank";
  }
  strongest.sort((a, b) => a - b);
  return strongest[Math.floor(strongest.length * 0.95)]! < 60 ? "dark" : "drawn";
}

/** A logo that cannot be read, as from a host with no CORS, is drawn as sent. */
function look(image: HTMLImageElement): LogoLook {
  try {
    const canvas = document.createElement("canvas");
    Object.assign(canvas, SAMPLE);
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) {
      return "drawn";
    }
    context.drawImage(image, 0, 0, SAMPLE.width, SAMPLE.height);
    return lookOfLogo(context.getImageData(0, 0, SAMPLE.width, SAMPLE.height).data);
  } catch {
    return "drawn";
  }
}

function hold(logo: string, priority: "low" | "auto"): Held {
  const known = held.get(logo);
  if (known) {
    return known;
  }
  const image = new Image();
  const entry: Held = { image, art: null, gone: false };
  const lose = () => {
    entry.gone = true;
    image.dispatchEvent(new Event(GONE));
  };
  const settle = () => {
    if (entry.art || entry.gone) {
      return;
    }
    const seen = look(image);
    if (seen === "blank") {
      lose();
      return;
    }
    entry.art = {
      // Before `src`: the request is made the same way, so the held file serves it.
      ...(image.crossOrigin ? { crossOrigin: "anonymous" } : {}),
      src: logo,
      ...(seen === "dark" ? { "data-tone": "dark" } : {}),
    };
    image.dispatchEvent(new Event(READY));
  };
  image.fetchPriority = priority;
  image.decoding = "async";
  // Asked with CORS so its pixels can be read; a host without it is asked plainly.
  image.crossOrigin = "anonymous";
  image.addEventListener("load", settle);
  image.addEventListener("error", () => {
    if (image.crossOrigin) {
      image.crossOrigin = null;
      image.src = logo;
      return;
    }
    // The next screen to want it asks again.
    held.delete(logo);
    lose();
  });
  held.set(logo, entry);
  image.src = logo;
  if (image.complete && image.naturalWidth > 0) {
    // The browser still had it.
    settle();
  }
  const oldest = held.keys().next().value;
  if (held.size > HELD && oldest !== undefined) {
    held.delete(oldest);
  }
  return entry;
}

/** Run once the page has nothing to do; WebKit has no `requestIdleCallback`. */
function whenIdle(work: () => void): void {
  if (typeof requestIdleCallback === "function") {
    requestIdleCallback(work, { timeout: 2000 });
  } else {
    setTimeout(work, 200);
  }
}

/**
 * Fetch a logo before the screen that draws it. A card shows only its poster,
 * so without this the logo starts to load when the hero or the Title page is
 * already on screen. It goes after the art that is on screen, by priority, and
 * when the page is idle: reading its pixels would compete with a row drawing.
 */
export function warmLogo(logo: string | null | undefined): void {
  if (logo && !held.has(logo)) {
    whenIdle(() => hold(logo, "low"));
  }
}

/**
 * The logo to draw now, or null while there is none to draw: until it has
 * loaded, and where it is blank or never comes, the caller draws the name in its
 * place, so a logo is never an empty space. The report that it did not load is
 * `useArtChain`'s.
 */
export function useLogoArt(
  candidates: ReadonlyArray<string | null | undefined>,
): [LogoArt | null, (failedArt: string) => void] {
  const [candidate, fail] = useArtChain(candidates);
  const [loaded, setLoaded] = useState<LogoArt | null>(null);

  useEffect(() => {
    if (!candidate) {
      return;
    }
    const entry = hold(candidate, "auto");
    if (entry.art) {
      setLoaded(entry.art);
      return;
    }
    if (entry.gone) {
      fail(candidate);
      return;
    }
    const { image } = entry;
    const onReady = () => setLoaded(entry.art);
    const onGone = () => fail(candidate);
    image.addEventListener(READY, onReady);
    image.addEventListener(GONE, onGone);
    return () => {
      image.removeEventListener(READY, onReady);
      image.removeEventListener(GONE, onGone);
    };
  }, [candidate, fail]);

  if (!candidate) {
    return [null, fail];
  }
  return [loaded?.src === candidate ? loaded : (held.get(candidate)?.art ?? null), fail];
}
