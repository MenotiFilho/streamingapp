import { useCallback, useEffect, useLayoutEffect, useRef, type RefObject } from "react";

/** Tell `onGone`, as the panel at `root` leaves, whether focus was the panel's. */
export function useFocusOnLeaving(
  root: RefObject<Element | null>,
  onGone: (hadFocus: boolean) => void,
) {
  const inside = useRef(false);
  const latest = useRef(onGone);
  latest.current = onGone;

  useEffect(() => {
    const follow = (event: FocusEvent) => {
      inside.current = Boolean(root.current?.contains(event.target as Node));
    };
    // Arrival may have focused the panel before this listens.
    if (root.current?.contains(document.activeElement)) {
      inside.current = true;
    }
    document.addEventListener("focusin", follow);
    return () => document.removeEventListener("focusin", follow);
  }, [root]);

  useLayoutEffect(() => {
    const panel = root.current;
    return () => {
      // A button disabled while it asks drops focus to the body: still the panel's.
      const active = document.activeElement;
      latest.current(
        inside.current && (active === document.body || Boolean(panel?.contains(active))),
      );
    };
  }, [root]);
}

/**
 * Where focus goes when a sign-in takes the panel that held it: `land`, in the
 * commit that removes it, before the focus engine falls back to the rail.
 * Returns what the panel tells on leaving.
 */
export function useSignInLanding(signedIn: boolean, land: () => void) {
  const owed = useRef(false);
  useLayoutEffect(() => {
    if (!owed.current) {
      return;
    }
    owed.current = false;
    if (signedIn) {
      land();
    }
  });
  return useCallback((hadFocus: boolean) => {
    owed.current = hadFocus;
  }, []);
}
