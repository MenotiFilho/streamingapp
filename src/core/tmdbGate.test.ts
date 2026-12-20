import { describe, expect, test } from "vitest";

import {
  TMDB_GATE_SAVE,
  TMDB_GATE_SAVING,
  TMDB_KEY_SETTINGS_URL,
  TMDB_REPLACE_KEY,
  tmdbGate,
  tmdbKeyRequest,
  tmdbSubmitLabel,
} from "./tmdbGate";

describe("tmdbGate", () => {
  test("waits when the first Snapshot has not arrived yet", () => {
    expect(tmdbGate(null)).toBe("waiting");
  });

  test("gates when the Host holds no TMDB key", () => {
    expect(
      tmdbGate({ protection: { backend: "keyring", tmdbHeld: false, stremioHeld: false } }),
    ).toBe("gate");
  });

  test("opens when the Host holds a TMDB key", () => {
    expect(
      tmdbGate({ protection: { backend: "file", tmdbHeld: true, stremioHeld: false } }),
    ).toBe("ready");
  });
});

describe("tmdbKeyRequest", () => {
  test("trims a pasted key and returns set_tmdb_key", () => {
    expect(tmdbKeyRequest("  0123456789abcdef  ")).toEqual({
      type: "set_tmdb_key",
      key: "0123456789abcdef",
    });
  });

  test("refuses an empty or whitespace-only draft without asking the Host", () => {
    expect(tmdbKeyRequest("")).toBeNull();
    expect(tmdbKeyRequest("   \t\n  ")).toBeNull();
  });
});

describe("tmdbSubmitLabel and URL", () => {
  test("labels the Settings button Replace key when held and Checking key while saving", () => {
    expect(tmdbSubmitLabel(true, false)).toBe(TMDB_REPLACE_KEY);
    expect(tmdbSubmitLabel(false, false)).toBe(TMDB_GATE_SAVE);
    expect(tmdbSubmitLabel(true, true)).toBe(TMDB_GATE_SAVING);
    expect(tmdbSubmitLabel(false, true)).toBe(TMDB_GATE_SAVING);
  });

  test("points owners to TMDB's API settings page", () => {
    expect(TMDB_KEY_SETTINGS_URL).toBe("https://www.themoviedb.org/settings/api");
  });
});
