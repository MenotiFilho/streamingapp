/**
 * Who is watching (ADR-0063), as a client decides it from a Snapshot.
 */

import { explain, type ActionError } from "./errors";
import type { Profile, Snapshot } from "./wire";

/** An older Host sends none. */
const listed = (snapshot: Snapshot): Profile[] => snapshot.profiles ?? [];

const nobodyOpen = (snapshot: Snapshot) =>
  (snapshot.openProfile ?? null) === null && listed(snapshot).length >= 2;

/**
 * Whether to ask who is watching before drawing anyone's data. Signed out, the
 * Host refuses every choice, so there is nothing to ask.
 */
export function profileGate(snapshot: Snapshot | null): boolean {
  return snapshot !== null && snapshot.protection.stremioHeld && nobodyOpen(snapshot);
}

/** Whether there is another profile to change to. */
export function switchable(snapshot: Snapshot | null): boolean {
  return (
    snapshot !== null &&
    snapshot.protection.stremioHeld &&
    (snapshot.openProfile ?? null) !== null &&
    listed(snapshot).length >= 2
  );
}

/**
 * Whether what a client holds belongs to somebody else now. A Host's local place
 * given to its first account keeps its data, so that is no change.
 */
export function personChanged(before: Snapshot, after: Snapshot): boolean {
  if (nobodyOpen(after) && !nobodyOpen(before)) {
    return true;
  }
  const had = before.openProfile ?? null;
  return had !== (after.openProfile ?? null) && (had !== null || nobodyOpen(before));
}

/** What the Host refuses a switch during (ADR-0063 §2). */
export function playingNow(playback: Snapshot["playback"] | undefined): boolean {
  if (!playback) {
    return false;
  }
  return (
    playback.autoplay !== null ||
    playback.state === "opening" ||
    playback.state === "playing" ||
    playback.state === "paused"
  );
}

export function mayManageAddons(snapshot: Snapshot | null): boolean {
  if (!snapshot) {
    return true;
  }
  const open = listed(snapshot).find((profile) => profile.id === snapshot.openProfile);
  return open?.canManageAddons !== false;
}

/** Said on the Addons page of a profile that may not manage them. */
export const ADDONS_RESTRICTED =
  "The account does not let this profile add, remove or reorder Addons.";

/** Stremio names only the main profile "Master Profile", which the Host sends as none. */
export function profileLabel(profile: Profile): string {
  return profile.name.trim() || "Main profile";
}

export function entryIndex(profiles: readonly Profile[], open: string | null): number {
  return Math.max(
    0,
    profiles.findIndex((profile) => profile.id === open),
  );
}

/** Another client's choice, or a try already on its way: nothing to tell. */
const UNSAID: readonly ActionError["kind"][] = ["profile_changed", "profile_check_running"];

/** What is said of a refused choice. */
export function choiceRefusal(error: ActionError | null): string | null {
  return error && !UNSAID.includes(error.kind) ? explain(error) : null;
}
