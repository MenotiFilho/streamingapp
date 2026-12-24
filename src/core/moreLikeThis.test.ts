import { describe, expect, it, vi } from "vitest";

import type { ActionOutcome } from "./answers";
import {
  MoreLikeThisStore,
  moreLikeThisCards,
  moreLikeThisQuestion,
} from "./moreLikeThis";
import { NO_TITLE_FACTS } from "./testing/titleFacts";
import type { Action, AddonCatalog, MetaPreview, Snapshot, Title } from "./wire";

const similar = { name: "similar", isRequired: true, options: [] };

const catalog = (type: string, id: string, ...extra: AddonCatalog["extra"]): AddonCatalog => ({
  type,
  id,
  name: id,
  extra,
});

function snapshot(catalogs: AddonCatalog[], inEffect: string | null = "reel", enabled = true) {
  return {
    addons: [{ id: "reel", name: "Reel", enabled, catalogs }],
    metadataSource: { chosen: inEffect, inEffect, choices: [] },
    preferences: {},
  } as unknown as Snapshot;
}

const TITLE: Title = {
  ...NO_TITLE_FACTS,
  addon: null,
  id: "tmdb:7",
  key: { kind: "tmdb", id: 7 },
  type: "movie",
  name: "Seven",
  poster: null,
  background: null,
  logo: null,
  description: null,
  releaseInfo: null,
  runtime: null,
  imdbRating: null,
  genres: [],
  videos: [],
};

const meta = (id: string, type = "movie") => ({ id, type, name: id }) as MetaPreview;

describe("which Catalog is asked", () => {
  const wanted = catalog("movie", "alike", similar, { name: "skip", isRequired: false, options: [] });

  it("is the source Addon's one of the Title's type whose one required extra is similar", () => {
    const question = moreLikeThisQuestion(
      TITLE,
      snapshot([
        catalog("series", "alike-series", similar),
        catalog("movie", "needs-two", similar, { name: "genre", isRequired: true, options: ["A"] }),
        catalog("movie", "optional", { ...similar, isRequired: false }),
        wanted,
      ]),
    );
    expect(question?.addon).toBe("reel");
    expect(question?.action).toEqual({
      type: "browse_catalog",
      addon: "reel",
      catalog: { type: "movie", id: "alike" },
      extra: [{ name: "similar", value: "tmdb:7" }],
    });
  });

  it("is none with the row switched off, so nothing is asked", () => {
    const switched = (showMoreLikeThis: boolean) =>
      moreLikeThisQuestion(TITLE, {
        ...snapshot([wanted]),
        preferences: { showMoreLikeThis } as Snapshot["preferences"],
      });
    expect(switched(false)).toBeNull();
    expect(switched(true)).not.toBeNull();
  });

  it("is none without such a Catalog, with TMDB in effect or the Addon off", () => {
    expect(moreLikeThisQuestion(TITLE, snapshot([catalog("movie", "popular")]))).toBeNull();
    expect(moreLikeThisQuestion(TITLE, snapshot([wanted], null))).toBeNull();
    expect(moreLikeThisQuestion(TITLE, snapshot([wanted], "reel", false))).toBeNull();
    expect(moreLikeThisQuestion(TITLE, null)).toBeNull();
  });

  it("is none for a Title that has no TMDB key", () => {
    const keyed: Title = { ...TITLE, key: { kind: "addon", addon: "reel", id: "x" } };
    expect(moreLikeThisQuestion(keyed, snapshot([wanted]))).toBeNull();
  });
});

describe("what the row holds", () => {
  it("leaves out the Title itself and repeats, in the Addon's order", () => {
    const cards = moreLikeThisCards(TITLE, [
      meta("tmdb:9"),
      meta("tmdb:7"),
      meta("tmdb:8"),
      meta("tmdb:9"),
      meta("tmdb:7", "series"),
    ]);
    expect(cards.map((card) => `${card.type} ${card.id}`)).toEqual([
      "movie tmdb:9",
      "movie tmdb:8",
      "series tmdb:7",
    ]);
  });
});

describe("the answers kept", () => {
  const question = (tmdb: number) =>
    moreLikeThisQuestion(
      { ...TITLE, id: `tmdb:${tmdb}`, key: { kind: "tmdb", id: tmdb } },
      snapshot([catalog("movie", "alike", similar)]),
    )!;
  const answer = (metas: MetaPreview[], failed = false): ActionOutcome => ({
    response: {
      snapshots: [],
      answer: {
        catalogs: [
          {
            addon: "reel",
            type: "movie",
            id: "alike",
            name: "alike",
            sent: metas.length,
            metas,
            failure: failed ? { kind: "fetch", detail: "503" } : null,
          },
        ],
      },
    },
    error: null,
  });

  it("asks once per Title, an empty answer included", async () => {
    const ask = vi.fn(async (_action: Action) => answer([]));
    const store = new MoreLikeThisStore(ask);
    await store.read(question(7));
    await expect(store.read(question(7))).resolves.toEqual([]);
    expect(ask).toHaveBeenCalledTimes(1);
  });

  it("holds nothing of a failure, so the next open asks again", async () => {
    const ask = vi
      .fn(async (_action: Action) => answer([meta("tmdb:8")]))
      .mockResolvedValueOnce(answer([], true))
      .mockResolvedValueOnce({ response: null, error: { kind: "fetch", detail: "no" } });
    const store = new MoreLikeThisStore(ask);
    await expect(store.read(question(7))).resolves.toEqual([]);
    await expect(store.read(question(7))).resolves.toEqual([]);
    await expect(store.read(question(7))).resolves.toHaveLength(1);
  });

  it("keeps only the latest Titles", async () => {
    const ask = vi.fn(async (_action: Action) => answer([meta("tmdb:1")]));
    const store = new MoreLikeThisStore(ask);
    for (let tmdb = 100; tmdb <= 120; tmdb += 1) {
      await store.read(question(tmdb));
    }
    expect(store.held(question(100))).toBeUndefined();
    expect(store.held(question(101))).toHaveLength(1);
  });
});
