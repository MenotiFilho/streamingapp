import { describe, expect, it } from "vitest";

import { crewLines, imdbBadge, initialsOf, titleScores, titleStory } from "./titleExtras";
import { NO_TITLE_FACTS } from "./testing/titleFacts";
import type { Person, Rating, RatingSource } from "./wire";

const rating = (source: RatingSource, value: number, scale: number): Rating => ({
  source,
  value,
  scale,
});
const person = (name: string): Person => ({
  name,
  character: null,
  photo: null,
  tmdbId: null,
});

describe("the Title's scores", () => {
  it("labels each and writes it on its own scale, in one order, without IMDb's", () => {
    const scores = titleScores([
      rating("mal", 8.72, 10),
      rating("tmdb", 8.16, 10),
      rating("trakt", 87, 100),
      rating("rogerebert", 3, 4),
      rating("letterboxd", 4.2, 5),
      rating("metacritic", 73, 100),
      rating("imdb", 8.7, 10),
      rating("tomatoesAudience", 85, 100),
      rating("tomatoes", 83, 100),
    ]);

    expect(scores.map((score) => `${score.label} ${score.value}`)).toEqual([
      "Rotten Tomatoes 83%",
      "Audience 85%",
      "Metacritic 73",
      "Letterboxd 4.2",
      "Roger Ebert 3/4",
      "Trakt 87%",
      "TMDB 8.2",
      "MyAnimeList 8.7",
    ]);
  });

  it("writes Roger Ebert's halves, and one decimal where the source has none", () => {
    expect(
      titleScores([rating("rogerebert", 3.5, 4), rating("letterboxd", 4, 5)]).map(
        (score) => score.value,
      ),
    ).toEqual(["4.0", "3.5/4"]);
  });

  it("draws each source once", () => {
    expect(
      titleScores([rating("tomatoes", 83, 100), rating("tomatoes", 12, 100)]),
    ).toHaveLength(1);
  });
});

describe("the IMDb badge", () => {
  it("keeps the Title's own rating, and takes the ratings' one where it is absent", () => {
    const ratings = [rating("imdb", 8, 10)];
    expect(imdbBadge("8.7", ratings)).toBe("8.7");
    expect(imdbBadge(null, ratings)).toBe("8.0");
    expect(imdbBadge(null, [])).toBeNull();
  });
});

describe("the crew lines", () => {
  const ana = person("Ana Vell");
  const bo = person("Bo Tarn");

  it("is one line when director and writer are the same people", () => {
    expect(crewLines([ana, bo], [bo, ana])).toEqual([
      { label: "Written and directed by", names: "Ana Vell, Bo Tarn" },
    ]);
  });

  it("is a line each when they are not, and none for an empty list", () => {
    expect(crewLines([ana], [bo])).toEqual([
      { label: "Directed by", names: "Ana Vell" },
      { label: "Written by", names: "Bo Tarn" },
    ]);
    expect(crewLines([], [bo])).toEqual([{ label: "Written by", names: "Bo Tarn" }]);
    expect(crewLines([], [])).toEqual([]);
  });

  it("names three at most, each once", () => {
    const many = ["A", "A", "B", "C", "D"].map(person);
    expect(crewLines(many, [])).toEqual([{ label: "Directed by", names: "A, B, C" }]);
  });
});

describe("initials for a missing photo", () => {
  it("takes the first letters of the first and last words", () => {
    expect(initialsOf("ana maria vell")).toBe("AV");
    expect(initialsOf("Cher")).toBe("C");
    expect(initialsOf('Bo "The Hand" (II)')).toBe("BH");
    expect(initialsOf("  ")).toBe("");
  });
});

describe("what goes above a Title's synopsis and after it", () => {
  const told = {
    ...NO_TITLE_FACTS,
    tagline: "Nobody keeps the time.",
    directors: [person("Ana Vell")],
  };

  it("is the tagline and the crew on a film", () => {
    expect(titleStory(told, "film")).toEqual({
      tagline: "Nobody keeps the time.",
      crew: [{ label: "Directed by", names: "Ana Vell" }],
    });
  });

  it("is nothing on a series, whose episodes must not move", () => {
    for (const side of ["series", "series-empty"] as const) {
      expect(titleStory(told, side)).toEqual({ tagline: null, crew: [] });
    }
  });
});
