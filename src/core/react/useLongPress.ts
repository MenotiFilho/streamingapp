import { useEffect, useRef, type MouseEvent, type PointerEvent } from "react";

import { LONG_PRESS_MS, pressMoved } from "../longPress";

/**
 * Drop the click the finger still down leaves on lifting. It lands on whatever
 * is under it by then, which is the dim of the menu the press opened. A press
 * that leaves no click is over by the next one.
 */
function swallowClick() {
  const done = () => {
    window.removeEventListener("click", swallow, true);
    window.removeEventListener("pointerdown", done, true);
  };
  const swallow = (event: Event) => {
    event.preventDefault();
    event.stopPropagation();
    done();
  };
  window.addEventListener("click", swallow, true);
  window.addEventListener("pointerdown", done, true);
}

/**
 * A long press, or the browser's own context-menu gesture, on one control,
 * without the browser's menu. With no `onLong` the control is only itself.
 */
export function useLongPress(onLong: ((element: HTMLElement) => void) | undefined) {
  const held = useRef<{ x: number; y: number; timer: number } | null>(null);
  const fired = useRef(false);

  const cancel = () => {
    if (held.current) {
      window.clearTimeout(held.current.timer);
      held.current = null;
    }
  };
  useEffect(() => cancel, []);

  if (!onLong) {
    return {};
  }

  const fire = (element: HTMLElement) => {
    if (fired.current) {
      return;
    }
    fired.current = true;
    // Only a finger still down has a click to come.
    if (held.current) {
      swallowClick();
    }
    cancel();
    onLong(element);
  };

  return {
    onPointerDown: (event: PointerEvent<HTMLElement>) => {
      cancel();
      fired.current = false;
      if (event.button !== 0) {
        return;
      }
      const element = event.currentTarget;
      held.current = {
        x: event.clientX,
        y: event.clientY,
        timer: window.setTimeout(() => fire(element), LONG_PRESS_MS),
      };
    },
    onPointerMove: (event: PointerEvent<HTMLElement>) => {
      const from = held.current;
      if (from && pressMoved(from, { x: event.clientX, y: event.clientY })) {
        cancel();
      }
    },
    onPointerUp: cancel,
    // A scroll that takes the touch over ends the press.
    onPointerCancel: cancel,
    onPointerLeave: cancel,
    onContextMenu: (event: MouseEvent<HTMLElement>) => {
      event.preventDefault();
      fire(event.currentTarget);
    },
  };
}
