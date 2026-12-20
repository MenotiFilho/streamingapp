import type { ComponentPropsWithRef, MouseEvent } from "react";

import { Button } from "../../kit/Button";
import { scriptFocusOptions } from "../reveal";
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
 * first one. The arrows pass it by (`data-focus-shortcut`) and use the *More*
 * card that ends the row (#412).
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
