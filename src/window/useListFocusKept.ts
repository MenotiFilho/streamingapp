import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";

import { rowAfterChange } from "../core/addonSync";
import { focusAndReveal } from "./reveal";

/**
 * Keeps focus on its row when the list is reordered or shortened under it, as a
 * sync does. `whenEmpty` takes it where no row is left.
 */
export function useListFocusKept(
  root: RefObject<Element | null>,
  ids: readonly string[],
  whenEmpty: string,
) {
  const held = useRef<{ id: string; element: HTMLElement } | null>(null);
  const before = useRef(ids);

  useEffect(() => {
    const follow = (event: FocusEvent) => {
      const element = event.target as HTMLElement;
      const id = root.current?.contains(element)
        ? element.closest<HTMLElement>("[data-addon-id]")?.dataset.addonId
        : undefined;
      held.current = id === undefined ? null : { id, element };
    };
    document.addEventListener("focusin", follow);
    return () => document.removeEventListener("focusin", follow);
  }, [root]);

  useLayoutEffect(() => {
    const previous = before.current;
    before.current = ids;
    const focus = held.current;
    if (!focus || document.activeElement !== document.body) {
      return;
    }
    if (previous.length === ids.length && previous.every((id, at) => ids[at] === id)) {
      return;
    }
    const next = rowAfterChange(previous, ids, focus.id);
    const row = Array.from(root.current?.querySelectorAll<HTMLElement>("[data-addon-id]") ?? []).find(
      (element) => element.dataset.addonId === next,
    );
    focusAndReveal(
      next === focus.id && focus.element.isConnected
        ? focus.element
        : (row?.querySelector<HTMLElement>("button[data-focusable]") ??
            root.current?.querySelector<HTMLElement>(whenEmpty) ??
            null),
    );
  });
}
