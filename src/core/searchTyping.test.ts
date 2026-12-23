import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import { searchFeedKey, searchReads } from "./search";
import { SEARCH_PAUSE_MS } from "./searchTyping";
import { Session } from "./session";
import type { Action, Response } from "./wire";

type Held = { action: Action; resolve: (r: Response) => void; reject: (e: unknown) => void };

/** A Session over a door that holds every answer until the test gives it. */
function room() {
  const held: Held[] = [];
  const session = new Session({
    state: () => ({ kind: "ready", device: null }),
    onState: () => () => undefined,
    onSnapshot: () => () => undefined,
    onRevision: () => () => undefined,
    onStreams: () => () => undefined,
    snapshot: () => new Promise<never>(() => undefined),
    dispatch: (action: Action) =>
      new Promise<Response>((resolve, reject) => held.push({ action, resolve, reject })),
    close: () => undefined,
  });
  const asked: string[] = [];
  session.searchView.subscribe(() => {
    const { query } = session.searchView.get();
    if (query !== null && query !== asked[asked.length - 1]) {
      asked.push(query);
    }
  });
  return { session, typing: session.searchTyping, held, asked };
}

const query = (session: Session) => session.searchView.get().query;

/** Ask what a screen asks for the committed query. */
function read(session: Session) {
  const committed = query(session)!;
  session.searchCatalogs.search(committed);
  for (const feed of searchReads(committed)) {
    session.feeds.read(feed.key, feed.first, feed.next);
  }
}

const catalogs: Response = { snapshots: [], answer: { catalogs: [] } };

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

describe("the pause", () => {
  test("asks once, after the last keystroke has rested", () => {
    const { session, typing, asked } = room();
    typing.type("du");
    vi.advanceTimersByTime(SEARCH_PAUSE_MS - 1);
    typing.type("dune ");
    vi.advanceTimersByTime(SEARCH_PAUSE_MS - 1);
    expect(query(session)).toBeNull();
    expect(session.searchView.get().draft).toBe("dune ");

    vi.advanceTimersByTime(1);
    expect(asked).toEqual(["dune"]);
  });

  test("Enter asks at once, and the pause that follows asks nothing more", () => {
    const { session, typing, asked } = room();
    typing.type("dune");
    typing.submit();
    expect(query(session)).toBe("dune");
    expect(vi.getTimerCount()).toBe(0);
    expect(asked).toEqual(["dune"]);
  });

  test("an emptied or blank field cancels what waits and returns to the opening state", () => {
    const { session, typing, asked } = room();
    typing.type("dune");
    typing.submit();
    typing.type("dunes");
    typing.type("   ");
    expect(query(session)).toBeNull();
    vi.advanceTimersByTime(SEARCH_PAUSE_MS);
    typing.submit();
    expect(asked).toEqual(["dune"]);
  });

  test("a lone Latin letter or digit waits for Enter; a single CJK character runs", () => {
    for (const lone of ["d", "é", "7"]) {
      const { session, typing } = room();
      typing.type(lone);
      vi.advanceTimersByTime(SEARCH_PAUSE_MS);
      expect(query(session)).toBeNull();
      typing.submit();
      expect(query(session)).toBe(lone);
    }
    const { session, typing } = room();
    typing.type("龍");
    vi.advanceTimersByTime(SEARCH_PAUSE_MS);
    expect(query(session)).toBe("龍");
  });
});

describe("a composition", () => {
  test("of anything but Latin letters holds both the pause and Enter until it ends", () => {
    const { session, typing } = room();
    for (const composing of ["に", "´"]) {
      typing.compose(composing);
      typing.type(`ab${composing}`);
      typing.submit();
      vi.advanceTimersByTime(SEARCH_PAUSE_MS);
      expect(query(session)).toBeNull();
    }
    typing.compose(null);
    typing.type("abに");
    vi.advanceTimersByTime(SEARCH_PAUSE_MS);
    expect(query(session)).toBe("abに");
  });

  test("of Latin letters, a phone keyboard's word, holds nothing", () => {
    const { session, typing } = room();
    typing.compose("duné2");
    typing.type("duné2");
    vi.advanceTimersByTime(SEARCH_PAUSE_MS);
    expect(query(session)).toBe("duné2");
  });
});

describe("leaving the field", () => {
  test("drops what waits, and a screen that comes back waits for it again", () => {
    const { session, typing } = room();
    typing.type("dune");
    typing.leave();
    vi.advanceTimersByTime(SEARCH_PAUSE_MS);
    expect(query(session)).toBeNull();

    typing.resume();
    vi.advanceTimersByTime(SEARCH_PAUSE_MS);
    expect(query(session)).toBe("dune");
  });
});

describe("Enter on a query that already ran", () => {
  test("asks nothing while it has answered", async () => {
    const { session, typing, held } = room();
    typing.type("dune");
    typing.submit();
    read(session);
    held[0]!.resolve(catalogs);
    await vi.advanceTimersByTimeAsync(0);
    const before = held.length;
    typing.submit();
    expect(held).toHaveLength(before);
  });

  test("asks the failed parts again, and only those", async () => {
    const { session, typing, held } = room();
    typing.type("dune");
    typing.submit();
    read(session);
    held[0]!.reject({ kind: "fetch", detail: "503" });
    held[1]!.reject({ kind: "tmdb", detail: "429" });
    held[2]!.resolve({
      snapshots: [],
      answer: { search: { type: "series", sent: 0, metas: [], failure: null } },
    });
    await vi.advanceTimersByTimeAsync(0);

    typing.submit();
    expect(held.slice(3).map((h) => h.action)).toEqual([
      { type: "search_catalogs", query: "dune" },
      { type: "search", query: "dune", kind: "movie", page: 1 },
    ]);
  });
});

test("a late answer, or a late error, to an older query is never the one drawn", async () => {
  const { session, typing, held } = room();
  typing.type("du");
  vi.advanceTimersByTime(SEARCH_PAUSE_MS);
  read(session);
  typing.type("dune");
  vi.advanceTimersByTime(SEARCH_PAUSE_MS);
  read(session);

  held[3]!.resolve(catalogs);
  await vi.advanceTimersByTimeAsync(0);
  held[0]!.reject({ kind: "fetch", detail: "503" });
  held[1]!.reject({ kind: "tmdb", detail: "429" });
  await vi.advanceTimersByTimeAsync(0);

  const drawn = query(session)!;
  expect(drawn).toBe("dune");
  expect(session.searchCatalogs.answer(drawn)).toEqual({ rows: [], failure: null });
  expect(session.feeds.feed(searchFeedKey(drawn, "movie")).failure).toBeNull();
  expect(session.getState().error).toBeNull();
});

test("the Session keeps the rows of its latest queries only", async () => {
  const { session, typing, held } = room();
  for (let index = 0; index <= 20; index += 1) {
    typing.type(`query ${index}`);
    typing.submit();
    read(session);
  }
  for (const { action, resolve } of held) {
    resolve(action.type === "search_catalogs" ? catalogs : { snapshots: [], answer: null });
  }
  await vi.advanceTimersByTimeAsync(0);

  typing.type("query 21");
  typing.submit();
  expect(session.searchCatalogs.answer("query 1").rows).toBeNull();
  expect(session.feeds.getSnapshot().rows.has(searchFeedKey("query 1", "movie"))).toBe(false);
  expect(session.searchCatalogs.answer("query 2").rows).toEqual([]);
});
