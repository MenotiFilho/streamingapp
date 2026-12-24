import { describe, expect, it } from "vitest";

import { addonDiscoverView } from "../../core/marqueeDiscover";
import { PREVIEW_SOURCE, previewSourceAnswer, previewSourceTitle } from "./previewSource";

const ask = (type: string, id: string, extra: { name: string; value: string }[] = []) =>
  previewSourceAnswer({ catalog: { type, id }, extra });

const listed = (kind: "movie" | "series") =>
  addonDiscoverView(PREVIEW_SOURCE, kind, null).catalogs.map((option) => option.id);

describe("the rehearsal's source Addon", () => {
  it("declares Catalogs Discover lists, and ones it leaves out", () => {
    expect(listed("movie")).toEqual(["popular", "picks", "years", "languages", "unsteady"]);
    expect(listed("series")).toEqual(["popular", "picks", "airing", "picks-2"]);
  });

  it("answers three pages by skip, then nothing", () => {
    const sent = [0, 20, 40, 45].map(
      (skip) => ask("movie", "popular", [{ name: "skip", value: String(skip) }]).sent,
    );
    expect(sent).toEqual([20, 20, 5, 0]);
  });

  it("fails Unsteady once, so Try again answers", () => {
    expect(ask("movie", "unsteady").failure).not.toBeNull();
    expect(ask("movie", "unsteady").failure).toBeNull();
  });

  it("answers nothing for the genre with no cards", () => {
    expect(ask("movie", "popular", [{ name: "genre", value: "Lost Reels" }]).sent).toBe(0);
  });

  it("leads Staff picks with the Title page's cases", () => {
    const [film, plain] = ask("movie", "picks").metas;
    expect(previewSourceTitle(film!.id).cast?.length).toBeGreaterThan(0);
    expect(previewSourceTitle(plain!.id)).toEqual({});

    const [told, bare] = ask("series", "picks").metas.map((meta) => previewSourceTitle(meta.id));
    expect(told!.videos).toEqual(bare!.videos);
    expect(told!.cast?.length).toBeGreaterThan(0);
    expect(bare!.cast).toBeUndefined();
  });
});
