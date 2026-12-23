/**
 * Keep the chosen chip of a sideways strip in sight: a series with dozens of
 * seasons draws the season being watched far past the strip's first screenful.
 */

/** The offset that puts an item in the middle of its track, within its ends. */
export function centredScroll(
  track: { clientWidth: number; scrollWidth: number },
  item: { left: number; width: number },
): number {
  const end = Math.max(0, track.scrollWidth - track.clientWidth);
  const centred = item.left + item.width / 2 - track.clientWidth / 2;
  return Math.min(Math.max(0, centred), end);
}

/**
 * A ref for the chosen item of a strip whose parent scrolls. React calls it when
 * the strip is drawn and again when another item is chosen. It writes the
 * track's own `scrollLeft`, so no scrollport around the strip moves, and reads
 * layout offsets, which a panel still scaling into place does not distort.
 */
export function centreInTrack(item: HTMLElement | null): void {
  const track = item?.parentElement;
  const first = track?.firstElementChild;
  if (!item || !track || !(first instanceof HTMLElement)) {
    return;
  }
  track.scrollLeft = centredScroll(track, {
    left: item.offsetLeft - first.offsetLeft,
    width: item.offsetWidth,
  });
}

/** `centreInTrack` for a list that scrolls its own rows, up and down. */
export function centreInColumn(item: HTMLElement | null): void {
  const list = item?.parentElement;
  const first = list?.firstElementChild;
  if (!item || !list || !(first instanceof HTMLElement)) {
    return;
  }
  list.scrollTop = centredScroll(
    { clientWidth: list.clientHeight, scrollWidth: list.scrollHeight },
    { left: item.offsetTop - first.offsetTop, width: item.offsetHeight },
  );
}

/** The edges of a scrolling list that have more beyond them. */
export function cutEdges(list: {
  scrollTop: number;
  clientHeight: number;
  scrollHeight: number;
}): { above: boolean; below: boolean } {
  // A scroll position is fractional under display scaling.
  return {
    above: list.scrollTop > 1,
    below: list.scrollHeight - list.clientHeight - list.scrollTop > 1,
  };
}
