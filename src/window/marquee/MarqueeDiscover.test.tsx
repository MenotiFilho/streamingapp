import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { HomeStore } from "../../core/homeStore";
import type { Intent } from "../../core/input";
import { Session } from "../../core/session";
import type { Action, MetaPreview, Snapshot } from "../../core/wire";
import { ShellContext, type ActionOutcome, type NewShellLevel, type ShellContextValue } from "../context";
import { rightOf } from "../gridMove.testing";
import { readLevel } from "../layout";
import { PreviewDataProvider } from "../rehearsal/previewData";
import { MarqueeDiscover } from "./MarqueeDiscover";
import { MarqueeEntry } from "./MarqueeEntry";
import { MarqueeDestinationScreen } from "./MarqueeScreens";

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
  Reflect.deleteProperty(navigator, "getGamepads");
});

/** A standard-mapping pad jsdom's `useGamepad` can poll, with every button up. */
function fakePad() {
  const buttons = Array.from({ length: 16 }, () => ({ pressed: false }));
  const pad = { connected: true, mapping: "standard", buttons, axes: [] as number[] };
  Object.defineProperty(navigator, "getGamepads", {
    configurable: true,
    value: () => [pad],
  });
  return buttons;
}

const BASE_SNAPSHOT: Snapshot = {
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
  addons: [],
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
  protection: { backend: "file", tmdbHeld: true, stremioHeld: false },
  continueWatching: [],
  watchProgress: [],
  devices: [],
  pairingCode: "----",
  address: null,
};

function meta(id: string, name: string, type = "movie"): MetaPreview {
  return {
    id,
    type,
    name,
    poster: `https://images.test/${id}.jpg`,
    posterShape: "poster",
    background: null,
    releaseInfo: "2025",
    imdbRating: "8.1",
    genres: ["Drama"],
    description: `${name} synopsis.`,
  };
}

function discoverOutcome(kind: string, metas: MetaPreview[]): ActionOutcome {
  return {
    response: {
      snapshots: [],
      answer: { discover: [{ type: kind, sent: metas.length, metas, failure: null }] },
    },
    error: null,
  };
}

function renderDiscover({
  snapshot = BASE_SNAPSHOT,
  ask,
  preview = false,
  node = <MarqueeDiscover />,
  session: held,
}: {
  snapshot?: Snapshot | null;
  ask?: (action: Action) => Promise<ActionOutcome>;
  preview?: boolean;
  node?: React.ReactNode;
  /** A Session from an earlier render, as the shell keeps across destinations. */
  session?: Session;
} = {}) {
  const pushed: NewShellLevel[] = [];
  const choose = vi.fn();
  const take = vi.fn(async (_action: Action) => null);
  const askMock = vi.fn(
    ask ??
      (async (action: Action) => {
        if (action.type === "discover") {
          if (action.page > 1) {
            return discoverOutcome(action.kind, []);
          }
          return discoverOutcome(action.kind, [
            meta(
              action.kind === "series" ? "tmdb:1396" : "tmdb:603",
              action.kind === "series" ? "Breaking Bad" : "The Matrix",
              action.kind,
            ),
          ]);
        }
        if (action.type === "browse_catalog") {
          return {
            response: {
              snapshots: [],
              answer: {
                catalogs: [
                  {
                    addon: "cinemeta",
                    type: action.catalog.type,
                    id: action.catalog.id,
                    name: "Popular",
                    sent: 1,
                    metas: [meta("tt0133093", "The Matrix", action.catalog.type)],
                    failure: null,
                  },
                ],
              },
            },
            error: null,
          } satisfies ActionOutcome;
        }
        return { response: null, error: null } satisfies ActionOutcome;
      }),
  );

  let registeredIntent: ((intent: Intent) => boolean) | null = null;
  const session = new Session({
    state: () => ({ kind: "ready", device: null }),
    onState: () => () => undefined,
    onSnapshot: () => () => undefined,
    onRevision: () => () => undefined,
    onStreams: () => () => undefined,
    snapshot: async () => snapshot ?? BASE_SNAPSHOT,
    dispatch: async () => ({ snapshots: [], answer: null }),
    close: () => undefined,
  });
  // Route Session stores through askMock so FeedStore records calls on askMock.
  const wrappedSession = Object.assign(Object.create(Object.getPrototypeOf(session)), session, {
    feeds: new (session.feeds.constructor as new (ask: typeof askMock) => typeof session.feeds)(
      askMock,
    ),
  }) as Session;
  const shared = held ?? wrappedSession;

  const value: ShellContextValue = {
    session: shared,
    snapshot,
    error: null,
    destination: "discover",
    chosenDestination: true,
    popover: null,
    pending: new Set(),
    choose,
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
    setBaseIntentHandler: vi.fn((handler) => {
      registeredIntent = handler as typeof registeredIntent;
      return () => {
        if (registeredIntent === handler) {
          registeredIntent = null;
        }
      };
    }),
  };

  const tree = (next: Snapshot | null) => (
    <PreviewDataProvider value={preview}>
      <ShellContext.Provider value={{ ...value, snapshot: next }}>{node}</ShellContext.Provider>
    </PreviewDataProvider>
  );
  const view = render(tree(snapshot));

  return {
    session: shared,
    unmount: view.unmount,
    rerender: (next: Snapshot | null) => view.rerender(tree(next)),
    askMock,
    choose,
    pushed,
    take,
    sendIntent: (intent: Intent) => (registeredIntent ? registeredIntent(intent) : false),
    actions: () => askMock.mock.calls.map(([action]) => action),
  };
}

describe("Marquee Discover boundary contracts", () => {
  it("mounts via MarqueeDestinationScreen and asks single-kind Movies with Sort on load", async () => {
    const { actions, take } = renderDiscover({
      node: <MarqueeDestinationScreen destination="discover" />,
    });

    const card = await screen.findByTestId("discover-card-tmdb:603");
    expect(card).toBeInTheDocument();
    expect(actions()[0]).toEqual({
      type: "discover",
      kind: "movie",
      page: 1,
      sort: "popularity.desc",
    });

    fireEvent.click(card);
    await waitFor(() =>
      expect(take).toHaveBeenCalledWith({
        type: "open_discovered_title",
        key: { kind: "tmdb", id: 603 },
        kind: "movie",
      }),
    );
  });

  it("switches Type, Genre, and Sort dropdowns and passes updated filters to discover", async () => {
    const { actions } = renderDiscover();
    await screen.findByTestId("discover-card-tmdb:603");

    // Pick Genre -> Science Fiction (878)
    fireEvent.click(screen.getByRole("button", { name: "Genre: All genres" }));
    fireEvent.click(screen.getByRole("option", { name: "Science Fiction" }));
    await waitFor(() =>
      expect(actions()).toContainEqual({
        type: "discover",
        kind: "movie",
        page: 1,
        genre: 878,
        sort: "popularity.desc",
      }),
    );

    // Pick Sort -> Highest rated (vote_average.desc)
    fireEvent.click(screen.getByRole("button", { name: "Sort: Most popular" }));
    fireEvent.click(screen.getByRole("option", { name: "Highest rated" }));
    await waitFor(() =>
      expect(actions()).toContainEqual({
        type: "discover",
        kind: "movie",
        page: 1,
        genre: 878,
        sort: "vote_average.desc",
      }),
    );

    // Switch Type -> Series: Science Fiction is movie-only so Genre resets to All genres;
    // Sort stays Highest rated (vote_average.desc).
    fireEvent.click(screen.getByRole("button", { name: "Type: Movies" }));
    fireEvent.click(screen.getByRole("option", { name: "Series" }));
    expect(await screen.findByTestId("discover-card-tmdb:1396")).toBeInTheDocument();
    expect(actions()).toContainEqual({
      type: "discover",
      kind: "series",
      page: 1,
      sort: "vote_average.desc",
    });
    expect(screen.getByRole("button", { name: "Genre: All genres" })).toBeInTheDocument();
  });

  it("closes an open dropdown menu on Back and returns focus to its pill", async () => {
    const { sendIntent } = renderDiscover();
    await screen.findByTestId("discover-card-tmdb:603");

    const genreTrigger = screen.getByRole("button", { name: "Genre: All genres" });
    fireEvent.click(genreTrigger);
    expect(screen.getByRole("listbox", { name: "Genre" })).toBeInTheDocument();
    expect(screen.getByTestId("discover-menu-dim")).toBeInTheDocument();

    // Horizontal intent is trapped while the menu is open; Down moves inside options.
    expect(sendIntent("right")).toBe(true);
    expect(sendIntent("down")).toBe(true);
    expect(document.activeElement).toBe(screen.getByRole("option", { name: "Action" }));

    act(() => {
      expect(sendIntent("back")).toBe(true);
    });

    await waitFor(() => expect(screen.queryByRole("listbox")).not.toBeInTheDocument());
    expect(document.activeElement).toBe(genreTrigger);
    // With no menu down, Back is the shell's.
    expect(sendIntent("back")).toBe(false);
  });

  it("stays on Discover when the pad's Back closes an open menu", async () => {
    const buttons = fakePad();
    const snapshot = BASE_SNAPSHOT;
    render(
      <MarqueeEntry
        client={{
          state: () => ({ kind: "ready", device: null }),
          onState: () => () => undefined,
          onSnapshot: () => () => undefined,
          onRevision: () => () => undefined,
          onStreams: () => () => undefined,
          snapshot: async () => snapshot,
          dispatch: async (action) =>
            action.type === "discover"
              ? discoverOutcome(action.kind, [meta("tmdb:603", "The Matrix")]).response!
              : { snapshots: [], answer: null },
          close: () => undefined,
        }}
      />,
    );

    const nav = screen.getByRole("navigation", { name: "Destinations" });
    fireEvent.click(within(nav).getByRole("button", { name: "Discover" }));
    fireEvent.click(await screen.findByRole("button", { name: "Genre: All genres" }));
    expect(screen.getByRole("listbox", { name: "Genre" })).toBeInTheDocument();

    buttons[1]!.pressed = true;

    await waitFor(() => expect(screen.queryByRole("listbox")).not.toBeInTheDocument());
    expect(screen.getByTestId("discover-screen")).toBeInTheDocument();
    expect(document.activeElement).toBe(
      screen.getByRole("button", { name: "Genre: All genres" }),
    );
  });

  it("draws a card no Addon could play like any other, and opens it", async () => {
    const { take } = renderDiscover();
    const card = await screen.findByRole("button", { name: "The Matrix" });
    fireEvent.click(card);
    await waitFor(() =>
      expect(take).toHaveBeenCalledWith(
        expect.objectContaining({ type: "open_discovered_title" }),
      ),
    );
  });

  it("reads the grid's lines as one, Right ending on the last card", async () => {
    renderDiscover({
      ask: async () =>
        discoverOutcome("movie", [
          meta("tmdb:603", "The Matrix"),
          meta("tmdb:604", "The Matrix Reloaded"),
        ]),
    });
    const head = await screen.findByTestId("discover-card-tmdb:603");
    const tail = screen.getByTestId("discover-card-tmdb:604");

    expect(rightOf(head)).toBe(tail);
    expect(rightOf(tail)).toBeNull();
  });

  it("keeps Type, Genre and Sort in the Session across destination changes", async () => {
    const first = renderDiscover();
    await screen.findByTestId("discover-card-tmdb:603");
    fireEvent.click(screen.getByRole("button", { name: "Type: Movies" }));
    fireEvent.click(screen.getByRole("option", { name: "Series" }));
    fireEvent.click(screen.getByRole("button", { name: "Genre: All genres" }));
    fireEvent.click(screen.getByRole("option", { name: "Kids" }));
    fireEvent.click(screen.getByRole("button", { name: "Sort: Most popular" }));
    fireEvent.click(screen.getByRole("option", { name: "Newest" }));
    await screen.findByTestId("discover-card-tmdb:1396");
    first.unmount();

    renderDiscover({ session: first.session });

    expect(screen.getByRole("button", { name: "Type: Series" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Genre: Kids" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Sort: Newest" })).toBeInTheDocument();
    expect(screen.getByTestId("discover-card-tmdb:1396")).toBeInTheDocument();
  });

  it("offers Read on when a page brought no readable card", async () => {
    const { actions } = renderDiscover({
      ask: async (action) => {
        if (action.type === "discover" && action.page === 1) {
          return {
            response: {
              snapshots: [],
              answer: { discover: [{ type: "movie", sent: 20, metas: [], failure: null }] },
            },
            error: null,
          };
        }
        return discoverOutcome("movie", [meta("tmdb:603", "The Matrix")]);
      },
    });

    fireEvent.click(await screen.findByRole("button", { name: "Read on" }));

    expect(await screen.findByTestId("discover-card-tmdb:603")).toBeInTheDocument();
    expect(actions()).toContainEqual(expect.objectContaining({ type: "discover", page: 2 }));
  });

  it("pages on from focus when the grid arrives after the screen mounted", async () => {
    // Every card sits far below the fold, so only the focus listener can ask.
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
      bottom: 100_000,
    } as DOMRect);
    const { actions, rerender } = renderDiscover({ snapshot: null });
    rerender(BASE_SNAPSHOT);
    const card = await screen.findByTestId("discover-card-tmdb:603");
    expect(actions()).toHaveLength(1);

    act(() => card.focus());

    await waitFor(() =>
      expect(actions()).toContainEqual(expect.objectContaining({ type: "discover", page: 2 })),
    );
  });

  it("asks the next page from the grid's end and keeps the cards already read", async () => {
    // Every card sits far below the fold, so focus is what reads on.
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
      bottom: 100_000,
    } as DOMRect);
    const { actions } = renderDiscover({
      ask: async (action) => {
        if (action.type !== "discover") {
          return { response: null, error: null };
        }
        if (action.page === 1) {
          return discoverOutcome(action.kind, [meta("tmdb:603", "The Matrix")]);
        }
        return discoverOutcome(
          action.kind,
          action.page === 2 ? [meta("tmdb:604", "The Matrix Reloaded")] : [],
        );
      },
    });
    const card = await screen.findByTestId("discover-card-tmdb:603");

    act(() => card.focus());

    expect(await screen.findByTestId("discover-card-tmdb:604")).toBeInTheDocument();
    expect(screen.getByTestId("discover-card-tmdb:603")).toBeInTheDocument();
    expect(actions()).toContainEqual(expect.objectContaining({ type: "discover", page: 2 }));
  });

  it("on the rehearsal, asks the preview Addon's Catalog by genre name and opens its card", async () => {
    const { actions, take } = renderDiscover({ preview: true });
    const card = await screen.findByTestId("discover-card-tt0133093");
    expect(actions()).toContainEqual({
      type: "browse_catalog",
      addon: "cinemeta",
      catalog: { type: "movie", id: "top" },
      extra: [],
    });

    fireEvent.click(card);
    await waitFor(() =>
      expect(take).toHaveBeenCalledWith({
        type: "open_title",
        addon: "cinemeta",
        title: { type: "movie", id: "tt0133093" },
        preview: expect.objectContaining({ id: "tt0133093", type: "movie" }),
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Genre: All genres" }));
    fireEvent.click(screen.getByRole("option", { name: "Action" }));
    await waitFor(() =>
      expect(actions()).toContainEqual({
        type: "browse_catalog",
        addon: "cinemeta",
        catalog: { type: "movie", id: "top" },
        extra: [{ name: "genre", value: "Action" }],
      }),
    );
    expect(actions().some((action) => action.type === "discover")).toBe(false);
  });

  it("renders inline failure with Try again and retries the failed page", async () => {
    let calls = 0;
    const { actions } = renderDiscover({
      ask: async (action) => {
        calls += 1;
        if (calls === 1) {
          return {
            response: null,
            error: { kind: "tmdb", detail: "status 503" },
          };
        }
        if (action.type === "discover" && action.page > 1) {
          return discoverOutcome(action.kind, []);
        }
        return discoverOutcome(action.type === "discover" ? action.kind : "movie", [
          meta("tmdb:603", "The Matrix"),
        ]);
      },
    });

    const failure = await screen.findByTestId("discover-failure");
    expect(failure).toHaveTextContent("status 503");

    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("discover-card-tmdb:603")).toBeInTheDocument();
    expect(actions().filter((action) => action.type === "discover" && action.page === 1)).toHaveLength(2);
  });
});

const SOURCE = "org.example.reel";
const PAGED = { name: "skip", isRequired: false, options: [] };
const genre = (options: string[], isRequired = false) => ({ name: "genre", isRequired, options });

const ADDON_SNAPSHOT: Snapshot = {
  ...BASE_SNAPSHOT,
  revision: 2,
  addons: [
    {
      id: SOURCE,
      name: "Reel Index",
      version: "1.0.0",
      resources: [],
      types: ["movie", "series"],
      catalogs: [
        { type: "movie", id: "top", name: "Popular", extra: [genre(["Drama", "Noir"]), PAGED] },
        { type: "movie", id: "year", name: "New", extra: [genre(["2026", "2025"], true), PAGED] },
        { type: "series", id: "top", name: "Popular", extra: [PAGED] },
      ],
      idPrefixes: ["tmdb:"],
      behaviorHints: { configurable: false, configurationRequired: false },
      enabled: true,
    },
  ],
  metadataSource: { chosen: SOURCE, inEffect: SOURCE, choices: [SOURCE] },
};

/** A Catalog answering one card a page, two pages long. */
async function catalogAsk(action: Action): Promise<ActionOutcome> {
  if (action.type === "discover") {
    return discoverOutcome(action.kind, [meta("tmdb:603", "The Matrix")]);
  }
  if (action.type !== "browse_catalog") {
    return { response: null, error: null };
  }
  const skip = Number(action.extra.find((extra) => extra.name === "skip")?.value ?? 0);
  const { type, id } = action.catalog;
  const metas = skip < 2 ? [meta(`tmdb:${900 + skip}`, `Card ${skip}`, type)] : [];
  return {
    response: {
      snapshots: [],
      answer: {
        catalogs: [
          { addon: SOURCE, type, id, name: id, sent: metas.length, metas, failure: null },
        ],
      },
    },
    error: null,
  };
}

describe("Marquee Discover with an Addon as the Metadata source", () => {
  it("asks the Addon's first Catalog and opens a card through the Addon with its preview", async () => {
    const { actions, take } = renderDiscover({ snapshot: ADDON_SNAPSHOT, ask: catalogAsk });
    const card = await screen.findByTestId("discover-card-tmdb:900");
    expect(actions()[0]).toEqual({
      type: "browse_catalog",
      addon: SOURCE,
      catalog: { type: "movie", id: "top" },
      extra: [],
    });

    fireEvent.click(card);
    await waitFor(() =>
      expect(take).toHaveBeenCalledWith({
        type: "open_title",
        addon: SOURCE,
        title: { type: "movie", id: "tmdb:900" },
        preview: expect.objectContaining({ id: "tmdb:900" }),
      }),
    );
    expect(actions().some((action) => action.type === "discover")).toBe(false);
  });

  it("reaches every menu and the grid with the D-pad", async () => {
    const { actions, sendIntent } = renderDiscover({ snapshot: ADDON_SNAPSHOT, ask: catalogAsk });
    const card = await screen.findByTestId("discover-card-tmdb:900");
    const type = screen.getByRole("button", { name: "Type: Movies" });
    const catalog = screen.getByRole("button", { name: "Catalog: Popular" });
    const filter = screen.getByRole("button", { name: "Filter: All" });
    // jsdom measures nothing, so the row is asked for its controls and order.
    const { elements } = readLevel(document.body, {});
    expect(elements["discover-filters"]).toEqual([type, catalog, filter]);
    expect(elements["discover-grid"]?.[0]).toBe(card);

    fireEvent.click(catalog);
    expect(sendIntent("down")).toBe(true);
    const next = screen.getByRole("option", { name: "New" });
    expect(document.activeElement).toBe(next);
    fireEvent.click(next);

    fireEvent.click(screen.getByRole("button", { name: "Filter: 2026" }));
    expect(sendIntent("down")).toBe(true);
    fireEvent.click(document.activeElement!);
    await waitFor(() =>
      expect(actions()).toContainEqual({
        type: "browse_catalog",
        addon: SOURCE,
        catalog: { type: "movie", id: "year" },
        extra: [{ name: "genre", value: "2025" }],
      }),
    );
  });

  it("pages on by what the Addon has sent", async () => {
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
      bottom: 100_000,
    } as DOMRect);
    const { actions } = renderDiscover({ snapshot: ADDON_SNAPSHOT, ask: catalogAsk });
    const card = await screen.findByTestId("discover-card-tmdb:900");

    act(() => card.focus());

    expect(await screen.findByTestId("discover-card-tmdb:901")).toBeInTheDocument();
    expect(actions()).toContainEqual(
      expect.objectContaining({ extra: [{ name: "skip", value: "1" }] }),
    );
  });

  it("keeps the Catalog and filter across destination changes, and by name across Type", async () => {
    const first = renderDiscover({ snapshot: ADDON_SNAPSHOT, ask: catalogAsk });
    await screen.findByTestId("discover-card-tmdb:900");
    fireEvent.click(screen.getByRole("button", { name: "Filter: All" }));
    fireEvent.click(screen.getByRole("option", { name: "Noir" }));
    first.unmount();

    renderDiscover({ snapshot: ADDON_SNAPSHOT, ask: catalogAsk, session: first.session });
    expect(screen.getByRole("button", { name: "Filter: Noir" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Type: Movies" }));
    fireEvent.click(screen.getByRole("option", { name: "Series" }));
    expect(screen.getByRole("button", { name: "Catalog: Popular" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Filter:/ })).not.toBeInTheDocument();
  });

  it("follows the source changing while open, closing a menu of the old one", async () => {
    const { actions, rerender } = renderDiscover({ ask: catalogAsk });
    await screen.findByTestId("discover-card-tmdb:603");
    fireEvent.click(screen.getByRole("button", { name: "Sort: Most popular" }));

    rerender(ADDON_SNAPSHOT);
    expect(await screen.findByTestId("discover-card-tmdb:900")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("listbox")).not.toBeInTheDocument());
    expect(screen.queryByRole("button", { name: /^Sort:/ })).not.toBeInTheDocument();

    rerender(BASE_SNAPSHOT);
    expect(screen.getByRole("button", { name: "Sort: Most popular" })).toBeInTheDocument();
    expect(screen.getByTestId("discover-card-tmdb:603")).toBeInTheDocument();
    expect(
      actions().filter((action) => action.type === "discover" && action.page === 1),
    ).toHaveLength(1);
  });

  it("names the Addon on a failure and asks that page again, never TMDB", async () => {
    let calls = 0;
    const { actions } = renderDiscover({
      snapshot: ADDON_SNAPSHOT,
      ask: async (action) => {
        calls += 1;
        return calls === 1
          ? { response: null, error: { kind: "fetch", detail: "status 503" } }
          : catalogAsk(action);
      },
    });

    const failure = await screen.findByTestId("discover-failure");
    expect(failure).toHaveTextContent("Reel Index");

    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("discover-card-tmdb:900")).toBeInTheDocument();
    expect(actions().every((action) => action.type === "browse_catalog")).toBe(true);
  });

  it("says so and asks nothing where the Addon has no Catalog", () => {
    const bare = {
      ...ADDON_SNAPSHOT,
      addons: [{ ...ADDON_SNAPSHOT.addons[0]!, catalogs: [] }],
    };
    const { actions } = renderDiscover({ snapshot: bare, ask: catalogAsk });

    expect(screen.getByTestId("discover-empty")).toHaveTextContent("Reel Index");
    expect(screen.queryByRole("button", { name: /^Catalog:/ })).not.toBeInTheDocument();
    expect(actions()).toEqual([]);
  });
});
