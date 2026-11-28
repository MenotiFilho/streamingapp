import {
  useCallback,
  useLayoutEffect,
  useRef,
  type ComponentPropsWithRef,
  type MouseEvent,
} from "react";

import { inputModality, lastInputWasKeyboard } from "../../core/inputModality";
import { Button } from "../../kit/Button";
import { Icon } from "../../kit/icons";
import { reveal, scriptFocusOptions } from "../reveal";
import "./rowGrid.css";

export type MarqueeSeeAllProps = Omit<
  ComponentPropsWithRef<"button">,
  "children" | "onClick" | "aria-label" | "type" | "className" | "ref"
> & {
  /** The row it opens, as the accessible name says it: *Popular (Cinemeta)*. */
  row: string;
  onOpen: () => void;
};

/**
 * Focus the control before its row's grid is pushed, so Back returns to it
 * wherever a click alone would not focus it.
 */
function open(onOpen: () => void) {
  return (event: MouseEvent<HTMLButtonElement>) => {
    event.currentTarget.focus(scriptFocusOptions());
    onOpen();
  };
}

/**
 * The row head's *See all* (#391): the pointer's way to the grid, and `Tab`'s
 * first one. The arrows pass it by (`data-focus-shortcut`) and use the card
 * that ends the row.
 */
export function MarqueeSeeAllLink({ row, onOpen, ...button }: MarqueeSeeAllProps) {
  return (
    <Button
      {...button}
      kind="ghost"
      size="md"
      className="mq-see-all-link"
      data-focus-shortcut
      aria-label={`See all of ${row}`}
      onClick={open(onOpen)}
    >
      See all
    </Button>
  );
}

/**
 * The *See all* card that ends a row's track, in the shape of the row's cards.
 *
 * It is the one control that moves while it holds focus: the pages its grid
 * read land before it. Under the keys or the pad it follows itself into view, on
 * Back's return and when a late page arrives; a mouse keeps the row where it is.
 */
export function MarqueeSeeAllCard({
  shape,
  row,
  after,
  onOpen,
  onFocus,
  ...button
}: MarqueeSeeAllProps & {
  shape: "poster" | "wide";
  /** How many cards come before it in the track. */
  after: number;
}) {
  const card = useRef<HTMLButtonElement | null>(null);
  const keepInView = useCallback(() => {
    const node = card.current;
    if (!node || document.activeElement !== node) {
      return;
    }
    if (inputModality() === "navigation" || lastInputWasKeyboard()) {
      // Only as far as it takes: the engine centres its own moves.
      reveal(node, { force: true, mode: "nearest" });
    }
  }, []);
  useLayoutEffect(keepInView, [after, keepInView]);

  return (
    <button
      {...button}
      ref={card}
      onFocus={(event) => {
        onFocus?.(event);
        keepInView();
      }}
      type="button"
      className="mq-see-all-card"
      data-shape={shape}
      data-focusable
      aria-label={`See all of ${row}`}
      onClick={open(onOpen)}
    >
      <Icon name="caret-right" className="mq-see-all-card-icon" />
      <span>See all</span>
    </button>
  );
}
