import { describe, expect, test } from "vitest";

import { SETTINGS_CATEGORIES } from "./settingsRegister";
import {
  WINDOW_SETTINGS_CATEGORIES,
  windowSettingsCategories,
  asDataFileError,
  explainDataFile,
  exportedNotice,
  importPlan,
  importedNotice,
  localDate,
  pinNote,
  pinTitle,
  type DataFileError,
  type DataSummary,
} from "./dataFile";

const SUMMARY: DataSummary = {
  format: 1,
  appVersion: "0.1.900",
  exportedAt: Date.UTC(2026, 11, 20, 12, 0),
  addons: 3,
  videos: 1,
  tmdbKey: false,
  stremioSignIn: false,
};

const TAKEN = { previous: "/p", hidden: 0, apart: false };

const REFUSALS: DataFileError[] = [
  { kind: "too_large", limit: 64 * 1024 * 1024 },
  { kind: "not_ours" },
  { kind: "newer_format", format: 2, supported: 1 },
  { kind: "invalid", field: "addons[2]" },
  { kind: "playing" },
  { kind: "unreadable", detail: "permission denied" },
  { kind: "unwritable", detail: "read-only filesystem" },
  { kind: "copy", detail: "no storage space" },
  { kind: "secret", credential: "TMDB key" },
  { kind: "store", detail: "disk I/O error" },
  { kind: "no_profile_open" },
];

describe("the refusals of a Data file", () => {
  test.each(REFUSALS)("$kind says that nothing changed and what to do", (error) => {
    const words = explainDataFile(error);
    expect(words).toContain("Nothing was changed.");
    expect(words.replace("Nothing was changed.", "").trim()).not.toBe("");
  });

  test("each has words of its own", () => {
    expect(new Set(REFUSALS.map((error) => explainDataFile(error))).size).toBe(REFUSALS.length);
  });

  test("the one after which something did change says so", () => {
    const words = explainDataFile({
      kind: "credential_not_restored",
      credential: "Stremio auth key",
    });
    expect(words).not.toContain("Nothing was changed");
    expect(words).toContain("Something did change");
    expect(words).toContain("Stremio sign-in");
  });

  test("an export too large is not told to choose another file", () => {
    const error: DataFileError = { kind: "too_large", limit: 64 * 1024 * 1024 };
    expect(explainDataFile(error, "export")).not.toBe(explainDataFile(error, "import"));
  });

  test("a failure that is no refusal is not said to have changed nothing", () => {
    const error = asDataFileError("the window lost the Host");
    expect(error.kind).toBe("unknown");
    expect(explainDataFile(error)).not.toContain("Nothing was changed");
    expect(asDataFileError({ kind: "playing" })).toEqual({ kind: "playing" });
    expect(asDataFileError({ kind: "no_profile_open" })).toEqual({ kind: "no_profile_open" });
  });
});

describe("what an import is said to do", () => {
  test("counts what the file holds", () => {
    expect(importPlan(SUMMARY).holds).toContain("3 Addons");
    expect(importPlan(SUMMARY).holds).toContain("1 Video");
    expect(importPlan(SUMMARY).holds).toContain("0.1.900");
  });

  test("without credentials, the held ones stay", () => {
    const plan = importPlan(SUMMARY);
    expect(plan.replaced).not.toMatch(/TMDB|Stremio/);
    expect(plan.kept).toContain("TMDB key and Stremio sign-in");
  });

  test("the credentials the file carries are named as replaced", () => {
    const plan = importPlan({ ...SUMMARY, tmdbKey: true });
    expect(plan.replaced).toContain("TMDB key");
    expect(plan.kept).not.toContain("TMDB");
    expect(plan.kept).toContain("Stremio sign-in");
    expect(importPlan({ ...SUMMARY, tmdbKey: true, stremioSignIn: true }).kept).toBeNull();
  });

  test("says where the copy of the previous state is", () => {
    const taken = { ...TAKEN, previous: "/data/previous-data.json" };
    expect(importedNotice(taken, SUMMARY, "settings")).toContain("/data/previous-data.json");
  });

  test("on the key gate, a file with no key says the rest was imported", () => {
    expect(importedNotice(TAKEN, SUMMARY, "gate")).toContain("The rest was imported");
    expect(importedNotice(TAKEN, { ...SUMMARY, tmdbKey: true }, "gate")).not.toContain(
      "The rest",
    );
  });

  test("says what of the file stays out of reach", () => {
    const words = (more: object) => importedNotice({ ...TAKEN, ...more }, SUMMARY, "settings");
    expect(words({})).not.toMatch(/hidden|apart/);
    expect(words({ hidden: 2 })).toContain("2 profiles of the file stay hidden");
    expect(words({ hidden: 1 })).toContain("1 profile of the file stays hidden");
    expect(words({ apart: true })).toContain("joins no account");
  });

  test("names the profiles a file holds and leaves the others", () => {
    const plan = importPlan({ ...SUMMARY, profiles: ["", "Marina"] });
    expect(plan.holds).toContain("Main profile and Marina");
    expect(plan.replaced).toContain("for each of those profiles, its preferences and Addons");
    expect(plan.replaced).not.toContain("Watch progress");
    expect(plan.merged).toContain("Profiles not in the file are left as they are.");
  });

  test("the copy of before replaces the Watch progress too", () => {
    const plan = importPlan({ ...SUMMARY, profiles: ["Marina"], copy: true });
    expect(plan.replaced).toContain("Watch progress");
    expect(plan.merged).not.toContain("newest");
  });
});

describe("what an export is said to hold", () => {
  const whole = { leftOut: [], signInLeftOut: false, elsewhere: 0 };

  test("nothing left out says only that it was written", () => {
    expect(exportedNotice(whole)).not.toMatch(/Not in|Nor /);
  });

  test("names every profile left out, the sign-in and what the account no longer lists", () => {
    const words = exportedNotice({
      leftOut: ["", "Marina"],
      signInLeftOut: true,
      elsewhere: 1,
    });
    expect(words).toContain("Main profile and Marina");
    expect(words).toContain("The Stremio sign-in is not in it.");
    expect(words).toContain("1 profile kept here");
  });

  test("a PIN is asked for by name, and main's says it takes the sign-in with it", () => {
    const main = { id: "m", name: "", main: true };
    const other = { id: "a", name: "Marina", main: false };
    expect(pinTitle(main)).toBe("PIN for Main profile");
    expect(pinTitle(other)).toBe("PIN for Marina");
    expect(pinNote(main)).toContain("Stremio sign-in");
    expect(pinNote(other)).not.toContain("Stremio sign-in");
  });
});

test("the suggested name takes the local date", () => {
  expect(localDate(new Date(2026, 0, 5, 23, 30))).toBe("2026-01-05");
});

test("Your data is a section of the window alone, before About", () => {
  expect(WINDOW_SETTINGS_CATEGORIES.map((category) => category.title)).toEqual([
    "Credentials",
    "Preferences",
    "Remote devices",
    "Your data",
    "About/Credits",
  ]);
  expect(SETTINGS_CATEGORIES.map((category) => category.title)).not.toContain("Your data");
});

test("a window with no file dialogs has no Your data section", () => {
  expect(windowSettingsCategories(true)).toEqual(WINDOW_SETTINGS_CATEGORIES);
  expect(windowSettingsCategories(false)).toEqual(
    WINDOW_SETTINGS_CATEGORIES.filter((category) => category.id !== "your-data"),
  );
});
