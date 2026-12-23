/**
 * What a held Left or Right asks of the Stream, one rule for the keyboard and
 * the pad (#441): the step grows with the repeats of the hold, and letting go or
 * turning round starts a new press at ten seconds.
 */

/** One press, the same step as the −10s and +10s transport buttons. */
export const SEEK_STEP_SECONDS = 10;

/**
 * The repeat from which each step applies. At the room's repeat cadence that is
 * about 1.4 s, 2.8 s and 6.3 s into the hold, which crosses two hours in under
 * ten seconds.
 */
const GROWTH: ReadonlyArray<{ from: number; seconds: number }> = [
  { from: 38, seconds: 300 },
  { from: 16, seconds: 60 },
  { from: 7, seconds: 30 },
];

/**
 * How short of the end a held seek stops. The Host lets a seek reach the
 * duration, and there the Player ends the Stream, which starts Autoplay.
 */
export const HELD_END_MARGIN_SECONDS = 30;

/** Seconds the `repeats`-th repeat of a hold moves; the press itself is 0. */
export function heldSeekStep(repeats: number): number {
  return GROWTH.find((step) => repeats >= step.from)?.seconds ?? SEEK_STEP_SECONDS;
}

/** Where that repeat lands, going back (-1) or forward (1) from `from`. */
export function heldSeekTarget(
  from: number,
  direction: -1 | 1,
  repeats: number,
  duration: number,
): number {
  const wanted = from + direction * heldSeekStep(repeats);
  if (direction < 0) {
    return Math.max(0, wanted);
  }
  // A single press may still reach the end; a hold that is already past the
  // margin stays where it is instead of moving back.
  const end = repeats === 0 ? duration : Math.max(from, duration - HELD_END_MARGIN_SECONDS);
  return Math.min(end, wanted);
}
