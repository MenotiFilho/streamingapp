import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { useState } from "react";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { CatalogSearchStore } from "../../core/catalogSearch";
import { FeedStore } from "../../core/feedStore";
import { HomeStore } from "../../core/homeStore";
import { Session } from "../../core/session";
import type { Action, AddonManifest, CatalogRow, MetaPreview, Snapshot } from "../../core/wire";
import { ScreenCovered, ShellContext, type ActionOutcome, type NewShellLevel, type ShellContextValue } from "../context";
import { decideMove } from "../focus";
import { readLevel } from "../layout";
import { MARQUEE_RULES } from "./frame";
import { PreviewDataProvider } from "../rehearsal/previewData";
import { MarqueeDestinationScreen } from "./MarqueeScreens";
import { MarqueeSearch } from "./MarqueeSearch";

let previousSkipAnimations: boolean | undefined;

beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});

afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations ?? false;
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const CINEMETA: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [{ name: "catalog", types: ["movie", "series"], idPrefixes: ["tt"] }],
  types: ["movie", "series"],
  catalogs: [
    {
      type: "movie",
      id: "top",
      name: "Movies",
      extra: [{ name: "search", isRequired: false, options: [] }],
    },
    {
      type: "series",
      id: "top",
      name: "Series",
      extra: [{ name: "search", isRequired: false, options: [] }],
    },
  ],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

function snapshotWith(tmdbHeld: boolean): Snapshot {
  return {
    revision: 1,
    profiles: [],
    openProfile: null,
    signInAgainToSwitch: false,
    playback: {
      state: "idle",
      autoplay: null,
      picture: "in_window",
      failure: null,
      nowPlaying: null,
      episode: null,
      position: null,
      duration: null,
      buffered: null,
      tracks: [],
      chapters: [],
      chapter: null,
      speed: null,
      volume: null,
      muted: null,
      subtitleDelay: null,
      stalled: false,
      torrent: null,
      crop: null,
      aspect: null,
      resolution: null,
      statistics: null,
    },
    preferences: {
      subtitleLanguages: [],
      audioLanguages: [],
      subtitleColor: "#FFFFFF",
      subtitleScale: 1,
      streamBuffer: { seconds: 300, megabytes: 512 },
      torrentCache: { megabytes: 2000 },
      upNextPlayback: "direct",
      autoplay: true,
      armEnabled: true,
      showAddonText: false,
      showCast: true,
      showMoreLikeThis: true,
    },
    addons: [CINEMETA],
    featuredCatalog: null,
    metadataSource: { chosen: null, inEffect: null, choices: [] },
    addonSync: {
      on: false,
      choiceOwed: false,
      running: false,
      failure: null,
      lastSynced: null,
      notices: [],
    },
    protection: { backend: "file", tmdbHeld, stremioHeld: false },
    continueWatching: [],
    watchProgress: [],
    devices: [],
    pairingCode: "----",
    address: null,
  };
}

function meta(id: string, name: string, type = "movie"): MetaPreview {
  return {
    id,
    type,
    name,
    poster: `https://images.test/${id}.jpg`,
    posterShape: "poster",
    background: null,
    releaseInfo: "2012",
    imdbRating: "7.2",
    genres: ["Action"],
    description: null,
  };
}

const MOVIE_CATALOG_ROW: CatalogRow = {
  addon: "cinemeta",
  type: "movie",
  id: "top",
  name: "Movies",
  sent: 1,
  metas: [meta("tt1392170", "The Hunger Games", "movie")],
  failure: null,
};

const EMPTY_SERIES_CATALOG_ROW: CatalogRow = {
  addon: "cinemeta",
  type: "series",
  id: "top",
  name: "Series",
  sent: 0,
  metas: [],
  failure: null,
};

function renderSearch({
  snapshot = snapshotWith(true),
  ask,
  preview = false,
  node = <MarqueeSearch />,
}: {
  snapshot?: Snapshot | null;
  ask?: (action: Action) => Promise<ActionOutcome>;
  preview?: boolean;
  node?: React.ReactNode;
} = {}) {
  const pushed: NewShellLevel[] = [];
  const take = vi.fn(async (_action: Action) => null);
  const askMock = vi.fn(
    ask ??
      (async (action: Action): Promise<ActionOutcome> => {
        if (action.type === "search_catalogs") {
          return {
            response: {
              snapshots: [],
              answer: { catalogs: [MOVIE_CATALOG_ROW, EMPTY_SERIES_CATALOG_ROW] },
            },
            error: null,
          };
        }
        if (action.type === "search") {
          return {
            response: {
              snapshots: [],
              answer: {
                search: {
                  type: action.kind,
                  sent: 1,
                  metas: [
                    action.kind === "movie"
                      ? meta("tmdb:70160", "The Hunger Games", "movie")
                      : meta("tmdb:1396", "Breaking Bad", "series"),
                  ],
                  failure: null,
                },
              },
            },
            error: null,
          };
        }
        return { response: null, error: null };
      }),
  );

  const session = new Session({
    state: () => ({ kind: "ready", device: null }),
    onState: () => () => undefined,
    onSnapshot: () => () => undefined,
    onRevision: () => () => undefined,
    onStreams: () => () => undefined,
    snapshot: async () => snapshot ?? snapshotWith(true),
    dispatch: async () => ({ snapshots: [], answer: null }),
    close: () => undefined,
  });
  const wrappedSession = Object.assign(Object.create(Object.getPrototypeOf(session)), session, {
    feeds: new FeedStore(askMock),
    searchCatalogs: new CatalogSearchStore(askMock),
  }) as Session;

  const value: ShellContextValue = {
    session: wrappedSession,
    snapshot,
    error: null,
    destination: "search",
    chosenDestination: true,
    popover: null,
    pending: new Set(),
    choose: vi.fn(),
    push: vi.fn((level: NewShellLevel) => {
      pushed.push(level);
      return `level-${pushed.length}`;
    }),
    remove: vi.fn(),
    levelExists: vi.fn(() => true),
    pop: vi.fn(),
    back: vi.fn(),
    ask: askMock,
    take,
    hint: vi.fn(),
    home: new HomeStore(askMock),
    setIntentHandler: vi.fn(),
    setBaseIntentHandler: vi.fn(() => () => {}),
  };

  const view = render(
    <PreviewDataProvider value={preview}>
      <ShellContext.Provider value={value}>{node}</ShellContext.Provider>
    </PreviewDataProvider>,
  );

  return {
    container: view.container,
    askMock,
    take,
    actions: () => askMock.mock.calls.map(([action]) => action),
  };
}

describe("Marquee Search boundary contracts", () => {
  it("mounts via MarqueeDestinationScreen and queries Addons' searchable Catalogs and TMDB together", async () => {
    const { actions, take } = renderSearch({
      node: <MarqueeDestinationScreen destination="search" />,
    });

    expect(screen.getByTestId("search-prompt")).toBeInTheDocument();
    const input = screen.getByLabelText("Search for a Title");
    fireEvent.change(input, { target: { value: "hunger games" } });
    fireEvent.submit(screen.getByRole("search", { name: "Search" }));

    expect(await screen.findByTestId("search-card-cinemeta-tt1392170")).toBeInTheDocument();
    expect(await screen.findByTestId("search-card-movie-tmdb:70160")).toBeInTheDocument();
    expect(await screen.findByTestId("search-card-series-tmdb:1396")).toBeInTheDocument();

    expect(actions()).toContainEqual({ type: "search_catalogs", query: "hunger games" });
    expect(actions()).toContainEqual({
      type: "search",
      query: "hunger games",
      kind: "movie",
      page: 1,
    });
    expect(actions()).toContainEqual({
      type: "search",
      query: "hunger games",
      kind: "series",
      page: 1,
    });

    // Empty catalog row keeps its row and explains why there are no cards.
    const emptySeriesRow = screen.getByTestId("search-row-cinemeta/series/top");
    expect(within(emptySeriesRow).getByText("No series match “hunger games”.")).toBeInTheDocument();

    // Pressing an Addon card sends open_title; pressing a TMDB card sends open_discovered_title.
    fireEvent.click(screen.getByTestId("search-card-cinemeta-tt1392170"));
    await waitFor(() =>
      expect(take).toHaveBeenCalledWith({
        type: "open_title",
        addon: "cinemeta",
        title: { type: "movie", id: "tt1392170" },
        preview: expect.objectContaining({ id: "tt1392170", type: "movie" }),
      }),
    );

    fireEvent.click(screen.getByTestId("search-card-movie-tmdb:70160"));
    await waitFor(() =>
      expect(take).toHaveBeenCalledWith({
        type: "open_discovered_title",
        key: { kind: "tmdb", id: 70160 },
        kind: "movie",
      }),
    );
  });

  it("ignores blank submits and offers retry when search_catalogs or a TMDB row fails", async () => {
    let catalogAttempt = 0;
    const { actions } = renderSearch({
      snapshot: snapshotWith(true),
      ask: async (action) => {
        if (action.type === "search_catalogs") {
          catalogAttempt += 1;
          if (catalogAttempt === 1) {
            return {
              response: null,
              error: { kind: "fetch", detail: "status 503" },
            };
          }
          return {
            response: { snapshots: [], answer: { catalogs: [MOVIE_CATALOG_ROW] } },
            error: null,
          };
        }
        return {
          response: {
            snapshots: [],
            answer: {
              search: {
                type: action.type === "search" ? action.kind : "movie",
                sent: 0,
                metas: [],
                failure: { kind: "tmdb", detail: "rate limited" },
              },
            },
          },
          error: null,
        };
      },
    });

    // Blank submit sends nothing.
    fireEvent.change(screen.getByLabelText("Search for a Title"), { target: { value: "   " } });
    fireEvent.submit(screen.getByRole("search", { name: "Search" }));
    expect(actions()).toEqual([]);

    fireEvent.change(screen.getByLabelText("Search for a Title"), { target: { value: "dune" } });
    fireEvent.submit(screen.getByRole("search", { name: "Search" }));

    const catalogsFailure = await screen.findByTestId("search-catalogs-failure");
    expect(catalogsFailure).toHaveTextContent("status 503");

    const movieRow = await screen.findByTestId("search-row-movie");
    expect(within(movieRow).getByText("TMDB did not answer")).toBeInTheDocument();

    fireEvent.click(within(catalogsFailure).getByRole("button", { name: "Search again" }));
    expect(await screen.findByTestId("search-card-cinemeta-tt1392170")).toBeInTheDocument();
  });

  it("draws TMDB's Movies row before Series, and a failed row leaves the other standing", async () => {
    renderSearch({
      ask: async (action) => {
        if (action.type !== "search") {
          return { response: { snapshots: [], answer: { catalogs: [] } }, error: null };
        }
        const failed = action.kind === "series";
        return {
          response: {
            snapshots: [],
            answer: {
              search: {
                type: action.kind,
                sent: failed ? 0 : 1,
                metas: failed ? [] : [meta("tmdb:70160", "The Hunger Games")],
                failure: failed ? { kind: "tmdb", detail: "status 429" } : null,
              },
            },
          },
          error: null,
        };
      },
    });
    search("hunger games");

    expect(
      await screen.findByTestId("search-card-movie-tmdb:70160"),
    ).toBeInTheDocument();
    const series = await screen.findByTestId("search-row-series");
    expect(series).toHaveTextContent("status 429");
    expect(within(series).getByRole("button", { name: "Try again" })).toBeEnabled();
    expect(
      screen.getAllByTestId(/^search-row-(movie|series)$/).map((row) => row.dataset.testid),
    ).toEqual(["search-row-movie", "search-row-series"]);
  });

  it("keeps a failing Catalog on its own row and searches again from it", async () => {
    const { actions } = renderSearch({
      snapshot: snapshotWith(true),
      ask: async () => ({
        response: {
          snapshots: [],
          answer: {
            catalogs: [
              MOVIE_CATALOG_ROW,
              {
                ...EMPTY_SERIES_CATALOG_ROW,
                failure: { kind: "fetch", detail: "the Addon answered with status 503" },
              },
            ],
          },
        },
        error: null,
      }),
    });
    search("hunger games");

    expect(
      await screen.findByTestId("search-card-cinemeta-tt1392170"),
    ).toBeInTheDocument();
    const failed = screen.getByTestId("search-row-cinemeta/series/top");
    expect(failed).toHaveTextContent("status 503");

    fireEvent.click(within(failed).getByRole("button", { name: "Search again" }));
    await waitFor(() =>
      expect(actions().filter((action) => action.type === "search_catalogs")).toHaveLength(2),
    );
  });

  it("keeps a refused search's words in the field to correct", async () => {
    renderSearch({
      snapshot: snapshotWith(true),
      ask: async () => ({
        response: null,
        error: { kind: "fetch", detail: "the Addon answered with status 503" },
      }),
    });
    search("hunger games");

    expect(await screen.findByTestId("search-catalogs-failure")).toHaveTextContent(
      "The Host could not fetch that Addon: the Addon answered with status 503.",
    );
    expect(screen.getByLabelText("Search for a Title")).toHaveValue("hunger games");
  });

  it("searches only the Catalogs on the rehearsal, even with a TMDB key held", async () => {
    const { actions } = renderSearch({ preview: true, snapshot: snapshotWith(true) });
    search("hunger games");

    expect(
      await screen.findByTestId("search-card-cinemeta-tt1392170"),
    ).toBeInTheDocument();
    expect(actions()).toEqual([{ type: "search_catalogs", query: "hunger games" }]);
  });

  it("draws every card alike, a TMDB card no Addon could play included", async () => {
    renderSearch();
    search("hunger games");

    // CINEMETA declares no `stream` resource: nothing could play a TMDB Title,
    // and its card says nothing of it.
    expect(await screen.findByTestId("search-card-movie-tmdb:70160")).toHaveAccessibleName(
      "The Hunger Games",
    );
    expect(await screen.findByTestId("search-card-cinemeta-tt1392170")).toHaveAccessibleName(
      "The Hunger Games",
    );
  });

  it("titles two Catalogs of one name by their kinds", async () => {
    renderSearch({
      snapshot: snapshotWith(true),
      ask: async () => ({
        response: {
          snapshots: [],
          answer: {
            catalogs: [
              { ...MOVIE_CATALOG_ROW, name: "Popular" },
              { ...EMPTY_SERIES_CATALOG_ROW, name: "Popular" },
            ],
          },
        },
        error: null,
      }),
    });
    search("hunger games");

    await screen.findByTestId("search-card-cinemeta-tt1392170");
    expect(
      within(screen.getByTestId("search-catalogs"))
        .getAllByRole("heading", { level: 2 })
        .map((heading) => heading.textContent),
    ).toEqual(["Movies", "Series"]);
  });

  it("ends a TMDB row in More, stays busy while reading, ignores a second press, and leaves on an empty page", async () => {
    let release: (outcome: ActionOutcome) => void = () => undefined;
    const page = (kind: string, metas: MetaPreview[], sent = metas.length): ActionOutcome => ({
      response: {
        snapshots: [],
        answer: { search: { type: kind, sent, metas, failure: null } },
      },
      error: null,
    });
    const { container, actions } = renderSearch({
      ask: async (action) => {
        if (action.type !== "search") {
          return { response: { snapshots: [], answer: { catalogs: [] } }, error: null };
        }
        if (action.page > 1) {
          return new Promise<ActionOutcome>((resolve) => {
            release = resolve;
          });
        }
        return page(
          action.kind,
          action.kind === "movie" ? [meta("tmdb:70160", "The Hunger Games")] : [],
          20,
        );
      },
    });
    search("hunger games");
    await screen.findByTestId("search-card-movie-tmdb:70160");

    const order = (row: string) =>
      readLevel(container, {}).elements[`search-row:${row}`]?.map(
        (element) => element.getAttribute("data-testid") ?? element.textContent,
      );
    expect(order("movie")).toEqual(["search-card-movie-tmdb:70160", "more-card-movie"]);
    // An empty row shows no More card.
    expect(order("series")).toBeUndefined();
    expect(screen.queryByRole("button", { name: "Read on" })).toBeNull();

    const more = within(screen.getByTestId("search-row-movie")).getByTestId("more-card-movie");
    act(() => more.focus());
    fireEvent.click(more);
    expect(more).toBeInTheDocument();
    expect(more).toHaveAttribute("aria-busy", "true");
    expect(more).toHaveTextContent("Reading…");
    expect(document.activeElement).toBe(more);
    fireEvent.click(more);
    expect(
      actions().filter((action) => action.type === "search" && action.page === 2),
    ).toHaveLength(1);

    await act(async () => release(page("movie", [meta("tmdb:101299", "Catching Fire")])));

    expect(order("movie")).toEqual([
      "search-card-movie-tmdb:70160",
      "search-card-movie-tmdb:101299",
      "more-card-movie",
    ]);

    act(() => more.focus());
    fireEvent.click(more);
    await act(async () => release(page("movie", [], 0)));
    expect(order("movie")).toEqual([
      "search-card-movie-tmdb:70160",
      "search-card-movie-tmdb:101299",
    ]);
  });
});

describe("Marquee Search as you type", () => {
  it("searches after the pause, and the results leave focus in the field", async () => {
    const { actions } = renderSearch();
    const field = screen.getByLabelText("Search for a Title");
    act(() => field.focus());
    fireEvent.change(field, { target: { value: "hunger games" } });
    expect(actions()).toEqual([]);

    expect(await screen.findByTestId("search-card-movie-tmdb:70160")).toBeInTheDocument();
    expect(document.activeElement).toBe(field);
  });

  it("does not search in the middle of a composition", () => {
    vi.useFakeTimers();
    const { actions } = renderSearch();
    const field = screen.getByLabelText("Search for a Title");
    fireEvent.compositionStart(field);
    fireEvent.compositionUpdate(field, { data: "に" });
    fireEvent.change(field, { target: { value: "に" } });
    act(() => void vi.advanceTimersByTime(1000));
    expect(actions()).toEqual([]);

    fireEvent.compositionEnd(field, { data: "に" });
    act(() => void vi.advanceTimersByTime(1000));
    expect(actions()).toContainEqual({ type: "search_catalogs", query: "に" });
    vi.useRealTimers();
  });

  it("drops a waiting search when a level covers the screen", () => {
    vi.useFakeTimers();
    let cover: (covered: boolean) => void = () => undefined;
    function Covered() {
      const [covered, setCovered] = useState(false);
      cover = setCovered;
      return (
        <ScreenCovered.Provider value={covered}>
          <MarqueeSearch />
        </ScreenCovered.Provider>
      );
    }
    const { actions } = renderSearch({ node: <Covered /> });
    fireEvent.change(screen.getByLabelText("Search for a Title"), { target: { value: "dune" } });
    act(() => cover(true));
    act(() => void vi.advanceTimersByTime(1000));
    act(() => cover(false));
    act(() => void vi.advanceTimersByTime(1000));
    expect(actions()).toEqual([]);
    vi.useRealTimers();
  });
});

function search(query: string) {
  fireEvent.change(screen.getByLabelText("Search for a Title"), { target: { value: query } });
  fireEvent.submit(screen.getByRole("search", { name: "Search" }));
}

describe("Marquee Search's Best match row", () => {
  const catalogs = (...rows: CatalogRow[]): ActionOutcome => ({
    response: { snapshots: [], answer: { catalogs: rows } },
    error: null,
  });
  const feed = (kind: string, metas: MetaPreview[]): ActionOutcome => ({
    response: {
      snapshots: [],
      answer: { search: { type: kind, sent: metas.length, metas, failure: null } },
    },
    error: null,
  });
  const bestCards = () =>
    within(screen.getByTestId("search-row-best-match"))
      .getAllByRole("button")
      .map((card) => card.dataset.testid);

  it("shows one card per Title after a wait, and only appends when a slow answer lands", async () => {
    vi.useFakeTimers();
    try {
      let release: (outcome: ActionOutcome) => void = () => undefined;
      const slow = new Promise<ActionOutcome>((resolve) => {
        release = resolve;
      });
      const { take } = renderSearch({
        ask: async (action) => {
          if (action.type === "search_catalogs") {
            return slow;
          }
          if (action.type !== "search") {
            return { response: null, error: null };
          }
          return feed(
            action.kind,
            action.kind === "movie" ? [meta("tmdb:1", "Dune Part Two")] : [],
          );
        },
      });
      search("dune");

      await act(() => vi.advanceTimersByTimeAsync(1400));
      expect(screen.queryByTestId("search-row-best-match")).toBeNull();
      await act(() => vi.advanceTimersByTimeAsync(200));
      expect(bestCards()).toEqual(["best-match-card-movie:tmdb:1"]);

      release(
        catalogs({
          ...MOVIE_CATALOG_ROW,
          metas: [meta("tt1", "Dune"), meta("tt2", "Dune Part Two")],
        }),
      );
      await act(() => vi.advanceTimersByTimeAsync(0));

      // The exact name is better, and still goes after what was already there.
      expect(bestCards()).toEqual([
        "best-match-card-movie:tmdb:1",
        "best-match-card-movie:tt1",
      ]);

      fireEvent.click(screen.getByTestId("best-match-card-movie:tmdb:1"));
      expect(take).toHaveBeenCalledWith(
        expect.objectContaining({ type: "open_title", addon: "cinemeta" }),
      );
    } finally {
      vi.useRealTimers();
    }
  });

  it("is where Down from the field lands, on its first card", async () => {
    const { container } = renderSearch();
    search("hunger games");
    await screen.findByTestId("search-row-best-match");

    const root = container.firstElementChild as HTMLElement;
    const order = Array.from(root.querySelectorAll("[data-region], [data-focusable]"));
    const measure = (element: Element) => ({
      x: 0,
      // The field and its clear button share a line; the rows follow in order.
      y: element.closest('[role="search"]') ? 0 : order.indexOf(element) * 100,
      w: 100,
      h: 50,
    });
    const { layout, elements } = readLevel(root, {}, measure);
    const [fieldRegion, field] = Object.entries(elements).find(
      ([, items]) => items[0] === screen.getByLabelText("Search for a Title"),
    ) ?? ["", []];
    expect(field.length).toBeGreaterThan(0);

    const moved = decideMove(layout, { regionId: fieldRegion, index: 0 }, "down", MARQUEE_RULES);
    expect(moved.kind === "blocked" ? null : elements[moved.regionId]?.[moved.index])
      .toBe(screen.getByTestId("best-match-card-movie:tt1392170"));
  });

  it("draws no row when nothing matches by name", async () => {
    renderSearch();
    search("arrakis");

    await screen.findByTestId("search-card-series-tmdb:1396");
    expect(screen.queryByTestId("search-row-best-match")).toBeNull();
  });
});
