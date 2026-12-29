import { createContext, useContext, useEffect } from "react";

/** Set while a Back would walk away from something that cannot be called back. */
export const BackHold = createContext<{ current: boolean }>({ current: false });

export function useBackHold(on: boolean): void {
  const hold = useContext(BackHold);
  useEffect(() => {
    hold.current = on;
    return () => {
      hold.current = false;
    };
  }, [hold, on]);
}
