import { useEffect, useRef } from "react";

import { padIntents, REPEAT_AFTER_MS, REPEAT_EVERY_MS, REPEATABLE, type Intent } from "../core/input";

// The repeat rule is the input table's; the hook that runs it reads it from the
// core, and window consumers keep this door.
export { REPEATABLE };

const releaseListeners = new Set<(intent: Intent) => void>();

/** Told when the pad poll sees a held intent end. Returns the unsubscribe. */
export function onPadRelease(listener: (intent: Intent) => void): () => void {
  releaseListeners.add(listener);
  return () => {
    releaseListeners.delete(listener);
  };
}

/**
 * Poll the standard-mapping gamepad, because the Gamepad API has no key event
 * to listen to.
 *
 * The first press of a held direction fires at once; holding it fires again
 * after `REPEAT_AFTER`, then every `REPEAT_EVERY`, each call saying which repeat
 * of the hold it is (0 for the press), and `onPadRelease` says when it ends: the
 * button let go, the pad gone, or the page hidden, where no frame would see it.
 * A pad that is not in the standard mapping is ignored rather than guessed at —
 * its button indexes are device-specific (research #49).
 */
export function useGamepad(
  onIntent: (intent: Intent, repeats: number) => void,
  mayRepeat: (intent: Intent) => boolean = (intent) => REPEATABLE.has(intent),
) {
  const latest = useRef(onIntent);
  latest.current = onIntent;
  const latestMayRepeat = useRef(mayRepeat);
  latestMayRepeat.current = mayRepeat;

  useEffect(() => {
    if (typeof navigator.getGamepads !== "function" || typeof requestAnimationFrame !== "function") {
      return;
    }

    let frame = 0;
    const held = new Map<Intent, boolean>();
    const next = new Map<Intent, number>();
    // Decided by what was under the press, so a held button never starts
    // repeating because something moved under it.
    const repeating = new Set<Intent>();
    const repeats = new Map<Intent, number>();

    const release = (intent: Intent) => {
      if (held.get(intent)) {
        held.set(intent, false);
        releaseListeners.forEach((listener) => listener(intent));
      }
    };
    const onVisibility = () => {
      if (document.visibilityState === "hidden") {
        [...held.keys()].forEach(release);
      }
    };
    document.addEventListener("visibilitychange", onVisibility);

    const poll = (now: number) => {
      let found: Gamepad | null = null;
      try {
        const pads = navigator.getGamepads();
        found = Array.from(pads).find((pad): pad is Gamepad => Boolean(pad?.connected)) ?? null;
      } catch {
        // A browser can refuse the Gamepad API entirely; the keyboard still works.
        found = null;
      }

      const intents = found ? padIntents(found) : [];
      const seen = new Set<Intent>();

      for (const intent of intents) {
        seen.add(intent);
        if (!held.get(intent)) {
          held.set(intent, true);
          next.set(intent, now + REPEAT_AFTER_MS);
          if (latestMayRepeat.current(intent)) {
            repeating.add(intent);
          } else {
            repeating.delete(intent);
          }
          repeats.set(intent, 0);
          latest.current(intent, 0);
          continue;
        }
        const due = next.get(intent) ?? 0;
        if (repeating.has(intent) && latestMayRepeat.current(intent) && now >= due) {
          next.set(intent, now + REPEAT_EVERY_MS);
          const count = (repeats.get(intent) ?? 0) + 1;
          repeats.set(intent, count);
          latest.current(intent, count);
        }
      }

      for (const intent of held.keys()) {
        if (!seen.has(intent)) {
          release(intent);
        }
      }

      frame = requestAnimationFrame(poll);
    };

    frame = requestAnimationFrame(poll);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);
}
