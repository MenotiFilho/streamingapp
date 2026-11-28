import type { ReactNode } from "react";

import { gridFocusAheadForColumns } from "../../core/marqueeLayout";
import { useGridEnd, type GridEndOptions } from "../../core/react/useGridEnd";

/**
 * A grid's scrollport, which asks the next page near its end. A component of
 * its own because `useGridEnd` listens from its mount, and a port may arrive
 * only once its screen has a row to read.
 */
export function MarqueeGridPort({
  columns,
  className,
  testId,
  inert = false,
  children,
  ...paging
}: Omit<GridEndOptions, "ahead" | "margin"> & {
  /** How many cards one line of this grid holds, for the window as it is now. */
  columns: (viewportWidth: number, viewportHeight: number) => number;
  className: string;
  testId: string;
  inert?: boolean;
  children: ReactNode;
}) {
  const port = useGridEnd({
    ...paging,
    ahead: () => gridFocusAheadForColumns(columns(window.innerWidth, window.innerHeight)),
  });

  return (
    <section ref={port} className={className} data-testid={testId} inert={inert ? true : undefined}>
      {children}
    </section>
  );
}
