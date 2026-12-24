import { createContext, useContext, useEffect, useRef, type RefObject } from "react";

/** A panel's say on Back before the frame's: true when it took the press. */
export type BackTrap = () => boolean;

/** How the frame is handed a trap; the newest is asked first. */
export const BackTrapContext = createContext<(trap: BackTrap) => () => void>(() => () => {});

/** While `open`, Back closes the panel at `root` rather than leaving its screen. */
export function useBackCloses(open: boolean, root: RefObject<Element | null>, close: () => void) {
  const hold = useContext(BackTrapContext);
  const latest = useRef(close);
  latest.current = close;

  useEffect(() => {
    if (!open) {
      return;
    }
    return hold(() => {
      // A panel beneath another level is not the one Back is for.
      if (!root.current || root.current.closest("[inert]")) {
        return false;
      }
      latest.current();
      return true;
    });
  }, [open, hold, root]);
}
