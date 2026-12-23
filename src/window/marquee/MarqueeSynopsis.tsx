import { createRef, useLayoutEffect, useRef, useState, type RefObject } from "react";

import type { Intent } from "../../core/input";
import { textIsCut } from "../../core/marqueeTitle";
import { useShell } from "../context";

const PANEL_LEVEL = "synopsis-panel";

/**
 * The Title page's synopsis (#450). Cut by its clamp, it is a stop that opens
 * the whole text; shown whole, it is only text.
 */
export function MarqueeSynopsis({ name, text }: { name: string; text: string }) {
  const { push } = useShell();
  const paragraph = useRef<HTMLParagraphElement>(null);
  const [cut, setCut] = useState(false);

  useLayoutEffect(() => {
    const node = paragraph.current;
    if (!node) {
      return;
    }
    let live = true;
    const measure = () => {
      if (live) {
        setCut(textIsCut(node));
      }
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    // A font that arrives late reflows the lines without resizing the box.
    void document.fonts?.ready.then(measure);
    return () => {
      live = false;
      observer.disconnect();
    };
  }, [text]);

  const open = () => {
    const box = createRef<HTMLDivElement>();
    push({
      id: PANEL_LEVEL,
      name: "Synopsis",
      kind: "overlay",
      payload: {
        render: () => <SynopsisPanel name={name} text={text} box={box} />,
        onIntent: (intent) => scrollSynopsis(box.current, intent),
      },
    });
  };

  return (
    <div
      className="mq-title-synopsis-box"
      data-region="title-synopsis"
      data-kind="row"
      data-label="Synopsis"
    >
      <p ref={paragraph} className="mq-title-synopsis">
        {text}
      </p>
      {cut ? (
        <button
          type="button"
          className="mq-title-synopsis-more mq-focus-row"
          data-testid="title-synopsis-more"
          data-focusable
          aria-label="Read the whole synopsis"
          onClick={open}
        />
      ) : null}
    </div>
  );
}

/** Up and Down read on through the panel's text; the rest is the engine's. */
function scrollSynopsis(box: HTMLElement | null, intent: Intent): boolean {
  if (intent !== "up" && intent !== "down") {
    return false;
  }
  if (box) {
    box.scrollTop += (intent === "down" ? 1 : -1) * (box.clientHeight / 2);
  }
  return true;
}

function SynopsisPanel({
  name,
  text,
  box,
}: {
  name: string;
  text: string;
  box: RefObject<HTMLDivElement | null>;
}) {
  const { pop } = useShell();

  return (
    <div
      className="mq-synopsis-scrim"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          pop();
        }
      }}
    >
      <div
        className="mq-synopsis-panel"
        role="dialog"
        aria-modal="true"
        aria-label={`Synopsis of ${name}`}
        data-region="synopsis"
        data-kind="dialog"
        data-label="Synopsis"
      >
        <h2 className="mq-synopsis-heading">{name}</h2>
        <div
          ref={box}
          className="mq-synopsis-text mq-focus-row"
          data-testid="synopsis-text"
          data-focusable
          tabIndex={0}
        >
          {text}
        </div>
      </div>
    </div>
  );
}
