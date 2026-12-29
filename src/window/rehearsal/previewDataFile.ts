/**
 * The rehearsal's stand-in for the shell's Data file commands. No file and no
 * system dialog: `?data=` on `rehearsal.html` picks what comes of a press, and
 * `?profiles=` gives the export its PINs to ask.
 */

import type { DataFileError, DataSummary, Imported } from "../../core/dataFile";
import type { Profile } from "../../core/wire";
import { REHEARSAL_PIN } from "./previewProfiles";

const COMMANDS = [
  "begin_export",
  "check_export_pin",
  "forget_export",
  "export_data",
  "choose_data_file",
  "import_data",
  "forget_data_file",
] as const;

type Command = (typeof COMMANDS)[number];

export type PreviewDataAnswer =
  | { answer: unknown }
  | { refusal: DataFileError }
  /** The import went through: the Host's state follows what the file carried. */
  | { answer: Imported; imported: DataSummary };

/** Which command raises each refusal, and the refusal. */
const REFUSALS: Record<string, [Command[], DataFileError]> = {
  too_large: [["choose_data_file"], { kind: "too_large", limit: 64 * 1024 * 1024 }],
  not_ours: [["choose_data_file"], { kind: "not_ours" }],
  newer_format: [["choose_data_file"], { kind: "newer_format", format: 2, supported: 1 }],
  invalid: [["choose_data_file"], { kind: "invalid", field: "addons[0]" }],
  unreadable: [["choose_data_file"], { kind: "unreadable", detail: "permission denied" }],
  unwritable: [["export_data"], { kind: "unwritable", detail: "permission denied" }],
  needs_internet: [["begin_export", "check_export_pin"], { kind: "needs_internet" }],
  sign_in_again: [["check_export_pin"], { kind: "sign_in_again" }],
  playing: [["import_data"], { kind: "playing" }],
  copy: [["import_data"], { kind: "copy", detail: "no storage space" }],
  store: [["import_data"], { kind: "store", detail: "disk I/O error" }],
  secret: [["export_data", "import_data"], { kind: "secret", credential: "TMDB key" }],
  credential_not_restored: [
    ["import_data"],
    { kind: "credential_not_restored", credential: "TMDB key" },
  ],
};

/** The profiles whose PIN the export under way has accepted. */
const passed = new Set<string>();

export function previewDataFile(
  command: string,
  mode: string | null,
  profiles: readonly Profile[] = [],
  args: Record<string, unknown> = {},
): PreviewDataAnswer | null {
  if (!(COMMANDS as readonly string[]).includes(command)) {
    return null;
  }
  const asked = command as Command;
  const refused = mode ? REFUSALS[mode] : undefined;
  if (refused?.[0].includes(asked)) {
    return { refusal: refused[1] };
  }

  const summary: DataSummary = {
    format: 1,
    appVersion: "0.1.0",
    exportedAt: Date.UTC(2026, 11, 20, 12, 0),
    addons: 2,
    videos: 14,
    tmdbKey: mode === "key",
    stremioSignIn: mode === "key",
    profiles: profiles.length > 0 ? profiles.map((profile) => profile.name) : null,
  };
  // The first of the invented profiles is the main one.
  const locked = profiles.filter((profile) => profile.hasPin);
  switch (asked) {
    case "begin_export":
      passed.clear();
      return {
        answer: locked.map(({ id, name }) => ({ id, name, main: id === profiles[0]?.id })),
      };
    case "check_export_pin":
      if (args.pin !== REHEARSAL_PIN) {
        return { refusal: { kind: "pin_not_accepted" } };
      }
      passed.add(String(args.profile));
      return { answer: null };
    case "forget_export":
      passed.clear();
      return { answer: null };
    case "export_data": {
      const signIn = args.withCredentials === true;
      const out = signIn
        ? locked.filter((profile) => !passed.has(profile.id))
        : profiles.slice(1);
      return {
        answer:
          mode === "closed"
            ? null
            : {
                leftOut: out.map((profile) => profile.name),
                signInLeftOut: signIn && out.some((profile) => profile.id === profiles[0]?.id),
                elsewhere: 0,
              },
      };
    }
    case "choose_data_file":
      return { answer: mode === "closed" ? null : summary };
    case "import_data":
      return {
        answer: {
          previous: "/home/you/.local/share/streamingapp/previous-data.json",
          hidden: 0,
          apart: false,
        },
        imported: summary,
      };
    case "forget_data_file":
      return { answer: null };
  }
}
