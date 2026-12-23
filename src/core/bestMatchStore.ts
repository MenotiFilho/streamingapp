/**
 * The *Best match* cards each query has shown (#449), kept for the Session so
 * Back from a Title finds them where they were. A query with an entry, empty or
 * not, is open: later answers only append. What is kept is `keepShown`'s.
 */

import { keepShown, type BestCard } from "./bestMatch";
import { SnapshotStore, sameMap } from "./store";

const NONE: readonly BestCard[] = [];

export class BestMatchStore extends SnapshotStore<ReadonlyMap<string, readonly BestCard[]>> {
  constructor() {
    super(new Map());
  }

  /** Open the query's row, or add to it what a new ranking brought. */
  show(query: string, ranked: readonly BestCard[]): void {
    const next = new Map(this.getSnapshot());
    next.set(query, keepShown(next.get(query) ?? NONE, ranked));
    this.publishSnapshot(next, (previous) => sameMap(previous, next));
  }

  forget(query: string): void {
    const next = new Map(this.getSnapshot());
    next.delete(query);
    this.publishSnapshot(next, (previous) => sameMap(previous, next));
  }
}
