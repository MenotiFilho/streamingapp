import { describe, expect, it, vi } from "vitest";

import type { ActionOutcome } from "./answers";
import { HeroSynopsisStore } from "./heroSynopsis";
import type { HeroSlideItem } from "./homeHero";
import type { Action, ContinueEntry, MetaPreview, Title } from "./wire";

const META: MetaPreview = {
  id: "tt1",
  type: "movie",
  name: "One",
  poster: null,
  posterShape: "poster",
  background: null,
  releaseInfo: null,
  imdbRating: null,
  genres: [],
  description: "#11",
};

const SLIDE: HeroSlideItem = { kind: "catalog", addon: "cinemeta", meta: META };

function watching(addon: string, id: string): HeroSlideItem {
  const entry = {
    title: { addon, id, type: "movie", name: "Two", poster: null, background: null },
  } as ContinueEntry;
  return { kind: "continue", entry };
}

function titled(description: string | null): ActionOutcome {
  return {
    response: { snapshots: [], answer: { title: { description } as Title } },
    error: null,
  };
}

function storeOf(outcome: ActionOutcome) {
  const ask = vi.fn(async (_action: Action) => outcome);
  return { ask, store: new HeroSynopsisStore(ask) };
}

describe("asking for the hero's synopsis (#445)", () => {
  it("asks nothing for a Title that has one", () => {
    const { ask, store } = storeOf(titled("Unused."));
    store.want(SLIDE, "A real one.");
    expect(ask).not.toHaveBeenCalled();
  });

  it("asks once for a Title without one, and holds the answer under it", async () => {
    const { ask, store } = storeOf(titled("The overview."));
    store.want(SLIDE, null);
    store.want(SLIDE, null);
    await Promise.resolve();
    store.want(SLIDE, null);

    expect(ask.mock.calls).toEqual([
      [
        {
          type: "open_title",
          addon: "cinemeta",
          title: { type: "movie", id: "tt1" },
          preview: META,
        },
      ],
    ]);
    expect([...store.getSnapshot()]).toEqual([["movie:tt1", "The overview."]]);
  });

  it.each([
    ["a refusal", { response: null, error: { kind: "fetch", detail: "down" } } as ActionOutcome],
    ["only a rank", titled("#11")],
    ["nothing", titled(null)],
  ])("holds nothing and does not ask again after %s", async (_name, outcome) => {
    const { ask, store } = storeOf(outcome);
    store.want(SLIDE, null);
    await Promise.resolve();
    store.want(SLIDE, null);

    expect(ask).toHaveBeenCalledTimes(1);
    expect(store.getSnapshot().size).toBe(0);
  });

  it("opens a Continue watching Title through its Addon, or by discovery without one", () => {
    const { ask, store } = storeOf(titled(null));
    store.want(watching("cinemeta", "tt2"), null);
    store.want(watching("", "tmdb:603"), null);
    store.want(watching("", "custom"), null);

    expect(ask.mock.calls).toEqual([
      [{ type: "open_title", addon: "cinemeta", title: { type: "movie", id: "tt2" } }],
      [{ type: "open_discovered_title", key: { kind: "tmdb", id: 603 }, kind: "movie" }],
    ]);
  });
});
