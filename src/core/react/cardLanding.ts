import { landingKey } from "../cardMenu";

/**
 * Where focus goes once an Action on `card` has redrawn its `[data-card-list]`:
 * the Title's own card where it is still there (a series marked watched moves to
 * its next episode), else its neighbour as the row stood before, else the last
 * control above the list. The answer is read after the row is redrawn.
 */
export function planCardLanding(card: HTMLElement): () => HTMLElement | null {
  const doc = card.ownerDocument;
  const list = card.closest<HTMLElement>("[data-card-list]");
  if (!list) {
    return () => null;
  }
  const cards = () => [...list.querySelectorAll<HTMLElement>("[data-card-key]")];
  const own = card.dataset.cardKey ?? "";
  const neighbour = landingKey(
    cards().map((held) => held.dataset.cardKey ?? ""),
    own,
  );
  const named = (key: string | null) => cards().find((held) => held.dataset.cardKey === key);
  const above = [...doc.querySelectorAll<HTMLElement>("[data-focusable]:not(:disabled)")].filter(
    (control) =>
      !list.contains(control) &&
      Boolean(control.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING) &&
      !control.closest('[data-region="rail"], [data-kind="window"], [data-focus-shortcut]'),
  );
  return () =>
    named(own) ??
    named(neighbour) ??
    above.filter((control) => control.isConnected).pop() ??
    null;
}
