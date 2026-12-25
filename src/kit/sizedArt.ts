import { useCallback, useRef, useSyncExternalStore } from "react";

import { sizedArt, type ArtKind } from "../core/artwork";

function onResize(changed: () => void) {
  window.addEventListener("resize", changed);
  return () => window.removeEventListener("resize", changed);
}

/**
 * `url` at the size for something drawn `drawnWidth()` CSS pixels wide, asked
 * for again when the window grows: it opens small and is maximised after Home
 * is drawn. When it shrinks, the larger file already here is kept.
 */
export function useSizedArt<T extends string | null | undefined>(
  url: T,
  kind: ArtKind,
  drawnWidth: () => number,
  smallDevice = false,
): T | string {
  const widest = useRef(0);
  // In device pixels, so that a move to a denser screen counts as growing.
  const read = useCallback(() => {
    widest.current = Math.max(widest.current, drawnWidth() * window.devicePixelRatio);
    return sizedArt(url, kind, widest.current, 1, smallDevice);
  }, [url, kind, drawnWidth, smallDevice]);
  return useSyncExternalStore(onResize, read);
}
