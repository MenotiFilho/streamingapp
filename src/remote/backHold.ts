import { createContext, useContext, useEffect } from "react";

/**
 * Held while leaving would walk away from something that cannot be called back:
 * Back and the dock do nothing until it is answered.
 */
export const BackHold = createContext<(held: boolean) => void>(() => {});

export function useBackHold(on: boolean): void {
  const hold = useContext(BackHold);
  useEffect(() => {
    hold(on);
    return () => hold(false);
  }, [hold, on]);
}
