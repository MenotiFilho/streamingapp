import { useEffect, useRef, useState } from "react";

import {
  addonSyncView,
  arrival,
  type Again,
  type Answered,
  type HeldPreview,
} from "../addonSync";
import type { ActionOutcome } from "../answers";
import { explain, type ActionError } from "../errors";
import type { Action, Snapshot } from "../wire";

export type AddonSyncOptions = {
  ask: (action: Action) => Promise<ActionOutcome>;
  snapshot: Snapshot | null;
  /** This is the Addons page: the Host is told it was opened. */
  visit?: boolean;
};

/** The Addon sync section of one screen, in either client. */
export function useAddonSync({ ask, snapshot, visit = false }: AddonSyncOptions) {
  // What was drawn, and what was asked, is held with the profile it was for.
  const [confirming, setConfirming] = useState<{ profile: string | null } | null>(null);
  const [asking, setAsking] = useState(false);
  const [preview, setPreview] = useState<(HeldPreview & { profile: string | null }) | null>(null);
  const [chosen, setChosen] = useState<(Answered & { profile: string | null }) | null>(null);
  const [again, setAgain] = useState<Again | null>(null);
  const [error, setError] = useState<ActionError | null>(null);
  const busy = useRef(false);
  const revision = snapshot?.revision ?? 0;
  const signedIn = snapshot?.protection.stremioHeld ?? false;
  const on = snapshot?.addonSync.on ?? false;
  const choiceOwed = snapshot?.addonSync.choiceOwed ?? false;
  const running = snapshot?.addonSync.running ?? false;
  const open = snapshot?.openProfile ?? null;

  const send = async (action: Action) => {
    setError(null);
    const outcome = await ask(action);
    if (outcome.error) {
      setError(outcome.error);
    }
    return outcome;
  };

  /** Turn it on, or ask again what the first sync would move. */
  const look = async (profile: string | null = open) => {
    if (busy.current) {
      return;
    }
    busy.current = true;
    setAsking(true);
    const from = revision;
    const { response } = await send({ type: "set_addon_sync", enabled: true, profile });
    busy.current = false;
    setAsking(false);
    const answer = response?.answer;
    setPreview(
      answer && "addon_sync_preview" in answer
        ? {
            preview: answer.addon_sync_preview,
            from,
            at: response.snapshots.at(-1)?.revision ?? from,
            profile,
          }
        : null,
    );
  };

  const choose = async (choice: "join" | "use_account") => {
    if (!preview) {
      return;
    }
    const shown = preview.preview.onlyHere.map((addon) => addon.id);
    const from = revision;
    const { profile } = preview;
    setPreview(null);
    setAgain(null);
    setChosen({ from, at: Infinity, profile });
    const { response } = await send({ type: "choose_addon_sync", choice, shown, profile });
    const at = response?.snapshots.at(-1)?.revision;
    setChosen(at === undefined ? null : { from, at, profile });
  };

  const toggle = () => {
    if (busy.current) {
      return;
    }
    if (!on) {
      setConfirming((held) => (held ? null : { profile: open }));
      return;
    }
    setPreview(null);
    setChosen(null);
    setAgain(null);
    void send({ type: "set_addon_sync", enabled: false, profile: open });
  };

  const turnOn = () => {
    const drawn = confirming ? confirming.profile : open;
    setConfirming(null);
    return look(drawn);
  };

  // The Host is done with a choice: where it still owes one, ask again.
  useEffect(() => {
    if (!chosen || running) {
      return;
    }
    const answer = arrival(revision, chosen);
    if (answer === "due") {
      return;
    }
    setChosen(null);
    if (answer === "arrived" && chosen.profile === open && signedIn && on && choiceOwed) {
      setAgain({ failure: snapshot?.addonSync.failure ?? null });
      void look();
    }
  }, [chosen, revision, running, signedIn, on, choiceOwed, open]);

  // What was answered under another account or permission is not kept.
  useEffect(() => {
    if (!preview) {
      return;
    }
    const answer = arrival(revision, preview);
    const stale = answer === "arrived" && (!(on && choiceOwed) || preview.profile !== open);
    if (!signedIn || answer === "dropped" || stale) {
      setPreview(null);
      setAgain(null);
    }
  }, [preview, revision, signedIn, on, choiceOwed, open]);

  useEffect(() => {
    if (on || !signedIn) {
      setConfirming(null);
    }
  }, [on, signedIn]);

  const visited = useRef(false);
  useEffect(() => {
    if (!visit || !snapshot || visited.current) {
      return;
    }
    visited.current = true;
    if (signedIn && on) {
      void ask({ type: "addons_opened" });
    }
  }, [visit, snapshot, signedIn, on, ask]);

  return {
    view: addonSyncView({ snapshot, confirming: confirming !== null, asking, preview, chosen, again }),
    on,
    notices: signedIn && on ? (snapshot?.addonSync.notices ?? []) : [],
    // The profile moved under the question: the screen that asked is gone.
    error: error && error.kind !== "profile_changed" ? refusalText(error) : null,
    toggle,
    turnOn,
    cancel: () => setConfirming(null),
    look,
    choose,
    dismiss: () => {
      setPreview(null);
      setAgain(null);
    },
    syncNow: () => {
      if (!running) {
        void send({ type: "sync_addons" });
      }
    },
  };
}

export type AddonSyncControls = ReturnType<typeof useAddonSync>;

/** A sync refusal is the Host's own sentence; `explain` words it as a sign-in. */
function refusalText(error: ActionError): string {
  return error.kind === "sync" && error.detail ? error.detail : explain(error);
}
