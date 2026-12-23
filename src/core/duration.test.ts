import { describe, expect, test } from "vitest";

import { timeLeftLabel } from "./duration";
import { wideCardNote } from "./homeHero";
import { titleMainAction } from "./titlePage";
import type { ContinueEntry, Title, Video } from "./wire";

const FILM: Video = {
  id: "tt1",
  name: null,
  season: null,
  episode: null,
  thumbnail: null,
  airDate: null,
};

/** A film with 140 minutes left. */
const ENTRY: ContinueEntry = {
  video: FILM,
  title: { addon: "a", id: "tt1", type: "movie", name: "One", poster: null },
  position: 600,
  duration: 600 + 140 * 60,
  watched: false,
  upNext: false,
};

describe("the time left", () => {
  test.each([
    [0, "1 min left"],
    [31 * 60, "31 min left"],
    [3600, "1 h left"],
    [140 * 60, "2 h 20 min left"],
  ])("of %i seconds reads %s", (seconds, words) => {
    expect(timeLeftLabel(seconds)).toBe(words);
  });

  test("is written one way on Home and on the Title page", () => {
    const title = { id: "tt1", type: "movie", videos: [] } as unknown as Title;

    expect(wideCardNote(ENTRY)).toBe("2 h 20 min left");
    expect(titleMainAction(title, [ENTRY])?.label).toBe("Resume · 2 h 20 min left");
  });
});
