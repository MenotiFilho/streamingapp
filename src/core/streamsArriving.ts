/**
 * How a Streams list is put together while its Addons answer (ADR-0050). A
 * group already shown never moves: the next one goes below it, and an Addon
 * with nothing to play waits for the whole answer, at the end.
 */

import type { AddonStreams } from "./wire";

/** The groups to show after more have arrived. */
export function arrivedGroups(
  shown: readonly AddonStreams[],
  arrived: readonly AddonStreams[],
): AddonStreams[] {
  const held = new Set(shown.map((group) => group.addon));
  return [
    ...shown,
    ...arrived.filter((group) => group.streams.length > 0 && !held.has(group.addon)),
  ];
}

/** The groups to show once every Addon has answered. */
export function settledGroups(
  shown: readonly AddonStreams[],
  answer: readonly AddonStreams[],
): AddonStreams[] {
  const held = new Set(shown.map((group) => group.addon));
  const rest = answer.filter((group) => !held.has(group.addon));
  return [
    ...shown,
    ...rest.filter((group) => group.streams.length > 0),
    ...rest.filter((group) => group.streams.length === 0),
  ];
}

/** Who is still owed, in one line. */
export function waitingLine(names: readonly string[]): string | null {
  const last = names.at(-1);
  if (last === undefined) {
    return null;
  }
  const first = names.slice(0, -1).join(", ");
  return `Waiting for ${first ? `${first} and ${last}` : last}`;
}
