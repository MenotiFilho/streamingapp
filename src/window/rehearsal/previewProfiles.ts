/**
 * The rehearsal's Account profiles, from the page's address:
 * `?profiles=6` (up to 7, invented), `&open=p2` (else nobody is chosen),
 * `&check=slow` (a choice never answers), `&again=1` (no key to switch with)
 * and `&playing=1` (a Stream paused in the Player's own window).
 * The invented PIN is 1234.
 */

import type { ActionError } from "../../core/errors";
import type { Profile } from "../../core/wire";

const NAMES = ["", "Marina", "Kids", "Rafael", "Grandma Lucia", "Guest", "Theo"];
const WITH_PIN = new Set([0, 3]);

export const REHEARSAL_PIN = "1234";

export function previewProfiles(count: string | null): Profile[] {
  return NAMES.slice(0, Math.max(0, Number(count) || 0)).map((name, index) => ({
    id: `p${index + 1}`,
    name,
    hasPin: WITH_PIN.has(index),
    canManageAddons: index !== 2,
  }));
}

/** Why the rehearsal's Host would refuse a choice, or null to let it in. */
export function previewRefusal(
  profiles: readonly Profile[],
  id: string,
  pin: string | undefined,
): ActionError | null {
  const chosen = profiles.find((profile) => profile.id === id);
  if (!chosen) {
    return { kind: "unknown_profile" };
  }
  if (!chosen.hasPin) {
    return null;
  }
  if (!pin) {
    return { kind: "pin_needed" };
  }
  return pin === REHEARSAL_PIN ? null : { kind: "pin_not_accepted" };
}
