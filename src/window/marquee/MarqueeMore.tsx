import {
  useCallback,
  useLayoutEffect,
  useRef,
  type ComponentPropsWithRef,
} from "react";

import { inputModality, lastInputWasKeyboard } from "../../core/inputModality";
import type { MoreCard, RowMore } from "../../core/rowMore";
import { Icon } from "../../kit/icons";
import { focusAndReveal } from "../reveal";
import "./rowGrid.css";

export type MarqueeMoreProps = Omit<
  ComponentPropsWithRef<"button">,
  "children" | "onClick" | "aria-label" | "type" | "className" | "ref"
> & {
  /** The row it adds to, as the accessible name says it: *Popular (Cinemeta)*. */
  row: string;
  card: MoreCard;
  onPress: () => void;
};

/**
 * The *More* card that ends a row's track (#412), in the shape of the row's
 * posters: it adds twenty cards in place, and a *Try again* after a page failed.
 * While a page is on its way it says so and a press does nothing; it stays
 * mounted and focusable, so the focus on it has somewhere to be.
 */
export function MarqueeMoreCard({ row, card, onPress, ...button }: MarqueeMoreProps) {
  return (
    <button
      {...button}
      type="button"
      className="mq-more-card"
      data-busy={card.busy || undefined}
      data-focusable
      aria-label={`${card.label}: ${row}`}
      aria-disabled={card.busy || undefined}
      aria-busy={card.busy || undefined}
      onClick={() => {
        if (!card.busy) {
          onPress();
        }
      }}
    >
      <Icon name={card.label === "More" ? "plus" : "rotate-ccw"} className="mq-more-card-icon" />
      <span>{card.busy ? "Reading…" : card.label}</span>
    </button>
  );
}

/**
 * Where focus goes after a *More* press: to the first card it brought, or, when
 * the page came back with nothing, to the row's last card, so the card that
 * leaves does not take the focus with it. A mouse press moves nothing: the card
 * simply moves right as cards come in before it.
 *
 * `rowRef` goes on the row's section; `pressed` is called as the press is made,
 * before the store is told.
 */
export function useMoreFocus(more: RowMore) {
  const rowRef = useRef<HTMLElement | null>(null);
  const waiting = useRef<number | null>(null);

  useLayoutEffect(() => {
    const from = waiting.current;
    if (from === null) {
      return;
    }
    const items = rowRef.current?.querySelectorAll<HTMLElement>(".mq-carousel-track > li");
    // A page takes a while, and the owner may have gone on: focus is taken only
    // from the card that was pressed, or from nowhere once that card has left.
    const active = document.activeElement;
    const stillHere =
      active === null ||
      active === document.body ||
      (active.matches(".mq-more-card") && rowRef.current?.contains(active) === true);
    const landOn = (index: number) => {
      if (stillHere) {
        focusAndReveal(items?.[index]?.querySelector<HTMLElement>("[data-focusable]"), {
          force: true,
        });
      }
    };
    if (more.visible > from) {
      waiting.current = null;
      landOn(from);
    } else if (!more.card?.busy) {
      waiting.current = null;
      if (!more.card && more.visible > 0) {
        landOn(more.visible - 1);
      }
    }
  });

  const pressed = useCallback(
    (visible: number) => {
      const byKeys = inputModality() === "navigation" || lastInputWasKeyboard();
      waiting.current = byKeys ? visible : null;
    },
    [],
  );
  return { rowRef, pressed };
}
