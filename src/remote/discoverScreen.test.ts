import { describe, expect, test } from "vitest";

import {
  DISCOVER_ROWS,
  MOVIE,
  discoverNoCounterpart,
} from "../core/discover";
import { SERIES } from "../core/title";
import { discoverNote, discoverTag, feedTitle } from "./discoverScreen";

/**
 * Discover's own decisions (#207, ADR-0032).
 *
 * The genres and the ask are the core's and are tested there, and the feed's
 * paging is `feed.ts`'s; what is asked here is what this screen decides: the
 * rows it draws and the words it prints.
 */

describe("Discover's rows", () => {
  test("are Movies then Series, and the genre row comes before them", () => {
    expect(DISCOVER_ROWS).toEqual([
      { kind: MOVIE, label: "Movies" },
      { kind: SERIES, label: "Series" },
    ]);
    expect(DISCOVER_ROWS[0]?.kind).toBe(MOVIE);
  });

  test("a feed is headed by its kind in the plural", () => {
    expect(feedTitle(MOVIE)).toBe("Movies");
    expect(feedTitle(SERIES)).toBe("Series");
  });
});

describe("what a feed prints", () => {
  test("reads, reads on, and says what an empty feed leaves a person to do", () => {
    expect(discoverNote("reading", null)).toBe("Reading the programme…");
    expect(discoverNote("reading-more", null)).toBe("Reading on…");
    expect(discoverNote("empty", null)).toBe("Nothing is screening in this feed.");
    expect(discoverNote("empty", "Action")).toBe(
      "Nothing is screening under Action. Choose another genre.",
    );
  });

  test("a ready or failed feed prints its own line elsewhere", () => {
    expect(discoverNote("ready", null)).toBeNull();
    expect(discoverNote("failed", "Action")).toBeNull();
  });

  test("a row with no counterpart says why it is empty", () => {
    expect(discoverNoCounterpart(SERIES, "TV Movie")).toBe(
      "Nothing is screening here: TV Movie is not a series genre.",
    );
    expect(discoverNoCounterpart(MOVIE, "Kids")).toBe(
      "Nothing is screening here: Kids is not a film genre.",
    );
  });

  test("the tag names the filter or Trending, and the count the kind prints", () => {
    expect(discoverTag(MOVIE, null, 20)).toBe("Trending / 20 films");
    expect(discoverTag(SERIES, null, 1)).toBe("Trending / 1 series");
    expect(discoverTag(MOVIE, "Action", 3)).toBe("Action / 3 films");
  });
});
