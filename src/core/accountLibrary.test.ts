import { describe, expect, it } from "vitest";

import type { AddonManifest } from "./wire";
import type { ActionError } from "./errors";
import {
  answeredAccount,
  libraryAddon,
  libraryExpired,
  libraryFailure,
  libraryPreview,
  stremioSignIn,
} from "./accountLibrary";

const CINEMETA: AddonManifest = {
  id: "com.linvo.cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [{ name: "meta", types: ["movie", "series"], idPrefixes: ["tt"] }],
  types: ["movie", "series"],
  catalogs: [],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

const TORRENTIO: AddonManifest = {
  ...CINEMETA,
  id: "torrentio",
  name: "Torrentio",
  resources: [{ name: "stream", types: ["movie", "series"], idPrefixes: ["tt"] }],
};

describe("the account Library's Addon bridge", () => {
  it("picks the first configured Addon whose meta resource answers the item", () => {
    expect(libraryAddon([TORRENTIO, CINEMETA], { id: "tt0133093", type: "movie" })?.id).toBe(
      CINEMETA.id,
    );
  });

  it("falls to the first enabled Addon when none answers, so no card is refused for it", () => {
    expect(libraryAddon([TORRENTIO], { id: "tt0133093", type: "movie" })?.id).toBe(
      TORRENTIO.id,
    );
    expect(libraryAddon([], { id: "tt0133093", type: "movie" })).toBeNull();
  });

  it("honours the resource's types and its own id prefixes", () => {
    const onlySeries: AddonManifest = {
      ...CINEMETA,
      resources: [{ name: "meta", types: ["series"], idPrefixes: ["tt"] }],
    };
    const other: AddonManifest = { ...CINEMETA, id: "org.example.other" };
    expect(libraryAddon([onlySeries, other], { id: "tt0133093", type: "movie" })?.id).toBe(
      other.id,
    );
    expect(libraryAddon([onlySeries, other], { id: "tt0903747", type: "series" })?.id).toBe(
      onlySeries.id,
    );

    const tmdbs: AddonManifest = {
      ...CINEMETA,
      resources: [{ name: "meta", types: null, idPrefixes: ["tmdb:"] }],
    };
    expect(libraryAddon([tmdbs, other], { id: "tt0133093", type: "movie" })?.id).toBe(
      other.id,
    );
    expect(libraryAddon([tmdbs, other], { id: "tmdb:603", type: "movie" })?.id).toBe(tmdbs.id);
  });

  it("reads a resource with no prefixes as the Host does: every id", () => {
    const anyId: AddonManifest = {
      ...CINEMETA,
      resources: [{ name: "meta", types: null, idPrefixes: null }],
      idPrefixes: [],
    };
    expect(libraryAddon([anyId], { id: "anything", type: "movie" })?.id).toBe(anyId.id);
  });

  it("skips disabled Addons when picking who opens a library Title", () => {
    const disabled: AddonManifest = { ...CINEMETA, enabled: false };
    const fallback: AddonManifest = { ...CINEMETA, id: "org.example.meta", enabled: true };
    expect(libraryAddon([disabled], { id: "tt0133093", type: "movie" })).toBeNull();
    expect(libraryAddon([disabled, fallback], { id: "tt0133093", type: "movie" })?.id).toBe(
      fallback.id,
    );
  });

  it("carries the card's MetaPreview fields into the Title screen and open_title", () => {
    expect(
      libraryPreview({
        id: "tt0133093",
        name: "The Matrix",
        type: "movie",
        poster: "https://images.test/matrix.jpg",
        posterShape: "poster",
        mtime: 1,
        videoId: null,
        position: null,
        duration: null,
        continueWatching: false,
      }),
    ).toEqual({
      id: "tt0133093",
      type: "movie",
      name: "The Matrix",
      poster: "https://images.test/matrix.jpg",
      posterShape: "poster",
      background: null,
      releaseInfo: null,
      imdbRating: null,
      genres: [],
      description: null,
    });
  });

  it("reads an expired Stremio session as a way back in, not an empty room", () => {
    const expired: ActionError = {
      kind: "library",
      detail: "Stremio refused the request: Session does not exist",
    };
    const unreachable: ActionError = {
      kind: "library",
      detail: "Stremio did not answer",
    };

    expect(libraryExpired(expired)).toBe(true);
    expect(libraryExpired(unreachable)).toBe(false);
    expect(libraryExpired(null)).toBe(false);
  });
});

describe("the Stremio account's readings", () => {
  const UNREACHABLE: ActionError = { kind: "unreachable" };

  it("trims the address and sends the password as typed", () => {
    expect(stremioSignIn("  owner@example.com ", " hunter2 ")).toEqual({
      type: "sign_in_stremio",
      email: "owner@example.com",
      password: " hunter2 ",
    });
  });

  it("reads a failure whether the link refused or the answer carried it", () => {
    expect(libraryFailure(null, UNREACHABLE)).toEqual(UNREACHABLE);
    expect(libraryFailure({ entries: [], failure: UNREACHABLE }, null)).toEqual(UNREACHABLE);
    expect(libraryFailure({ entries: [], failure: null }, null)).toBeNull();
  });
});

describe("answeredAccount", () => {
  const answered = (failure: ActionError | null) => ({
    response: { snapshots: [], answer: { library: { entries: [], failure } } },
    error: null,
  });

  it("is the Library only where the account answered", () => {
    expect(answeredAccount(answered(null))).toEqual({ entries: [], failure: null });
    expect(answeredAccount(answered({ kind: "library", detail: "Session does not exist" }))).toBeNull();
    expect(answeredAccount({ response: null, error: { kind: "sync_unavailable" } })).toBeNull();
    expect(answeredAccount({ response: null, error: null, interrupted: true })).toBeNull();
  });
});
