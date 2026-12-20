/**
 * How far a Search row has been shown (#412).
 *
 * A Search screen is unmounted when a Title opens above it, and Back must find
 * each row as it was left. Home keeps its counts with its pages; an Addon's
 * search row has no next page, so what it keeps is only how many of the cards it
 * holds are drawn. The count is this client's own browse, never the Host's
 * state (ADR-0005).
 */

import { SnapshotStore, sameMap } from "./store";

/** The key a Search row's shown count lives under in `ShownStore`. */
export function searchShownKey(query: string, rowKey: string): string {
  return `${query}\u0000${rowKey}`;
}

export class ShownStore extends SnapshotStore<ReadonlyMap<string, number>> {
  constructor() {
    super(new Map());
  }

  /** Draw `count` cards of the row under `key`. */
  set(key: string, count: number): void {
    const next = new Map(this.getSnapshot());
    next.set(key, count);
    this.publishSnapshot(next, (previous) => sameMap(previous, next));
  }
}
