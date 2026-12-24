import { describe, expect, test } from "vitest";

import type { Title, Video } from "../core/wire";
import { streamsAsk } from "./streamsScreen";
import { NO_TITLE_FACTS } from "../core/testing/titleFacts";

/**
 * The Streams level's decisions (#210, ADR-0035 §1, ADR-0032).
 *
 * The one question the level asks.
 */

const TITLE: Title = {
  addon: "cinemeta",
  id: "tt1",
  ...NO_TITLE_FACTS,
  key: { kind: "addon", addon: "cinemeta", id: "tt1" },
  type: "series",
  name: "One",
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

const VIDEO: Video = {
  id: "tt1:1:2",
  name: "Pilot",
  season: 1,
  episode: 2,
  thumbnail: null,
  airDate: null,
};

describe("the Streams level's one question", () => {
  test("asks every Addon for the Video the Title's type and the Video's id name", () => {
    expect(streamsAsk(TITLE, VIDEO)).toEqual({
      type: "find_streams",
      video: { type: "series", id: "tt1:1:2" },
    });
  });
});
