/**
 * How much of the picture the player's controls cover, told to the Host so the
 * Player keeps its subtitles above them (#432).
 */

/**
 * The fraction of the viewport's height at and below `controlsTop`, or 0 with
 * no controls or none laid out yet.
 */
export function coveredBottom(controlsTop: number | null, viewportHeight: number): number {
  if (controlsTop === null || controlsTop <= 0 || viewportHeight <= 0) {
    return 0;
  }
  const covered = Math.max(0, viewportHeight - controlsTop) / viewportHeight;
  // Three places are under a pixel or two: a layout that trembles says nothing new.
  return Math.round(covered * 1000) / 1000;
}

type Said = { bottom: number; stream: string };

/**
 * Says the covered fraction to the Host one value at a time, and then only the
 * latest: two sends in flight may arrive in either order, and the subtitle
 * would stay where the older one put it.
 */
export class CoverPicture {
  private wanted: Said | null = null;
  private sent: Said | null = null;
  private sending = false;

  constructor(private readonly send: (bottom: number) => Promise<unknown>) {}

  /**
   * The controls cover `bottom` of `stream`'s picture. Only changes are sent; a
   * cover is said again for another Stream, which the Host starts uncovered.
   */
  say(bottom: number, stream: string): void {
    this.wanted = { bottom, stream };
    void this.flush();
  }

  private async flush(): Promise<void> {
    if (this.sending) {
      return;
    }
    this.sending = true;
    while (this.wanted !== null && !same(this.wanted, this.sent)) {
      this.sent = this.wanted;
      // A send that failed is not tried again until something changes.
      await this.send(this.sent.bottom).catch(() => undefined);
    }
    this.sending = false;
  }
}

/** Nothing covered is the same on every Stream. */
function same(one: Said, other: Said | null): boolean {
  return (
    other !== null && one.bottom === other.bottom && (one.bottom === 0 || one.stream === other.stream)
  );
}
