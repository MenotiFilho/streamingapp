/**
 * The focused Stream row's whole text, at the foot of its panel (#438): a
 * standard row shows what was read, and this keeps the rest one step away with
 * no press and without moving a row.
 *
 * It listens to the panel rather than taking props, so a focus move redraws
 * these lines and not a list of hundreds of rows.
 */

import { useLayoutEffect, useRef, useState } from "react";

export function StreamTextStrip() {
  const strip = useRef<HTMLParagraphElement>(null);
  const [text, setText] = useState("");

  // A layout effect, to be listening when the list takes its first focus.
  useLayoutEffect(() => {
    const panel = strip.current?.closest(".mq-pp-panel");
    if (!panel) {
      return;
    }
    const follow = (target: EventTarget | null) => {
      const row =
        target instanceof Element ? target.closest<HTMLElement>("[data-stream-text]") : null;
      setText(row?.dataset.streamText ?? "");
    };
    follow(document.activeElement);
    const onFocus = (event: Event) => follow(event.target);
    panel.addEventListener("focusin", onFocus);
    return () => panel.removeEventListener("focusin", onFocus);
  }, []);

  // Read by eye: a screen reader has the same words on the row itself.
  return (
    <p ref={strip} className="mq-pp-stream-text" data-testid="stream-full-text" aria-hidden="true">
      {text}
    </p>
  );
}
