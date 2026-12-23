import { describe, expect, test } from "vitest";

import {
  BEST_MATCH_LIMIT,
  keepShown,
  linkedIdsOf,
  rankBestMatches,
  type SourceRow,
} from "./bestMatch";
import type { MetaPreview } from "./wire";

function meta(
  id: string,
  name: string,
  type = "movie",
  releaseInfo: string | null = "2000",
): MetaPreview {
  return {
    id,
    type,
    name,
    poster: null,
    posterShape: null,
    releaseInfo,
    imdbRating: null,
    genres: [],
    description: null,
  };
}

const addon = (name: string, ...metas: MetaPreview[]): SourceRow => ({ addon: name, metas });
const tmdb = (...metas: MetaPreview[]): SourceRow => ({ addon: null, metas });

const ids = (query: string, rows: SourceRow[], links: string[][] = []) =>
  rankBestMatches(query, rows, links).map((card) => card.open.meta.id);

describe("ranking by name", () => {
  test("exact, then starts with, then a whole word, then a part; no match is left out", () => {
    const rows = [
      addon(
        "a",
        meta("part", "Sandunes"),
        meta("word", "Children of Dune"),
        meta("start", "Dune: Part Two"),
        meta("none", "Arrakis"),
        meta("exact", "Dune"),
      ),
    ];

    expect(ids("dune", rows)).toEqual(["exact", "start", "word", "part"]);
  });

  test("case, accents, punctuation and a leading article do not count", () => {
    const rows = [
      addon("a", meta("1", "The Amélie!"), meta("2", "Spider-Man")),
    ];

    expect(ids("AMELIE", rows)).toEqual(["1"]);
    expect(ids("the amelie", rows)).toEqual(["1"]);
    expect(ids("spiderman", rows)).toEqual(["2"]);
    expect(ids("spider man", rows)).toEqual(["2"]);
  });

  test("a query that is nothing but punctuation matches nothing", () => {
    expect(ids("!!", [addon("a", meta("1", "Dune"))])).toEqual([]);
  });

  test("within a band the best position in any row wins, then the number of rows", () => {
    const rows = [
      addon("a", meta("lead-a", "Dune Lead"), meta("twice", "Dune Twice"), meta("once", "Dune Once")),
      addon("b", meta("lead-b", "Dune Other"), meta("twice", "Dune Twice")),
    ];

    // Both leads are first in a row, so the earlier row decides between them.
    expect(ids("dune", rows)).toEqual(["lead-a", "lead-b", "twice", "once"]);
  });

  test("a film and a series that tie put the film first, whichever row came first", () => {
    const rows = [
      tmdb(meta("tmdb:2", "Fargo", "series", "2014")),
      tmdb(meta("tmdb:1", "Fargo", "movie", "1996")),
    ];

    expect(ids("fargo", rows)).toEqual(["tmdb:1", "tmdb:2"]);
  });
});

describe("one card for one Title", () => {
  test("the same type and id from two Addons is one card", () => {
    const rows = [addon("a", meta("tt1", "Dune")), addon("b", meta("tt1", "Dune"))];

    const cards = rankBestMatches("dune", rows, []);
    expect(cards).toHaveLength(1);
    expect(cards[0]?.open.addon).toBe("a");
  });

  test("ids the Host links are one card, and the Addon's copy opens it", () => {
    const rows = [
      addon("a", meta("tt1", "Duna", "movie", null)),
      tmdb(meta("tmdb:9", "Dune", "movie", null)),
    ];
    const links = linkedIdsOf([
      { title: { type: "movie", id: "tmdb:9" }, aliases: ["tt1"] },
    ]);

    const cards = rankBestMatches("dune", rows, links);
    expect(cards).toHaveLength(1);
    expect(cards[0]?.open).toEqual({ addon: "a", meta: rows[0]?.metas[0] });
  });

  test("a link names one type only", () => {
    const rows = [addon("a", meta("tt1", "Dune", "series", null)), tmdb(meta("tmdb:9", "Dune", "movie", null))];
    const links = linkedIdsOf([{ title: { type: "movie", id: "tmdb:9" }, aliases: ["tt1"] }]);

    expect(rankBestMatches("dune", rows, links)).toHaveLength(2);
  });

  test("without a link the same type, name and year is one card", () => {
    const rows = [
      tmdb(meta("tmdb:9", "The Office", "series", "2005")),
      addon("a", meta("tt9", "Office", "series", "2005–2013")),
    ];

    const cards = rankBestMatches("office", rows, []);
    expect(cards).toHaveLength(1);
    expect(cards[0]?.open.addon).toBe("a");
  });

  test("a missing year or another type keeps them apart", () => {
    expect(
      ids("dune", [addon("a", meta("tt1", "Dune", "movie", null)), tmdb(meta("tmdb:1", "Dune"))]),
    ).toHaveLength(2);
    expect(
      ids("dune", [addon("a", meta("tt1", "Dune", "movie", null)), addon("b", meta("tt2", "Dune", "movie", null))]),
    ).toHaveLength(2);
    expect(
      ids("dune", [addon("a", meta("tt1", "Dune", "series")), tmdb(meta("tmdb:1", "Dune", "movie"))]),
    ).toHaveLength(2);
  });
});

describe("what is already shown does not move", () => {
  const first = () => rankBestMatches("dune", [addon("a", meta("tt2", "Dune Two"))], []);

  test("a later, better match goes at the end", () => {
    const shown = keepShown([], first());
    const later = rankBestMatches(
      "dune",
      [addon("a", meta("tt2", "Dune Two")), addon("b", meta("tt1", "Dune", "movie", "1984"))],
      [],
    );

    expect(keepShown(shown, later).map((card) => card.open.meta.id)).toEqual(["tt2", "tt1"]);
  });

  test("an answer that adds nothing gives back the same list", () => {
    const shown = keepShown([], first());

    expect(keepShown(shown, first())).toBe(shown);
    expect(keepShown(shown, [])).toBe(shown);
  });

  test("an Addon's late copy takes over the opening without moving or redrawing the card", () => {
    const shown = keepShown([], rankBestMatches("dune", [tmdb(meta("tmdb:1", "Dune"))], []));
    const later = rankBestMatches(
      "dune",
      [addon("a", meta("tt1", "Dune")), tmdb(meta("tmdb:1", "Dune"))],
      [],
    );
    const next = keepShown(shown, later);

    expect(next).toHaveLength(1);
    expect(next[0]?.key).toBe(shown[0]?.key);
    expect(next[0]?.meta).toBe(shown[0]?.meta);
    expect(next[0]?.open.addon).toBe("a");
  });

  test("it stops at ten", () => {
    const many = (prefix: string) =>
      addon(prefix, ...Array.from({ length: 8 }, (_, i) => meta(`${prefix}${i}`, `Dune ${prefix}${i}`)));
    const shown = keepShown([], rankBestMatches("dune", [many("a")], []));
    const next = keepShown(shown, rankBestMatches("dune", [many("a"), many("b")], []));

    expect(next).toHaveLength(BEST_MATCH_LIMIT);
    expect(next.slice(0, 8)).toEqual(shown);
  });
});

describe("two Titles of one source with the same name and year", () => {
  const item = (id: string) => ({
    id,
    type: "movie",
    name: "Twin",
    poster: null,
    posterShape: null,
    releaseInfo: "2020",
    imdbRating: null,
    genres: [],
    description: null,
  });
  const keys = (cards: readonly { key: string }[]) => cards.map((card) => card.key);

  test("are two cards, while an Addon's and TMDB's copy are one", () => {
    const addon = { addon: "a", metas: [item("tt1"), item("tt2")] };
    expect(keys(rankBestMatches("twin", [addon], []))).toEqual(["movie:tt1", "movie:tt2"]);

    const tmdb = { addon: null, metas: [item("tmdb:9")] };
    expect(
      keys(rankBestMatches("twin", [{ addon: "a", metas: [item("tt1")] }, tmdb], [])),
    ).toEqual(["movie:tt1"]);
  });

  test("are two cards when the second one answers later", () => {
    const shown = rankBestMatches("twin", [{ addon: "a", metas: [item("tt1")] }], []);
    const ranked = rankBestMatches("twin", [{ addon: "b", metas: [item("tt2")] }], []);
    expect(keys(keepShown(shown, ranked))).toEqual(["movie:tt1", "movie:tt2"]);
  });
});
