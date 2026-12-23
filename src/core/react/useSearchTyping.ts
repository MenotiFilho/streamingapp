import { useEffect } from "react";

import type { SearchTyping } from "../searchTyping";

/**
 * A pending search belongs to a field a person can see: it is dropped when the
 * screen leaves or is covered. Only a screen drawn anew takes it up again —
 * uncovering one must not swap the rows under the focus Back restores.
 */
export function useSearchTyping(typing: SearchTyping, covered = false): void {
  useEffect(() => {
    typing.resume();
    return typing.leave;
  }, [typing]);

  useEffect(() => {
    if (covered) {
      typing.leave();
    }
  }, [typing, covered]);
}
