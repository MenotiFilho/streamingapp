import { describe, expect, test } from "vitest";

import { previewDataFile } from "./previewDataFile";

describe("the rehearsal's Data file commands", () => {
  test("by default they save, summarise a file with no credentials and import it", () => {
    expect(previewDataFile("export_data", null)).toEqual({ answer: true });
    expect(previewDataFile("choose_data_file", null)).toMatchObject({
      answer: { tmdbKey: false, stremioSignIn: false },
    });
    expect(previewDataFile("import_data", null)).toMatchObject({ imported: { tmdbKey: false } });
  });

  test("?data=closed closes the system's dialog", () => {
    expect(previewDataFile("export_data", "closed")).toEqual({ answer: false });
    expect(previewDataFile("choose_data_file", "closed")).toEqual({ answer: null });
  });

  test("?data=key imports a file that carries the credentials", () => {
    expect(previewDataFile("import_data", "key")).toMatchObject({
      imported: { tmdbKey: true, stremioSignIn: true },
    });
  });

  test("a refusal is raised by the command that would raise it", () => {
    expect(previewDataFile("choose_data_file", "not_ours")).toEqual({
      refusal: { kind: "not_ours" },
    });
    expect(previewDataFile("choose_data_file", "playing")).toHaveProperty("answer");
    expect(previewDataFile("import_data", "playing")).toEqual({ refusal: { kind: "playing" } });
    expect(previewDataFile("export_data", "unwritable")).toMatchObject({
      refusal: { kind: "unwritable" },
    });
  });

  test("another command is not one of them", () => {
    expect(previewDataFile("dispatch", null)).toBeNull();
  });
});
