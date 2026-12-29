import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import { markNavigation, markPointer } from "../../core/inputModality";
import type { Action, AddonManifest, MetaPreview, Snapshot, Title } from "../../core/wire";
import { TauriLink, type Transport } from "../tauriLink";
import { MarqueeEntry } from "./MarqueeEntry";
import { NO_TITLE_FACTS } from "../../core/testing/titleFacts";

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});
afterEach(() => {
  cleanup();
  markPointer();
  vi.restoreAllMocks();
});

const CINEMETA: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [
    { name: "catalog", types: ["movie"], idPrefixes: ["tt"] },
    { name: "stream", types: ["movie"], idPrefixes: ["tt"] },
  ],
  types: ["movie"],
  catalogs: [
    {
      type: "movie",
      id: "top",
      name: "Popular",
      extra: [
        { name: "skip", isRequired: false, options: [] },
        { name: "search", isRequired: false, options: [] },
      ],
    },
  ],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

const SNAPSHOT: Snapshot = {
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
  protection: { backend: "file", tmdbHeld: true, stremioHeld: false },
  continueWatching: [],
  watchProgress: [],
  devices: [],
  pairingCode: "----",
  address: null,
};

const ROW = "cinemeta/movie/top";

const meta = (id: string): MetaPreview => ({
  id,
  type: "movie",
  name: `Title ${id}`,
  poster: `https://images.test/${id}.jpg`,
  posterShape: "poster",
  background: null,
  releaseInfo: "2020",
  imdbRating: "7.0",
  genres: [],
  description: null,
});

const many = (from: number, count: number): MetaPreview[] =>
  Array.from({ length: count }, (_, index) => meta(`tt${from + index}`));

const titleAnswer = (id: string): Title => ({
  addon: "cinemeta",
  id,
  ...NO_TITLE_FACTS,
  key: { kind: "addon", addon: "cinemeta", id },
  type: "movie",
  name: `Title ${id}`,
  poster: null,
  background: null,
  logo: null,
  description: null,
  releaseInfo: null,
  runtime: null,
  imdbRating: null,
  genres: [],
  videos: [],
});

type AnswerFn = (action: Action) => Promise<unknown> | unknown;

function fakeHost(answer: AnswerFn, snapshot: Snapshot = SNAPSHOT) {
  const sent: Action[] = [];
  const transport: Transport = {
    invoke: async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
      if (command === "snapshot") {
        return snapshot as T;
      }
      const action = (args?.envelope as { action: Action }).action;
      sent.push(action);
      return { snapshots: [], answer: await answer(action) } as T;
    },
    listen: async () => () => undefined,
  };
  return {
    client: new TauriLink(transport),
    sent: (type: Action["type"]) => sent.filter((action) => action.type === type),
  };
}

const catalogAnswer = (metas: MetaPreview[], failure: { kind: string; detail: string } | null = null) => ({
  catalogs: [
    {
      addon: "cinemeta",
      type: "movie",
      id: "top",
      name: "Popular",
      sent: metas.length,
      metas,
      failure,
    },
  ],
});

function activate(control: HTMLElement): void {
  act(() => {
    markNavigation();
    control.focus();
  });
  fireEvent.click(control);
}

const back = () => fireEvent.keyDown(document, { key: "Escape" });

describe("Home row More (#412)", () => {
  test("a page that lands after focus went elsewhere leaves focus alone", async () => {
    let land: (value: unknown) => void = () => undefined;
    const page = new Promise((resolve) => {
      land = resolve;
    });
    let asks = 0;
    const host = fakeHost((action) => {
      if (action.type !== "browse_catalog") {
        return null;
      }
      asks += 1;
      return asks === 1 ? catalogAnswer(many(0, 20)) : page;
    });
    render(<MarqueeEntry client={host.client} />);

    activate(await screen.findByTestId(`more-card-${ROW}`));
    await waitFor(() => expect(asks).toBe(2));
    const elsewhere = screen.getByTestId("card-cinemeta-tt3");
    act(() => elsewhere.focus());
    await act(async () => land(catalogAnswer(many(20, 20))));

    expect(await screen.findByTestId("card-cinemeta-tt20")).toBeInTheDocument();
    expect(elsewhere).toHaveFocus();
  });

  test("reveals held cards with no Action, focuses the first new card, and keeps the count after Back", async () => {
    const host = fakeHost((action) => {
      if (action.type === "browse_catalog") {
        return catalogAnswer(many(0, 45));
      }
      if (action.type === "open_title") {
        return { title: titleAnswer(action.title.id) };
      }
      return null;
    });
    render(<MarqueeEntry client={host.client} />);

    const more = await screen.findByTestId(`more-card-${ROW}`);
    expect(screen.getByTestId("card-cinemeta-tt19")).toBeInTheDocument();
    expect(screen.queryByTestId("card-cinemeta-tt20")).toBeNull();
    expect(host.sent("browse_catalog")).toHaveLength(1);

    activate(more);

    expect(host.sent("browse_catalog")).toHaveLength(1);
    const firstNew = await screen.findByTestId("card-cinemeta-tt20");
    expect(screen.getByTestId("card-cinemeta-tt39")).toBeInTheDocument();
    expect(screen.queryByTestId("card-cinemeta-tt40")).toBeNull();
    await waitFor(() => expect(firstNew).toHaveFocus());

    // Open a Title and go Back: the row still shows 40 cards.
    activate(firstNew);
    await screen.findByTestId("title-tt20");
    back();
    await waitFor(() => expect(screen.queryByTestId("title-tt20")).toBeNull());
    expect(screen.getByTestId("card-cinemeta-tt39")).toBeInTheDocument();
    expect(screen.queryByTestId("card-cinemeta-tt40")).toBeNull();
  });

  test("mouse press reveals more cards without moving focus to the new card", async () => {
    const host = fakeHost((action) =>
      action.type === "browse_catalog" ? catalogAnswer(many(0, 40)) : null,
    );
    render(<MarqueeEntry client={host.client} />);

    const more = await screen.findByTestId(`more-card-${ROW}`);
    act(() => {
      markPointer();
      more.focus();
    });
    fireEvent.click(more);

    const firstNew = await screen.findByTestId("card-cinemeta-tt20");
    expect(screen.getByTestId("card-cinemeta-tt39")).toBeInTheDocument();
    expect(firstNew).not.toHaveFocus();
  });

  test("pages with skip, stays busy ignoring a second press, turns Try again on failure, and removes card on empty page", async () => {
    let releasePage: (value: unknown) => void = () => undefined;
    let call = 0;
    const host = fakeHost((action) => {
      if (action.type !== "browse_catalog") {
        return null;
      }
      call += 1;
      if (call === 1) {
        return catalogAnswer(many(0, 20));
      }
      return new Promise((resolve) => {
        releasePage = resolve;
      });
    });
    render(<MarqueeEntry client={host.client} />);

    const more = await screen.findByTestId(`more-card-${ROW}`);
    activate(more);
    expect(more).toHaveAttribute("aria-busy", "true");
    expect(more).toHaveTextContent("Reading…");
    // Second press while busy does nothing.
    fireEvent.click(more);
    expect(host.sent("browse_catalog")).toHaveLength(2);
    expect(host.sent("browse_catalog")[1]).toMatchObject({
      type: "browse_catalog",
      extra: [{ name: "skip", value: "20" }],
    });

    // Fail the page: card becomes Try again and keeps the 20 cards.
    await act(async () => {
      releasePage(catalogAnswer([], { kind: "fetch", detail: "down" }));
    });
    expect(more).toHaveTextContent("Try again");
    expect(screen.getByTestId("card-cinemeta-tt19")).toBeInTheDocument();
    expect(more).toHaveFocus();

    // Retry succeeds with 5 new cards: focus lands on card 20.
    activate(more);
    await act(async () => {
      releasePage(catalogAnswer(many(20, 5)));
    });
    const firstNew = await screen.findByTestId("card-cinemeta-tt20");
    await waitFor(() => expect(firstNew).toHaveFocus());

    // Next page is empty: More card leaves and focus lands on last card (24).
    activate(screen.getByTestId(`more-card-${ROW}`));
    await act(async () => {
      releasePage(catalogAnswer([]));
    });
    await waitFor(() => expect(screen.queryByTestId(`more-card-${ROW}`)).toBeNull());
    await waitFor(() => expect(screen.getByTestId("card-cinemeta-tt24")).toHaveFocus());
  });
});

describe("Search row More (#412)", () => {
  test("Addon search row reveals held cards with no Action, removes More when exhausted, and survives Back", async () => {
    const host = fakeHost((action) => {
      if (action.type === "search_catalogs") {
        return catalogAnswer(many(0, 25));
      }
      if (action.type === "open_title") {
        return { title: titleAnswer(action.title.id) };
      }
      return null;
    });
    render(<MarqueeEntry client={host.client} />);

    fireEvent.click(await screen.findByRole("button", { name: "Search" }));
    fireEvent.change(await screen.findByLabelText("Search for a Title"), {
      target: { value: "hero" },
    });
    fireEvent.submit(screen.getByRole("search", { name: "Search" }));

    const row = await screen.findByTestId(`search-row-${ROW}`);
    const more = within(row).getByTestId(`more-card-${ROW}`);
    expect(within(row).queryByTestId("search-card-cinemeta-tt20")).toBeNull();

    activate(more);

    expect(host.sent("search_catalogs")).toHaveLength(1);
    const firstNew = await within(row).findByTestId("search-card-cinemeta-tt20");
    expect(within(row).getByTestId("search-card-cinemeta-tt24")).toBeInTheDocument();
    expect(within(row).queryByTestId(`more-card-${ROW}`)).toBeNull();
    await waitFor(() => expect(firstNew).toHaveFocus());

    activate(firstNew);
    await screen.findByTestId("title-tt20");
    back();
    await waitFor(() => expect(screen.queryByTestId("title-tt20")).toBeNull());
    expect(screen.getByTestId("search-card-cinemeta-tt24")).toBeInTheDocument();
    expect(screen.queryByTestId(`more-card-${ROW}`)).toBeNull();
  });

  test("TMDB search row focuses the first new card, turns Try again on failure, and focuses the last card on empty", async () => {
    let releasePage: (value: unknown) => void = () => undefined;
    const host = fakeHost(
      (action) => {
        if (action.type === "search_catalogs") {
          return { catalogs: [] };
        }
        if (action.type === "search" && action.kind === "movie") {
          if (action.page === 1) {
            return { search: { type: "movie", sent: 2, metas: [meta("tmdb:1"), meta("tmdb:2")], failure: null } };
          }
          return new Promise((resolve) => {
            releasePage = resolve;
          });
        }
        if (action.type === "search") {
          return { search: { type: action.kind, sent: 0, metas: [], failure: null } };
        }
        return null;
      },
      { ...SNAPSHOT, protection: { ...SNAPSHOT.protection, tmdbHeld: true } },
    );
    render(<MarqueeEntry client={host.client} />);

    fireEvent.click(await screen.findByRole("button", { name: "Search" }));
    fireEvent.change(await screen.findByLabelText("Search for a Title"), {
      target: { value: "hero" },
    });
    fireEvent.submit(screen.getByRole("search", { name: "Search" }));

    const more = await screen.findByTestId("more-card-movie");
    activate(more);
    await act(async () => {
      releasePage({
        search: { type: "movie", sent: 0, metas: [], failure: { kind: "tmdb", detail: "503" } },
      });
    });
    expect(more).toHaveTextContent("Try again");
    expect(more).toHaveFocus();

    activate(more);
    await act(async () => {
      releasePage({
        search: { type: "movie", sent: 1, metas: [meta("tmdb:3")], failure: null },
      });
    });
    const added = await screen.findByTestId("search-card-movie-tmdb:3");
    await waitFor(() => expect(added).toHaveFocus());

    activate(screen.getByTestId("more-card-movie"));
    await act(async () => {
      releasePage({
        search: { type: "movie", sent: 0, metas: [], failure: null },
      });
    });
    await waitFor(() => expect(screen.queryByTestId("more-card-movie")).toBeNull());
    await waitFor(() => expect(screen.getByTestId("search-card-movie-tmdb:3")).toHaveFocus());
  });
});
