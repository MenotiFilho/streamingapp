import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import { markNavigation, markPointer } from "../../core/inputModality";
import type {
  Action,
  AddonManifest,
  ContinueEntry,
  MetaPreview,
  Snapshot,
  Title,
} from "../../core/wire";
import { rightOf } from "../gridMove.testing";
import { readLevel } from "../layout";
import { TauriLink, type Transport } from "../tauriLink";
import { MarqueeEntry } from "./MarqueeEntry";
import { NO_TITLE_FACTS } from "../../core/testing/titleFacts";

/**
 * *See all* at the boundary (#391, ADR-0032): what a press sends, which Level is
 * on the stack, what the row holds after Back, and where focus lands.
 *
 * jsdom measures nothing, so a grid's end is always in reach and it reads on
 * until the row is done.
 */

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

function meta(id: string): MetaPreview {
  return {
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
  };
}

function entry(id: string): ContinueEntry {
  return {
    video: {
      id,
      name: id,
      season: null,
      episode: null,
      thumbnail: null,
      airDate: null,
      description: null,
    },
    title: {
      addon: "cinemeta",
      id,
      type: "movie",
      name: `Title ${id}`,
      poster: null,
      background: null,
      logo: null,
    },
    position: 60,
    duration: 600,
    watched: false,
    upNext: false,
  };
}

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

/** 22 Titles, then 3 more, then nothing. */
const HOME_PAGES: Record<string, MetaPreview[]> = {
  "0": Array.from({ length: 22 }, (_, index) => meta(`tt${index}`)),
  "22": [meta("tt22"), meta("tt23"), meta("tt24")],
};

const TMDB_PAGES: Record<number, MetaPreview[]> = {
  1: [meta("tmdb:1"), meta("tmdb:2")],
  2: [meta("tmdb:3")],
};

function titleAnswer(id: string): Title {
  return {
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
  };
}

function answerFor(action: Action): unknown {
  switch (action.type) {
    case "open_title":
      return { title: titleAnswer(action.title.id) };
    case "open_discovered_title":
      return { title: titleAnswer("tt900") };
    case "browse_catalog": {
      const skip = action.extra.find((extra) => extra.name === "skip")?.value ?? "0";
      const metas = HOME_PAGES[skip] ?? [];
      return {
        catalogs: [
          {
            addon: "cinemeta",
            type: "movie",
            id: "top",
            name: "Popular",
            sent: metas.length,
            metas,
            failure: null,
          },
        ],
      };
    }
    case "search_catalogs":
      return {
        catalogs: [
          {
            addon: "cinemeta",
            type: "movie",
            id: "top",
            name: "Popular",
            sent: 2,
            metas: [meta("tt100"), meta("tt101")],
            failure: null,
          },
        ],
      };
    case "search": {
      const metas = action.kind === "movie" ? (TMDB_PAGES[action.page] ?? []) : [];
      return { search: { type: action.kind, sent: metas.length, metas, failure: null } };
    }
    default:
      return null;
  }
}

function fakeHost(snapshot: Snapshot = SNAPSHOT) {
  const sent: Action[] = [];
  const transport: Transport = {
    invoke: async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
      if (command === "snapshot") {
        return snapshot as T;
      }
      const action = (args?.envelope as { action: Action }).action;
      sent.push(action);
      return { snapshots: [], answer: answerFor(action) } as T;
    },
    listen: async () => () => undefined,
  };
  return {
    client: new TauriLink(transport),
    sent: (type: Action["type"]) => sent.filter((action) => action.type === type),
  };
}

/** A D-pad's OK on a control: it holds focus, and it is activated. */
function activate(control: HTMLElement): void {
  act(() => control.focus());
  fireEvent.click(control);
}

const back = () => fireEvent.keyDown(document, { key: "Escape" });

const grid = () => screen.getByTestId("row-grid");
/** The Title the press opened is up, over the grid it was pressed in. */
const titleUp = (id: string) => screen.findByTestId(`title-${id}`);
const backFromTitle = async (id: string) => {
  back();
  await waitFor(() => expect(screen.queryByTestId(`title-${id}`)).not.toBeInTheDocument());
};
const noGrid = () =>
  waitFor(() => expect(screen.queryByTestId("row-grid")).not.toBeInTheDocument());

const ROW = "cinemeta/movie/top";

async function search(query: string): Promise<void> {
  fireEvent.click(await screen.findByRole("button", { name: "Search" }));
  fireEvent.change(await screen.findByLabelText("Search for a Title"), {
    target: { value: query },
  });
  fireEvent.submit(screen.getByRole("search", { name: "Search" }));
}

describe("a Home Catalog row's See all", () => {
  test("opens the whole row, reads on into it, and Back finds the pages in the row", async () => {
    const host = fakeHost();
    render(<MarqueeEntry client={host.client} />);
    const link = await screen.findByTestId(`see-all-link-${ROW}`);
    expect(screen.queryByTestId("card-cinemeta-tt21"), "the row stops at twenty").toBeNull();

    activate(link);

    expect(await within(grid()).findByTestId("row-grid-card-tt24")).toBeInTheDocument();
    expect(within(grid()).getByRole("heading", { name: "Popular" })).toBeInTheDocument();
    expect(within(grid()).getByTestId("row-grid-card-tt0")).toHaveFocus();
    const card = (id: string) => within(grid()).getByTestId(`row-grid-card-${id}`);
    expect(rightOf(card("tt0"))).toBe(card("tt1"));
    expect(rightOf(card("tt24"))).toBeNull();
    expect(host.sent("browse_catalog")).toContainEqual({
      type: "browse_catalog",
      addon: "cinemeta",
      catalog: { type: "movie", id: "top" },
      extra: [{ name: "skip", value: "22" }],
    });

    back();
    await noGrid();

    expect(screen.getByTestId("card-cinemeta-tt24")).toBeInTheDocument();
    await waitFor(() => expect(link).toHaveFocus());
    expect(
      host.sent("browse_catalog").filter((action) => "extra" in action && !action.extra.length),
      "the first page is not asked again",
    ).toHaveLength(1);
  });

  test("a grid card opens the Title through the row's Addon, and Back returns to it", async () => {
    const host = fakeHost();
    render(<MarqueeEntry client={host.client} />);
    activate(await screen.findByTestId(`see-all-link-${ROW}`));
    const card = await within(grid()).findByTestId("row-grid-card-tt23");

    activate(card);

    expect(host.sent("open_title")).toEqual([
      {
        type: "open_title",
        addon: "cinemeta",
        title: { type: "movie", id: "tt23" },
        preview: expect.objectContaining({ id: "tt23", type: "movie" }),
      },
    ]);
    await titleUp("tt23");
    await backFromTitle("tt23");
    await waitFor(() => expect(card).toHaveFocus());
  });

  test("the row head's link opens the same grid, and Back returns to the link", async () => {
    const host = fakeHost();
    render(<MarqueeEntry client={host.client} />);
    const link = await screen.findByTestId(`see-all-link-${ROW}`);
    expect(link).toHaveAccessibleName("See all of Popular (Cinemeta)");

    fireEvent.pointerDown(link);
    fireEvent.click(link);
    await screen.findByTestId("row-grid");
    fireEvent.click(within(grid()).getByRole("button", { name: "Back" }));
    await noGrid();

    await waitFor(() => expect(link).toHaveFocus());
  });

  test("the arrows are offered the More card that ends the row, not the head's link", async () => {
    const host = fakeHost();
    render(<MarqueeEntry client={host.client} />);
    await screen.findByTestId(`more-card-${ROW}`);
    act(() => markNavigation());

    const offered = readLevel(screen.getByTestId("shell-frame"), {}).elements[
      `home-row:${ROW}`
    ]?.map((element) => element.getAttribute("data-testid"));

    expect(offered).toHaveLength(21);
    expect(offered?.[0]).toBe("card-cinemeta-tt0");
    expect(offered?.at(-1)).toBe(`more-card-${ROW}`);
  });
});

describe("Continue watching's See all", () => {
  test("opens every entry, one whose Addon is gone included, with no trailing card", async () => {
    const host = fakeHost({
      ...SNAPSHOT,
      addons: [],
      continueWatching: [entry("tt1"), entry("tt2")],
    });
    render(<MarqueeEntry client={host.client} />);
    const link = await screen.findByTestId("see-all-link-continue");
    expect(screen.queryByTestId("more-card-continue")).toBeNull();

    activate(link);

    const orphan = await within(grid()).findByTestId("row-grid-resume-tt2");
    expect(orphan).toBeEnabled();
    expect(orphan).toHaveAccessibleName("Title tt2");
    expect(rightOf(within(grid()).getByTestId("row-grid-resume-tt1"))).toBe(orphan);
    expect(rightOf(orphan)).toBeNull();
    activate(within(grid()).getByTestId("row-grid-resume-tt1"));
    expect(host.sent("open_title")).toEqual([
      { type: "open_title", addon: "cinemeta", title: { type: "movie", id: "tt1" } },
    ]);

    await titleUp("tt1");
    await backFromTitle("tt1");
    await waitFor(() =>
      expect(within(grid()).getByTestId("row-grid-resume-tt1")).toHaveFocus(),
    );
    back();
    await noGrid();
    await waitFor(() => expect(link).toHaveFocus());
  });
});

describe("a Search row's See all", () => {
  test("an Addon Catalog row opens its one answer, without asking the query again", async () => {
    const host = fakeHost();
    render(<MarqueeEntry client={host.client} />);
    await search("title");
    const link = await screen.findByTestId(`see-all-link-${ROW}`);
    expect(screen.queryByTestId(`more-card-${ROW}`)).toBeNull();

    activate(link);
    activate(await within(grid()).findByTestId("row-grid-card-tt101"));

    expect(host.sent("open_title")).toEqual([
      {
        type: "open_title",
        addon: "cinemeta",
        title: { type: "movie", id: "tt101" },
        preview: expect.objectContaining({ id: "tt101", type: "movie" }),
      },
    ]);
    await titleUp("tt101");
    await backFromTitle("tt101");
    await waitFor(() =>
      expect(within(grid()).getByTestId("row-grid-card-tt101")).toHaveFocus(),
    );
    back();
    await noGrid();
    await waitFor(() => expect(link).toHaveFocus());
    expect(host.sent("search_catalogs")).toHaveLength(1);
  });

  test("a TMDB row pages in the grid, and Back finds the pages in the row", async () => {
    const host = fakeHost({
      ...SNAPSHOT,
      protection: { ...SNAPSHOT.protection, tmdbHeld: true },
    });
    render(<MarqueeEntry client={host.client} />);
    await search("title");
    const link = await screen.findByTestId("see-all-link-movie");
    expect(screen.queryByTestId("search-card-movie-tmdb:3")).toBeNull();

    activate(link);
    const paged = await within(grid()).findByTestId("row-grid-card-tmdb:3");
    expect(host.sent("search")).toContainEqual(
      expect.objectContaining({ kind: "movie", page: 2, query: "title" }),
    );
    activate(paged);
    expect(host.sent("open_discovered_title")).toHaveLength(1);
    await titleUp("tt900");
    await backFromTitle("tt900");
    await waitFor(() => expect(paged).toHaveFocus());

    back();
    await noGrid();
    expect(screen.getByTestId("search-card-movie-tmdb:3")).toBeInTheDocument();
    await waitFor(() => expect(link).toHaveFocus());
  });
});
