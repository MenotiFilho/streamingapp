/**
 * Signing in to Stremio by code, as a client sees it (ADR-0059).
 *
 * The Host says when the code was approved (`stremioHeld`) and never that it
 * was not, so the client counts the wait down itself, by the clock rather than
 * by ticks: a phone suspends the tab while its owner is on Stremio's page.
 */

import type { ActionOutcome } from "./answers";
import { explain, type ActionError } from "./errors";

/** `since` is the Snapshot revision the code was answered at. */
export type CodeSignIn =
  | { kind: "idle" }
  | { kind: "asking" }
  | { kind: "waiting"; code: string; link: string | null; endsAt: number; since: number }
  | { kind: "ended"; since: number }
  | { kind: "noCode" }
  | { kind: "failed"; error: ActionError }
  | { kind: "signedIn" };

export const IDLE: CodeSignIn = { kind: "idle" };

export const CODE_INTRO =
  "Approve a code on Stremio's page, on your phone. No password is typed here.";
export const CODE_ASKING = "Getting a code…";
export const CODE_NO_LINK = "Stremio sent no page to open. Try again.";
export const USE_PASSWORD = "Use email and password";
export const OPEN_STREMIO = "Open Stremio's page";

/** Where the page can be opened from, as each client's screen has it. */
export function codeHint(client: "window" | "remote"): string {
  return client === "window"
    ? "On the phone, scan or open"
    : "Open it here with the button below, or scan from another device";
}

/** The link, only where it may be drawn as a link or a QR code. */
export function openableLink(link: string): string | null {
  try {
    return new URL(link).protocol === "https:" ? link : null;
  } catch {
    return null;
  }
}

export function answeredStart(outcome: ActionOutcome, now: number, revision: number): CodeSignIn {
  if (outcome.interrupted) {
    return IDLE;
  }
  if (outcome.error) {
    return { kind: "failed", error: outcome.error };
  }
  const answer = outcome.response?.answer;
  if (!answer || !("stremio_code" in answer)) {
    return { kind: "noCode" };
  }
  const { code, link, waitSeconds } = answer.stremio_code;
  return {
    kind: "waiting",
    code,
    link: openableLink(link),
    endsAt: now + waitSeconds * 1_000,
    since: revision,
  };
}

/** The state at `now`: a wait past its time gives the code up. */
export function atTime(state: CodeSignIn, now: number): CodeSignIn {
  return state.kind === "waiting" && now >= state.endsAt
    ? { kind: "ended", since: state.since }
    : state;
}

export function secondsLeft(state: CodeSignIn, now: number): number {
  return state.kind === "waiting" ? Math.max(0, Math.ceil((state.endsAt - now) / 1_000)) : 0;
}

export function timeLeft(seconds: number): string {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/** Whether leaving now has a wait to cancel. */
export function holdsWait(state: CodeSignIn): boolean {
  return state.kind === "asking" || state.kind === "waiting";
}

/**
 * Whether a Snapshot may be telling of an approval. Where the session expired,
 * `stremioHeld` was already true, so only asking the account again tells.
 */
export function mayHaveSignedIn(state: CodeSignIn, revision: number): boolean {
  return (state.kind === "waiting" || state.kind === "ended") && revision !== state.since;
}

/** The code panel's one button: what it says and what it does. */
export function codeControl(state: CodeSignIn): { label: string; press: "start" | "cancel" } {
  switch (state.kind) {
    case "asking":
      return { label: "Cancel", press: "cancel" };
    case "waiting":
      return state.link === null
        ? { label: "Try again", press: "start" }
        : { label: "Cancel", press: "cancel" };
    case "ended":
      return { label: "Get a new code", press: "start" };
    case "noCode":
    case "failed":
      return { label: "Try again", press: "start" };
    case "idle":
    case "signedIn":
      return { label: "Sign in with a code", press: "start" };
  }
}

/** What a change of state says, once; the countdown is not part of it. */
export function announcement(state: CodeSignIn): string {
  switch (state.kind) {
    case "idle":
      return "";
    case "asking":
      return CODE_ASKING;
    case "waiting":
      return state.link === null ? CODE_NO_LINK : "Your code is ready.";
    case "ended":
      return "The time for that code is over. Get a new one to sign in.";
    case "noCode":
      return "No code this time. Try again.";
    case "failed":
      return explain(state.error);
    case "signedIn":
      return "Signed in to Stremio.";
  }
}
