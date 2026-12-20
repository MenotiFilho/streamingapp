import type { Action, Snapshot } from "./wire";

/**
 * Whether a client waits, asks for a TMDB key, or opens onto its destinations
 * (ADR-0020's amendment, 2026-12-20).
 *
 * A missing Snapshot stays `waiting` so the gate never flashes before the Host
 * has answered its first read. Once a Snapshot is in, `tmdbHeld: false` gates
 * the client until a key is saved.
 */
export type TmdbGateState = "waiting" | "gate" | "ready";

export function tmdbGate(
  snapshot: Pick<Snapshot, "protection"> | null,
): TmdbGateState {
  if (snapshot === null) {
    return "waiting";
  }
  return snapshot.protection.tmdbHeld ? "ready" : "gate";
}

/** Where an owner creates a free TMDB API key or read-access token. */
export const TMDB_KEY_SETTINGS_URL = "https://www.themoviedb.org/settings/api";

/** Shared copy for the start-up TMDB key gate on the window and the Remote. */
export const TMDB_GATE_TITLE = "Add your TMDB key";
export const TMDB_GATE_WHY =
  "streamingapp needs a free TMDB API key or read-access token for artwork, metadata, Discover, and Search.";
export const TMDB_GATE_WHERE = "Create one in your TMDB account settings:";
export const TMDB_GATE_EMPTY = "Enter a TMDB key first.";
export const TMDB_GATE_SAVE = "Save key";
export const TMDB_GATE_SAVING = "Checking key…";

/** Shared field and Settings copy for saving or replacing a TMDB key. */
export const TMDB_KEY_FIELD_LABEL = "TMDB API key or read-access token";
export const TMDB_KEY_FIELD_PLACEHOLDER = "the key TMDB gave you";
export const TMDB_REPLACE_KEY = "Replace key";

/**
 * The Action a Save or Replace press asks for, or null where there is nothing
 * to ask: an empty or whitespace field is not a key, and the Host is never sent
 * a guess.
 */
export function tmdbKeyRequest(draft: string): Action | null {
  const key = draft.trim();
  return key === "" ? null : { type: "set_tmdb_key", key };
}

/** The Settings submit label: Replace once a key is held, Save otherwise. */
export function tmdbSubmitLabel(held: boolean, saving: boolean): string {
  if (saving) {
    return TMDB_GATE_SAVING;
  }
  return held ? TMDB_REPLACE_KEY : TMDB_GATE_SAVE;
}
