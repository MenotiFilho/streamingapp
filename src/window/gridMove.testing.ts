import { decideMove } from "./focus";
import { focusOf, readLevel } from "./layout";

/**
 * The control Right lands on from `card`, or null where the move is blocked.
 * jsdom measures nothing, so only a rule that reads a grid's order can answer.
 */
export function rightOf(card: HTMLElement): HTMLElement | null {
  const { layout, elements } = readLevel(card.ownerDocument.body, {});
  const focus = focusOf(card, elements);
  if (!focus) {
    throw new Error("the card is not a control of the level");
  }
  const decision = decideMove(layout, focus, "right");
  if (decision.kind === "blocked") {
    return null;
  }
  return elements[decision.regionId]?.[decision.index] ?? null;
}
