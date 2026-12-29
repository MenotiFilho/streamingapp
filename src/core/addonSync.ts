/**
 * Keeping the Addons in step with the Stremio account, as both clients read it
 * (ADR-0060). Names only: no Addon address reaches a client, and none is drawn.
 */

import { mayManageAddons } from "./profileGate";
import type { AddonNoticeReason, AddonSyncPreview, Snapshot } from "./wire";

/**
 * Something this client asked, between the revision it was asked over and the
 * one its answer came with: the Snapshots may trail the answer.
 */
export type Answered = { from: number; at: number };

export type HeldPreview = Answered & { preview: AddonSyncPreview };

/** A choice not carried out: the lists moved, or the account was not written. */
export type Again = { failure: string | null };

export type AddonSyncView =
  | { kind: "waiting" }
  | { kind: "signedOut" }
  | { kind: "off"; confirming: boolean }
  | { kind: "turningOn" }
  /** A choice is owed and this client has no preview in hand. */
  | { kind: "owed"; failure: string | null; again: boolean }
  | { kind: "choosing"; preview: AddonSyncPreview; failure: string | null; again: boolean }
  | { kind: "syncing" }
  | { kind: "inStep"; lastSynced: number | null }
  | { kind: "failed"; failure: string };

export type AddonSyncInput = {
  snapshot: Snapshot | null;
  /** The switch was pressed and the permission is not given yet. */
  confirming: boolean;
  /** `set_addon_sync` true is being answered. */
  asking: boolean;
  preview: HeldPreview | null;
  chosen: Answered | null;
  again: Again | null;
};

/** `dropped`: the Host restarted and counts from the start again. */
export function arrival(revision: number, { from, at }: Answered): "due" | "arrived" | "dropped" {
  if (revision >= at) {
    return "arrived";
  }
  return revision >= from ? "due" : "dropped";
}

export function addonSyncView(input: AddonSyncInput): AddonSyncView {
  const { snapshot, confirming, asking, preview, chosen, again } = input;
  if (!snapshot) {
    return { kind: "waiting" };
  }
  if (!snapshot.protection.stremioHeld) {
    return { kind: "signedOut" };
  }
  if (asking) {
    return { kind: "turningOn" };
  }
  const { on, choiceOwed, running, failure, lastSynced } = snapshot.addonSync;
  const answer = chosen ? arrival(snapshot.revision, chosen) : "dropped";
  if (answer === "due") {
    return { kind: "syncing" };
  }
  const held = preview ? arrival(snapshot.revision, preview) : "dropped";
  if (held === "due") {
    return { kind: "turningOn" };
  }
  if (!on) {
    return { kind: "off", confirming };
  }
  if (running) {
    return { kind: "syncing" };
  }
  if (choiceOwed) {
    const said = { failure: failure ?? again?.failure ?? null, again: again !== null };
    return preview && held === "arrived"
      ? { kind: "choosing", preview: preview.preview, ...said }
      : { kind: "owed", ...said };
  }
  return failure ? { kind: "failed", failure } : { kind: "inStep", lastSynced };
}

export const ADDON_SYNC_TITLE = "Keep Addons in step with Stremio";

/** Said before the permission is given (ADR-0060 §1). */
export const ADDON_SYNC_WARNING =
  "Turning this on sends the addresses of your Addons to your Stremio account. " +
  "An address can carry a personal key, and every device signed in to that account receives them.";

export const ADDON_SYNC_RULES =
  "Adding or removing an Addon here does the same in the account, and the other way round. " +
  "If the order changed on both sides, the account's order is kept. " +
  "Turning an Addon off is for this Host only: it stays in the account.";

export const ADDON_SYNC_SIGNED_OUT =
  "Sign in to Stremio to keep your Addons the same on your devices.";

/** For a Host with no Addons: the account's are taken with nothing to choose. */
export const ADDON_SYNC_EMPTY_HOST =
  "This Host has no Addons yet. Turning this on brings in the ones in your account.";

export const ADDON_SYNC_LABELS = {
  confirm: "Send addresses and turn on",
  cancel: "Cancel",
  look: "Show the choice",
  join: "Join both",
  later: "Not now",
  turnOff: "Turn off",
  syncNow: "Sync now",
} as const;

/** Under a disabled Addon while the list is kept in step. */
export const ADDON_OFF_HERE = "Off on this Host only. It stays in your Stremio account.";

/** Added to the Remove question while a removal follows to the account. */
export const ADDON_REMOVED_THERE = "It is also removed from your Stremio account.";

/** Whether what is changed here is carried to the account. */
export function keptInStep(snapshot: Snapshot | null): boolean {
  return Boolean(
    snapshot?.protection.stremioHeld && snapshot.addonSync.on && !snapshot.addonSync.choiceOwed,
  );
}

function failureLines(failure: string | null, again: boolean): string[] {
  const moved = again ? ["The choice was not carried out. Look at it again."] : [];
  return failure ? [...moved, failure] : moved;
}

/** The lines the section says in each state, in reading order. */
export function addonSyncText(view: AddonSyncView, now: number): string[] {
  switch (view.kind) {
    case "waiting":
      return ["Waiting for the Host…"];
    case "signedOut":
      return [ADDON_SYNC_SIGNED_OUT];
    case "off":
      return [ADDON_SYNC_WARNING];
    case "turningOn":
      return ["Reading your Stremio account…"];
    case "owed":
      return [
        ...failureLines(view.failure, view.again),
        "Nothing has moved. Choose how to bring the two lists together first.",
      ];
    case "choosing":
      return [
        ...failureLines(view.failure, view.again),
        "Nothing has moved yet.",
        "Join both keeps everything on both sides. Use the account's takes the account's list: " +
          "what is only on this Host is removed and not sent.",
      ];
    case "syncing":
      return ["Syncing with your Stremio account…", ADDON_SYNC_RULES];
    case "inStep":
      return [lastSyncedText(view.lastSynced, now), ADDON_SYNC_RULES];
    case "failed":
      return ["The last sync did not finish.", view.failure, ADDON_SYNC_RULES];
  }
}

export function lastSyncedText(lastSynced: number | null, now: number): string {
  if (lastSynced === null) {
    return "Not synced since the app started.";
  }
  const minutes = Math.floor((now - lastSynced) / 60_000);
  if (minutes < 1) {
    return "Last synced just now.";
  }
  const [count, unit] =
    minutes < 60
      ? [minutes, "minute"]
      : minutes < 24 * 60
        ? [Math.floor(minutes / 60), "hour"]
        : [Math.floor(minutes / (24 * 60)), "day"];
  return `Last synced ${count} ${unit}${count === 1 ? "" : "s"} ago.`;
}

const NOTICES: Record<AddonNoticeReason, string> = {
  this_machine_only:
    "Your account has it at an address that only works on the machine it runs on, so it was not added here. It stays in the account.",
  not_sent:
    "Its address here only works on this machine, so it was not sent to your account.",
  unusable_address:
    "Your account has it at an address this app cannot use, so it was not added here. It stays in the account.",
  no_usable_id:
    "Its entry in your account does not say which Addon it is, so it was not added here. It stays in the account.",
  repeated_id: "Your account has it twice. The first is used here, and both stay in the account.",
  protected: "Stremio does not let it be removed, so it is turned off here and kept in the account.",
  read_only:
    "This profile may not change the account's Addons, so what was changed here was not sent.",
  not_fetched: "It did not answer, so it was left as it was. It is tried again at the next sync.",
};

export const NOTICE_REASONS = Object.keys(NOTICES) as AddonNoticeReason[];

export function noticeText(reason: AddonNoticeReason): string {
  return NOTICES[reason];
}

export const NOTICES_HEADING = "Worth knowing";

export function noticeName(name: string): string {
  return name || "An Addon with no name";
}

/** The three lists of the first-sync choice, by name. */
export function choiceLists(
  preview: AddonSyncPreview,
): { id: string; title: string; names: string[] }[] {
  const list = (id: string, title: string, addons: { name: string }[]) => ({
    id,
    title: `${title} (${addons.length})`,
    names: addons.map((addon) => noticeName(addon.name)),
  });
  return [
    list("in", "Comes in from your account", preview.comingIn),
    list("out", "Goes to your account, if you join", preview.goingOut),
    list("removed", "Removed from this Host, if you use the account's", preview.onlyHere),
  ];
}

export function choiceAnswers(preview: AddonSyncPreview): { join: string; useAccount: string } {
  const removed = preview.onlyHere.length;
  return {
    join: ADDON_SYNC_LABELS.join,
    useAccount: `Use the account's (removes ${removed === 0 ? "none" : removed})`,
  };
}

/** Whether a sign-in offers it where it happened: a Host with nothing of its own. */
export function offeredAfterSignIn(snapshot: Snapshot | null): boolean {
  return Boolean(
    snapshot?.protection.stremioHeld &&
      !snapshot.addonSync.on &&
      snapshot.addons.length === 0 &&
      mayManageAddons(snapshot),
  );
}

/** The row focus goes to when the list changes under it: its own, or the one in its place. */
export function rowAfterChange(
  before: readonly string[],
  after: readonly string[],
  focused: string,
): string | null {
  if (after.includes(focused)) {
    return focused;
  }
  const place = Math.max(0, before.indexOf(focused));
  return after[Math.min(place, after.length - 1)] ?? null;
}
