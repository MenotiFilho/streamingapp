import { stremioSignIn } from "../core/accountLibrary";
import type { LanguageKind } from "../core/languageList";
import { PREFERENCE_SUB_LEVELS, type PreferenceSubLevelId } from "../core/marqueeSettings";
import type { NewLevel } from "../core/navigation";
import {
  CREDENTIALS_CATEGORY,
  SETTINGS_CATEGORIES,
  settingsLevelId,
  settingsLevelName,
  type SettingsCategory,
  type SettingsCategoryId,
} from "../core/settingsRegister";
import {
  TMDB_GATE_SAVE,
  TMDB_KEY_FIELD_LABEL,
  TMDB_KEY_FIELD_PLACEHOLDER,
  tmdbKeyRequest,
} from "../core/tmdbGate";
import { revokeConsequence } from "../core/marqueeSettings";
import type { Action, DeviceSummary } from "../core/wire";
import type { RemotePayload } from "./levels";

/**
 * The Settings screen's own decisions and words (#211, ADR-0035 §1).
 *
 * The register's four categories, their level ids and names, the protection
 * ledger and the About copy are the core's `settingsRegister`; the lists a
 * preference is chosen from are the core's JSON. What lives here is only what
 * this client decides: which level a press pushes, what each form sends, the
 * confirmations a destructive press raises, and the words the leaves print.
 */

/**
 * The four categories are the Host's, in the record's order; this names one.
 *
 * The id is the register's own closed union and every Settings level is pushed
 * by `settingsLevel` below, so the lookup always hits; the fallback is what
 * keeps the function total for the type checker without a thrown render.
 */
export function settingsCategoryOf(id: SettingsCategoryId): SettingsCategory {
  return (
    SETTINGS_CATEGORIES.find((category) => category.id === id) ??
    CREDENTIALS_CATEGORY
  );
}

/**
 * The level a press on one category pushes. The id and the name are the
 * register's, so Back returns to the row that opened it and a second client
 * names the leaf the same way.
 */
export function settingsLevel(
  category: SettingsCategory,
): NewLevel<RemotePayload> {
  return {
    id: settingsLevelId(category),
    name: settingsLevelName(category),
    kind: "overlay",
    payload: { kind: "settings", category: category.id },
  };
}

/** Before the first Snapshot there is nothing honest to draw but the wait. */
export const SETTINGS_WAITING = "Waiting for the Host…";

/* ---------------------------------------------------------------- Credentials */

/** The one field the TMDB key is pasted into. */
export const TMDB_FIELD_LABEL = TMDB_KEY_FIELD_LABEL;
export const TMDB_FIELD_PLACEHOLDER = TMDB_KEY_FIELD_PLACEHOLDER;
export const TMDB_SAVE = TMDB_GATE_SAVE;

/** The Stremio account's two fields and its two controls. */
export const STREMIO_EMAIL_LABEL = "Stremio email";
export const STREMIO_EMAIL_PLACEHOLDER = "you@example.com";
export const STREMIO_PASSWORD_LABEL = "Stremio password";
export const STREMIO_PASSWORD_PLACEHOLDER = "the password Stremio knows";
export const STREMIO_SIGN_IN = "Sign in";
export const STREMIO_SIGN_OUT = "Sign out";

export { tmdbKeyRequest };

/** The Action a Sign in press asks for, or null where the pair is not one yet. */
export function signInRequest(email: string, password: string): Action | null {
  if (email.trim() === "" || password === "") {
    return null;
  }
  return stremioSignIn(email, password);
}

/** The question a Sign out press pushes, in the window's own words. */
export function signOutLevel(): NewLevel<RemotePayload> {
  return confirmLevel({
    id: "confirm-sign-out-stremio",
    title: "Sign out of Stremio?",
    body: "The Host stops syncing Watch progress with this account. Progress already merged stays recorded.",
    confirmLabel: STREMIO_SIGN_OUT,
    action: { type: "sign_out_stremio" },
  });
}

/* ---------------------------------------------------------------- Preferences */

/** The section labels the Preferences leaf prints, in reading order. */
export const SUBTITLE_COLOUR_HEAD = "Subtitle colour";
export const SUBTITLE_SIZE_HEAD = "Subtitle size";
export const STREAM_BUFFER_HEAD = "Stream buffer";
export const STREAM_BUFFER_SECONDS_HEAD = "Look-ahead";
export const STREAM_BUFFER_MEGABYTES_HEAD = "Memory ceiling";
export const UP_NEXT_HEAD = "Up next";
export const FEATURED_CATALOG_HEAD = "Featured catalog";
export const FEATURED_NONE = "No featured catalog";

/** What each language group is called: the Host's own two lists (ADR-0041). */
export const LANGUAGE_GROUP_HEADS: Record<LanguageKind, string> = {
  subtitle: "Subtitle languages",
  audio: "Audio languages",
};

/**
 * The preference sub-level a row in Preferences pushes.
 */
export function preferenceSubLevel(
  subLevel: PreferenceSubLevelId,
): NewLevel<RemotePayload> {
  const meta = PREFERENCE_SUB_LEVELS[subLevel];
  return {
    id: meta.levelId,
    name: meta.title,
    kind: "overlay",
    payload: { kind: "settings-pref", subLevel },
  };
}

/* ------------------------------------------------------------- Remote devices */

export const ADDRESS_LABEL = "Address";
export const PAIRING_CODE_LABEL = "Pairing code · single use";
export const ADDRESS_ABSENT = "This Host is not serving the network.";
export const NO_DEVICES = "No device is paired yet.";
export const REVOKE = "Revoke";

/** The question a Revoke press pushes; the token leaves only on the answer. */
export function revokeLevel(
  device: DeviceSummary,
  now: number,
): NewLevel<RemotePayload> {
  return confirmLevel({
    id: `confirm-revoke-${device.id}`,
    title: `Revoke ${device.name}?`,
    body: revokeConsequence(device, now),
    confirmLabel: REVOKE,
    action: { type: "revoke_device", id: device.id },
  });
}

/** A paired-at stamp as a ledger would print it. */
export function pairedAt(milliseconds: number): string {
  return new Intl.DateTimeFormat("en-GB", {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(new Date(milliseconds));
}

/* ------------------------------------------------------------- About/Credits */

/** The term the version row is printed against. */
export const VERSION_TERM = "streamingapp";

/** The mark's own name, read as the image's alternative text. */
export const TMDB_MARK = "TMDB";

/* -------------------------------------------------------------------- shared */

/**
 * One destructive question, as a level: its words, its confirming label and the
 * one Action the confirming answer takes. Data and never a closure, so the
 * level stack stays the core's (B5's `RemoteConfirm`).
 */
function confirmLevel({
  id,
  title,
  body,
  confirmLabel,
  action,
}: {
  id: string;
  title: string;
  body: string;
  confirmLabel: string;
  action: Action;
}): NewLevel<RemotePayload> {
  return {
    id,
    name: title,
    kind: "overlay",
    payload: {
      kind: "confirm",
      confirm: { id, title, body, confirmLabel, action },
    },
  };
}
