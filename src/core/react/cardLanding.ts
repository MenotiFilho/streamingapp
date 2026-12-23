import { landingKey } from "../cardMenu";

/**
 * Where focus goes once `card` has left its place, decided before it leaves:
 * the neighbouring card of its `[data-card-list]`, else the last control above
 * that list still there. The answer is read after the row is redrawn.
 */
export function planCardLanding(card: HTMLElement): () => HTMLElement | null {
  const doc = card.ownerDocument;
  const list = card.closest<HTMLElement>("[data-card-list]");
  if (!list) {
    return () => null;
  }
  const cards = () => [...list.querySelectorAll<HTMLElement>("[data-card-key]")];
  const neighbour = landingKey(
    cards().map((held) => held.dataset.cardKey ?? ""),
    card.dataset.cardKey ?? "",
  );
  const above = [...doc.querySelectorAll<HTMLElement>("[data-focusable]:not(:disabled)")].filter(
    (control) =>
      !list.contains(control) &&
      Boolean(control.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING) &&
      !control.closest('[data-region="rail"], [data-kind="window"], [data-focus-shortcut]'),
  );
  return () =>
    cards().find((held) => held.isConnected && held.dataset.cardKey === neighbour) ??
    above.filter((control) => control.isConnected).pop() ??
    null;
}
