/**
 * The rehearsal's stand-in for the shell's Data file commands. No file and no
 * system dialog: `?data=` on `rehearsal.html` picks what comes of a press.
 */

import type { DataFileError, DataSummary } from "../../core/dataFile";

type Command = "export_data" | "choose_data_file" | "import_data" | "forget_data_file";

export type PreviewDataAnswer =
  | { answer: unknown }
  | { refusal: DataFileError }
  /** The import went through: the Host's state follows what the file carried. */
  | { answer: string; imported: DataSummary };

/** Which command raises each refusal, and the refusal. */
const REFUSALS: Record<string, [Command[], DataFileError]> = {
  too_large: [["choose_data_file"], { kind: "too_large", limit: 64 * 1024 * 1024 }],
  not_ours: [["choose_data_file"], { kind: "not_ours" }],
  newer_format: [["choose_data_file"], { kind: "newer_format", format: 2, supported: 1 }],
  invalid: [["choose_data_file"], { kind: "invalid", field: "addons[0]" }],
  unreadable: [["choose_data_file"], { kind: "unreadable", detail: "permission denied" }],
  unwritable: [["export_data"], { kind: "unwritable", detail: "permission denied" }],
  playing: [["import_data"], { kind: "playing" }],
  copy: [["import_data"], { kind: "copy", detail: "no storage space" }],
  store: [["import_data"], { kind: "store", detail: "disk I/O error" }],
  secret: [["export_data", "import_data"], { kind: "secret", credential: "TMDB key" }],
  credential_not_restored: [
    ["import_data"],
    { kind: "credential_not_restored", credential: "TMDB key" },
  ],
};

export function previewDataFile(command: string, mode: string | null): PreviewDataAnswer | null {
  if (
    command !== "export_data" &&
    command !== "choose_data_file" &&
    command !== "import_data" &&
    command !== "forget_data_file"
  ) {
    return null;
  }
  const refused = mode ? REFUSALS[mode] : undefined;
  if (refused?.[0].includes(command)) {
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
  };
  switch (command) {
    case "export_data":
      return { answer: mode !== "closed" };
    case "choose_data_file":
      return { answer: mode === "closed" ? null : summary };
    case "import_data":
      return { answer: "/home/you/.local/share/streamingapp/previous-data.json", imported: summary };
    case "forget_data_file":
      return { answer: null };
  }
}
