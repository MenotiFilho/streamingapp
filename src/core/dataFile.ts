/**
 * The window's words and decisions for the Data file (ADR-0055). The Host's
 * shell reads and writes it; nothing here reaches the Remote.
 */

import { SETTINGS_CATEGORIES, type SettingsCategoryId } from "./settingsRegister";

export type WindowSettingsCategoryId = SettingsCategoryId | "your-data";

/** The window's Settings sections: the shared ones, and Your data before About. */
export const WINDOW_SETTINGS_CATEGORIES: readonly {
  id: WindowSettingsCategoryId;
  title: string;
}[] = [
  ...SETTINGS_CATEGORIES.slice(0, -1),
  { id: "your-data", title: "Your data" },
  ...SETTINGS_CATEGORIES.slice(-1),
];

/** The sections of a window that has, or has not, file dialogs for Your data. */
export function windowSettingsCategories(dataFiles: boolean) {
  return dataFiles
    ? WINDOW_SETTINGS_CATEGORIES
    : WINDOW_SETTINGS_CATEGORIES.filter((category) => category.id !== "your-data");
}

/** What a Data file says it carries, as the shell tells it before writing anything. */
export type DataSummary = {
  format: number;
  appVersion: string;
  /** Milliseconds since the Unix epoch. */
  exportedAt: number;
  addons: number;
  videos: number;
  tmdbKey: boolean;
  stremioSignIn: boolean;
  /**
   * The names of the profiles it holds, an unnamed main's empty; absent for a
   * file that names none and goes into the profile in use.
   */
  profiles?: string[] | null;
  /** The copy kept before an import: it puts Watch progress back as it was. */
  copy?: boolean;
};

/** A PIN an export has to be given, or leave that profile out. */
export type PinQuestion = { id: string; name: string; main: boolean };

/** What a written Data file does not hold. */
export type ExportReport = {
  /** The names of the profiles left out, an unnamed main's empty. */
  leftOut: string[];
  signInLeftOut: boolean;
  /** Profiles with data here that the account does not list. */
  elsewhere: number;
};

/** What became of an imported file. */
export type Imported = {
  /** Where the copy of the state before it is. */
  previous: string;
  /** The profiles of the file that nobody reaches until their account signs in. */
  hidden: number;
  /** The file's data sits where no account reaches it. */
  apart: boolean;
};

/** Why a Data file was not written or not taken (`DataFileError` in the Host). */
export type DataFileError =
  | { kind: "too_large"; limit: number }
  | { kind: "not_ours" }
  | { kind: "newer_format"; format: number; supported: number }
  | { kind: "invalid"; field: string }
  | { kind: "playing" }
  | { kind: "no_profile_open" }
  | { kind: "unreadable"; detail: string }
  | { kind: "unwritable"; detail: string }
  | { kind: "copy"; detail: string }
  | { kind: "secret"; credential: string }
  | { kind: "store"; detail: string }
  | { kind: "credential_not_restored"; credential: string }
  | { kind: "pin_not_accepted" }
  | { kind: "needs_internet" }
  | { kind: "list_unread" }
  | { kind: "sign_in_again" }
  | { kind: "account_changed" }
  | { kind: "check_running" }
  /** Not one of the Host's refusals: the command itself failed. */
  | { kind: "unknown"; detail: string };

const KINDS: readonly string[] = [
  "too_large",
  "not_ours",
  "newer_format",
  "invalid",
  "playing",
  "no_profile_open",
  "unreadable",
  "unwritable",
  "copy",
  "secret",
  "store",
  "credential_not_restored",
  "pin_not_accepted",
  "needs_internet",
  "list_unread",
  "sign_in_again",
  "account_changed",
  "check_running",
] satisfies DataFileError["kind"][];

export function asDataFileError(caught: unknown): DataFileError {
  if (typeof caught === "object" && caught !== null && "kind" in caught) {
    const { kind } = caught;
    if (typeof kind === "string" && KINDS.includes(kind)) {
      return caught as DataFileError;
    }
  }
  return { kind: "unknown", detail: String(caught) };
}

/** The Host names the Stremio credential by what it is; the window says what the person did. */
function credentialWords(credential: string): string {
  return credential === "Stremio auth key" ? "Stremio sign-in" : credential;
}

/** A refusal in words: what happened, whether anything changed, what to do. */
export function explainDataFile(
  error: DataFileError,
  doing: "export" | "import" = "import",
): string {
  const unchanged = "Nothing was changed.";
  switch (error.kind) {
    case "too_large": {
      const limit = `${Math.round(error.limit / (1024 * 1024))} MB`;
      return doing === "export"
        ? `There is more to export than one Data file can hold (${limit}). ${unchanged} Remove Addons you no longer use, then export again.`
        : `That file is larger than ${limit}, the most a Data file can be. ${unchanged} Choose a file that Export saved.`;
    }
    case "not_ours":
      return `That is not a Data file. ${unchanged} Choose a file that Export saved.`;
    case "newer_format":
      return `A newer streamingapp saved that file. ${unchanged} Update this one, then import it again.`;
    case "invalid":
      return `Part of that file cannot be used (${error.field}). ${unchanged} Export a new file and import that one.`;
    case "playing":
      return `Nothing is imported while something plays. ${unchanged} Stop playback, then import.`;
    case "no_profile_open":
      return `Nobody is chosen. ${unchanged} Choose who is watching, then ${doing} again.`;
    case "unreadable":
      return `The file could not be read (${error.detail}). ${unchanged} Check that it is still there, then choose it again.`;
    case "unwritable":
      return `The file could not be saved (${error.detail}). ${unchanged} Export again to another folder.`;
    case "copy":
      return `The copy of what is here now could not be saved (${error.detail}). ${unchanged} Free some disk space, then import again.`;
    case "secret": {
      const what = credentialWords(error.credential);
      return doing === "export"
        ? `The ${what} could not be read. ${unchanged} Unlock the system keyring, or export with the switch off.`
        : `The ${what} could not be read or kept. ${unchanged} Unlock the system keyring, then import again.`;
    }
    case "store":
      return `The Host could not use its data (${error.detail}). ${unchanged} Try again.`;
    case "credential_not_restored":
      return `The import failed. Something did change: the ${credentialWords(error.credential)} could not be put back, so it may now be the one from the file. Everything else is as it was. Import again, or set it again under Credentials in Settings.`;
    case "pin_not_accepted":
      return "PIN not accepted.";
    case "list_unread":
      return "Stremio's profile list could not be read, and this device may hold more than one profile's data. Nothing was saved. Try again later, or export with the switch off.";
    case "needs_internet":
      return "Stremio could not be reached, and the Stremio sign-in is not exported without it. Nothing was saved. Try again, or export with the switch off.";
    case "sign_in_again":
      return "Stremio asks you to sign in again. Nothing was saved. Sign in, or export with the switch off.";
    case "account_changed":
      return "The account changed during the export. Nothing was saved. Export again.";
    case "check_running":
      return "A PIN is still being checked. Try again in a moment.";
    case "unknown":
      return `That did not finish (${error.detail}). Try again.`;
  }
}

export const DATA_EXPORT_ABOUT =
  "Save your preferences, Addons, Watch progress and Title links to a file, to import here or on another machine. Paired devices, cached Titles and logs are left out.";
export const DATA_EXPORT_PRIVATE =
  "The file holds your Addons' addresses, which can carry access to paid services. Keep it private.";
export const DATA_CREDENTIALS_SWITCH = "Add the TMDB key and Stremio sign-in";
export const DATA_EXPORT = "Export";
export const DATA_EXPORTED = "Exported. Keep that file private.";
export const DATA_EXPORT_PROFILES =
  "With the Stremio sign-in, every profile goes, each PIN asked. Without it, only the one in use.";
export const DATA_PIN_SKIP = "Leave it out";
export const DATA_IMPORT_ABOUT =
  "Bring a Data file back. You see what it holds before anything changes.";
export const DATA_IMPORT = "Import";
export const DATA_IMPORT_QUESTION = "Import this file?";
export const DATA_GATE_IMPORT = "Import a Data file";

const counted = (count: number, noun: string) => `${count} ${noun}${count === 1 ? "" : "s"}`;

function listed(items: string[]): string {
  return items.length < 2
    ? items.join("")
    : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
}

const named = (name: string) => name.trim() || "Main profile";

export function pinTitle(question: PinQuestion): string {
  return `PIN for ${named(question.name)}`;
}

export function pinNote(question: PinQuestion): string {
  return question.main
    ? "Without it, the file leaves out this profile and the Stremio sign-in."
    : "Without it, this profile is left out of the file.";
}

/** What is said of a written file: that it was, and everything it does not hold. */
export function exportedNotice(report: ExportReport): string {
  const out = [DATA_EXPORTED];
  if (report.leftOut.length > 0) {
    out.push(`Not in the file: ${listed(report.leftOut.map(named))}.`);
  }
  if (report.signInLeftOut) {
    out.push("The Stremio sign-in is not in it.");
  }
  if (report.elsewhere > 0) {
    out.push(
      `Nor ${counted(report.elsewhere, "profile")} kept here that the account no longer lists.`,
    );
  }
  return out.join(" ");
}

/** The question's three parts: what the file holds, what it replaces, what it leaves. */
export function importPlan(summary: DataSummary): {
  holds: string;
  replaced: string;
  merged: string;
  kept: string | null;
} {
  const exported = new Intl.DateTimeFormat("en-GB", {
    day: "numeric",
    month: "short",
    year: "numeric",
  }).format(summary.exportedAt);
  const credentials = [
    { carried: summary.tmdbKey, name: "TMDB key" },
    { carried: summary.stremioSignIn, name: "Stremio sign-in" },
  ];
  const carried = credentials.filter((one) => one.carried).map((one) => one.name);
  const absent = credentials.filter((one) => !one.carried).map((one) => one.name);

  const profiles = summary.profiles ? listed(summary.profiles.map(named)) : null;
  // The copy of before puts everything back as it was.
  const theirs = [
    "preferences",
    "Addons",
    ...(summary.copy ? ["Watch progress"] : []),
  ];
  const keys = carried.map((name) => `the ${name}`);
  const replaced =
    profiles === null
      ? listed([...theirs.map((what) => `your ${what}`), ...keys])
      : [`for each of those profiles, its ${listed(theirs)}`, ...keys].join(", and ");

  return {
    holds: `Saved on ${exported} by streamingapp ${summary.appVersion}: ${profiles === null ? "" : `${profiles}, with `}${counted(summary.addons, "Addon")} and Watch progress for ${counted(summary.videos, "Video")}.`,
    replaced: `Replaced: ${replaced}.`,
    merged: [
      summary.copy
        ? "Merged: any Title links you do not have."
        : "Merged: Watch progress, the newest of each Video winning, and any Title links you do not have.",
      ...(profiles === null ? [] : ["Profiles not in the file are left as they are."]),
    ].join(" "),
    kept: absent.length === 0 ? null : `Not in the file, so kept as here: ${listed(absent)}.`,
  };
}

/** What is said once the import is done, on the screen that asked. */
export function importedNotice(
  taken: Imported,
  summary: DataSummary,
  where: "settings" | "gate",
): string {
  const done = [
    where === "gate" && !summary.tmdbKey
      ? "The rest was imported. The file has no TMDB key, so add yours to continue."
      : "Imported.",
  ];
  if (taken.hidden > 0) {
    done.push(
      `${counted(taken.hidden, "profile")} of the file stay${taken.hidden === 1 ? "s" : ""} hidden until the account signs in.`,
    );
  }
  if (taken.apart) {
    done.push("Signed out, so it is kept apart and joins no account.");
  }
  done.push(
    `A copy of what was here before, without the TMDB key and Stremio sign-in, is at ${taken.previous}`,
  );
  return done.join(" ");
}

/** The date as the person's own calendar has it, for the suggested file name. */
export function localDate(now: Date): string {
  const two = (value: number) => String(value).padStart(2, "0");
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}
