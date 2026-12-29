import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { useState } from "react";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { HomeStore } from "../../core/homeStore";
import { rightOf } from "../gridMove.testing";
import { quietSession } from "../session.testing";
import { ShellContext, useShell, type ActionOutcome, type NewShellLevel, type ShellContextValue } from "../context";
import type { Action, AddonManifest, Library, LibraryEntry, Snapshot } from "../../core/wire";
import { MarqueeLibrary } from "./MarqueeLibrary";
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
});

const CINEMETA: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [{ name: "meta", types: ["movie", "series"], idPrefixes: ["tt"] }],
  types: ["movie", "series"],
  catalogs: [],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

function snapshotWith(stremioHeld: boolean, overrides: Partial<Snapshot> = {}): Snapshot {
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
    protection: { backend: "file", tmdbHeld: true, stremioHeld },
    continueWatching: [],
    watchProgress: [],
    devices: [],
    pairingCode: "----",
    address: null,
    ...overrides,
  };
}

function libraryEntry(overrides: Partial<LibraryEntry> = {}): LibraryEntry {
  return {
    id: "tt0133093",
    name: "The Matrix",
    type: "movie",
    poster: "https://images.test/matrix.jpg",
    posterShape: "poster",
    mtime: 1_700_100_000_000,
    videoId: null,
    position: null,
    duration: null,
    continueWatching: false,
    ...overrides,
  };
}

function renderLibrary({
  snapshot = snapshotWith(true),
  ask,
  node = <MarqueeLibrary />,
}: {
  snapshot?: Snapshot | null;
  ask?: (action: Action) => Promise<ActionOutcome>;
  node?: React.ReactNode;
} = {}) {
  const pushed: NewShellLevel[] = [];
  const take = vi.fn(async (_action: Action) => null);
  const askMock = vi.fn(
    ask ??
      (async (_action: Action): Promise<ActionOutcome> => ({
        response: { snapshots: [], answer: { library: { entries: [], failure: null } } },
        error: null,
      })),
  );

  const value: ShellContextValue = {
    session: quietSession(askMock),
    snapshot,
    error: null,
    destination: "library",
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

  render(<ShellContext.Provider value={value}>{node}</ShellContext.Provider>);

  return {
    askMock,
    take,
    actions: () => askMock.mock.calls.map(([action]) => action),
  };
}

describe("Marquee Library boundary contracts", () => {
  it("mounts via MarqueeDestinationScreen and sends sign_in_stremio when signed out", async () => {
    const { actions } = renderLibrary({
      snapshot: snapshotWith(false),
      ask: async () => ({ response: { snapshots: [], answer: null }, error: null }),
      node: <MarqueeDestinationScreen destination="library" />,
    });

    expect(screen.getByTestId("library-gate")).toHaveTextContent(
      "Your Library holds the Titles saved in your Stremio account",
    );

    fireEvent.click(screen.getByRole("button", { name: "Use email and password" }));
    fireEvent.change(screen.getByLabelText("Stremio email"), {
      target: { value: "  you@example.test  " },
    });
    fireEvent.change(screen.getByLabelText("Stremio password"), {
      target: { value: "secret" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));

    await waitFor(() =>
      expect(actions()).toContainEqual({
        type: "sign_in_stremio",
        email: "you@example.test",
        password: "secret",
      }),
    );
  });

  it("filters All / Movies / Series, and opens every Title, asking the first enabled Addon where none answers", async () => {
    const entries = [
      libraryEntry({
        id: "tt0903747",
        name: "Breaking Bad",
        type: "series",
        position: 1200,
        duration: 2400,
        continueWatching: true,
      }),
      libraryEntry({
        id: "tt0133093",
        name: "The Matrix",
        type: "movie",
      }),
      libraryEntry({
        id: "kitsu:123",
        name: "Unanswered Anime",
        type: "series",
      }),
    ];

    const { actions, take } = renderLibrary({
      ask: async () => ({
        response: { snapshots: [], answer: { library: { entries, failure: null } } },
        error: null,
      }),
    });

    const grid = await screen.findByTestId("library-grid");
    expect(actions()).toContainEqual({ type: "library" });
    expect(within(grid).getAllByRole("button")).toHaveLength(3);

    // Filter -> Movies
    const moviesChip = screen.getByTestId("library-filter-movie");
    fireEvent.click(moviesChip);
    expect(moviesChip).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("library-card-tt0133093")).toBeInTheDocument();
    expect(screen.queryByTestId("library-card-tt0903747")).not.toBeInTheDocument();

    // Filter -> Series
    fireEvent.click(screen.getByTestId("library-filter-series"));
    expect(screen.getByTestId("library-card-tt0903747")).toBeInTheDocument();
    expect(screen.queryByTestId("library-card-tt0133093")).not.toBeInTheDocument();

    // A card no Addon's meta answers is drawn like the rest and asks the first
    // enabled Addon: what comes back, or the refusal, is what the press shows.
    const unanswered = screen.getByTestId("library-card-kitsu:123");
    expect(unanswered).toBeEnabled();
    expect(unanswered).toHaveAccessibleName("Unanswered Anime");
    fireEvent.click(unanswered);
    await waitFor(() =>
      expect(take).toHaveBeenCalledWith({
        type: "open_title",
        addon: "cinemeta",
        title: { type: "series", id: "kitsu:123" },
        preview: expect.objectContaining({ id: "kitsu:123", type: "series" }),
      }),
    );

    // Playable card opens Title via the Addon answering its meta.
    fireEvent.click(screen.getByTestId("library-card-tt0903747"));
    await waitFor(() =>
      expect(take).toHaveBeenCalledWith({
        type: "open_title",
        addon: "cinemeta",
        title: { type: "series", id: "tt0903747" },
        preview: expect.objectContaining({ id: "tt0903747", type: "series" }),
      }),
    );
  });

  it("keeps the account's order, and an account row opens nothing it cannot", async () => {
    const entries = [
      libraryEntry({ id: "tt0903747", name: "Breaking Bad", type: "series" }),
      libraryEntry({ id: "tt0133093", name: "The Matrix", type: "movie" }),
    ];
    renderLibrary({
      ask: async () => ({
        response: { snapshots: [], answer: { library: { entries, failure: null } } },
        error: null,
      }),
    });

    const grid = await screen.findByTestId("library-grid");
    expect(
      within(grid)
        .getAllByRole("button")
        .map((card) => card.dataset.testid),
    ).toEqual(["library-card-tt0903747", "library-card-tt0133093"]);
    // The grid's lines read as one: Right takes the next card and ends on the last.
    const [head, tail] = within(grid).getAllByRole("button");
    expect(rightOf(head!)).toBe(tail);
    expect(rightOf(tail!)).toBeNull();
    expect(screen.queryByTestId("library-gate")).not.toBeInTheDocument();
  });

  it("shows empty state when the Library has zero entries, and sign-in form when session expired", async () => {
    renderLibrary({
      ask: async () => ({
        response: { snapshots: [], answer: { library: { entries: [], failure: null } } },
        error: null,
      }),
    });

    expect(await screen.findByTestId("library-empty")).toHaveTextContent(
      "Nothing in your Library yet",
    );

    cleanup();

    renderLibrary({
      ask: async () => ({
        response: {
          snapshots: [],
          answer: {
            library: {
              entries: [],
              failure: {
                kind: "library",
                detail: "Stremio refused the request: Session does not exist",
              },
            },
          },
        },
        error: null,
      }),
    });

    const failure = await screen.findByTestId("library-failure");
    expect(failure).toHaveTextContent("Session does not exist");
    fireEvent.click(screen.getByRole("button", { name: "Use email and password" }));
    expect(screen.getByLabelText("Stremio email")).toBeInTheDocument();
    expect(screen.queryByTestId("library-empty")).not.toBeInTheDocument();
  });

  it("asks for no code until the button, then offers to give it up", async () => {
    const { actions } = renderLibrary({ snapshot: snapshotWith(false), ask: codeAsk() });
    expect(actions()).toEqual([]);

    fireEvent.click(screen.getByRole("button", { name: "Sign in with a code" }));

    await screen.findByRole("img", { name: "Stremio code A B 1 2" });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(actions()).toEqual([{ type: "start_stremio_code" }, { type: "cancel_stremio_code" }]);
  });

  it("reads the Library again when a newer Snapshot follows the code of an expired session", async () => {
    let approved = false;
    const ask = codeAsk(() => ({
      entries: approved ? [libraryEntry({ id: "tt1", name: "Back again", type: "movie" })] : [],
      failure: approved
        ? null
        : { kind: "library", detail: "Stremio refused the request: Session does not exist" },
    }));
    let publish: (snapshot: Snapshot) => void = () => {};
    function Published() {
      const shell = useShell();
      const [snapshot, setSnapshot] = useState(shell.snapshot);
      publish = setSnapshot;
      return (
        <ShellContext.Provider value={{ ...shell, snapshot }}>
          <MarqueeLibrary />
        </ShellContext.Provider>
      );
    }
    renderLibrary({ ask, node: <Published /> });
    fireEvent.click(await screen.findByRole("button", { name: "Sign in with a code" }));
    await screen.findByRole("img", { name: "Stremio code A B 1 2" });

    approved = true;
    act(() => publish(snapshotWith(true, { revision: 99 })));

    expect(await screen.findByTestId("library-card-tt1")).toBeInTheDocument();
    expect(screen.queryByRole("img", { name: "Stremio code A B 1 2" })).not.toBeInTheDocument();
  });
});

function codeAsk(library: () => Library = () => ({ entries: [], failure: null })) {
  return async (action: Action): Promise<ActionOutcome> => ({
    response: {
      snapshots: [],
      answer:
        action.type === "library"
          ? { library: library() }
          : action.type === "start_stremio_code"
            ? {
                stremio_code: {
                  code: "AB12",
                  link: "https://example.org/c",
                  waitSeconds: 300,
                },
              }
            : null,
    },
    error: null,
  });
}
