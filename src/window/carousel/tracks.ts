/**
 * The carousels on the page, for the focus side of them (#487): the reveal
 * moves a row through the row's own glide, and a row still on its way is
 * measured where it will rest.
 */

export type RowGlide = {
  /** Where a reveal's glide is taking the row, or null when none is running. */
  goal: () => number | null;
  /**
   * Take the row `left` px on from where it will rest. `walked` is a move in a
   * direction; `reach` is how far behind the glide may be.
   */
  move: (left: number, walked: boolean, reach: number) => void;
};

const rows = new WeakMap<Element, RowGlide>();

export function registerRow(track: Element, glide: RowGlide): () => void {
  rows.set(track, glide);
  return () => void rows.delete(track);
}

export function rowGlideOf(track: Element): RowGlide | undefined {
  return rows.get(track);
}

/**
 * How far a control still has to travel towards the start before its row
 * rests. A measurement takes it off, so a press during a glide is judged on the
 * page as it will be, never on a half-way position.
 */
export function restingShift(control: object): number {
  if (!(control instanceof Element)) {
    return 0;
  }
  const track = control.parentElement?.closest(".mq-carousel-track");
  const goal = track ? rows.get(track)?.goal() : null;
  return track && goal != null ? goal - track.scrollLeft : 0;
}
