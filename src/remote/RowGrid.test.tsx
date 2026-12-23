import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, test, vi } from "vitest";

import type { Destination } from "../core/destinations";
import { HOME_RAIL_ITEMS } from "../core/homeHero";
import type { HostLink } from "../core/link";
import { useSession } from "../core/react/useSession";
import { useNavigation } from "../core/react/useNavigation";
import { keyIntent } from "../core/input";
import type {
  Action,
  AddonCatalog,
  AddonManifest,
  CatalogRow,
  ContinueEntry,
  MetaPreview,
  Response,
  Snapshot,
} from "../core/wire";
import { Home } from "./Home";
import {
  RemoteLevel,
  isSheetPayload,
  levelTitle,
  rowGridLevel,
  type RemotePayload,
} from "./levels";
import { pageSurface } from "./pageSurface";
import { Search } from "./Search";
import { FakeHost, type Respond } from "./fakeHost.testing";
import { NOTHING } from "./fakeSocket.testing";

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});

const scrollTo = vi.fn();
beforeEach(() => {
  scrollTo.mockClear();
  window.scrollTo = scrollTo as unknown as typeof window.scrollTo;
});
afterEach(cleanup);

const TOP: AddonCatalog = {
  type: "movie",
  id: "top",
  name: "Popular",
  extra: [
    { name: "skip", isRequired: false, options: [], optionsLimit: 0 },
    { name: "search", isRequired: false, options: [], optionsLimit: 0 },
  ],
};

const CINEMETA: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [{ name: "catalog", types: ["movie"], idPrefixes: ["tt"] }],
  types: ["movie"],
  catalogs: [TOP],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

const SNAPSHOT: Snapshot = {
  ...NOTHING,
  addons: [CINEMETA],
  protection: { backend: "file", tmdbHeld: true, stremioHeld: false },
};

function meta(id: string, name = id): MetaPreview {
  return {
    id,
    type: "movie",
    name,
    poster: `https://images.test/${id}.jpg`,
    posterShape: "poster",
    releaseInfo: "2024",
    imdbRating: null,
    genres: [],
    description: "",
  };
}

const many = (from: number, count: number) =>
  Array.from({ length: count }, (_, i) => meta(`tt${from + i}`));

function row(metas: MetaPreview[], sent = metas.length): CatalogRow {
  return { addon: "cinemeta", type: "movie", id: "top", name: "Popular", sent, metas, failure: null };
}

const ok = (rows: CatalogRow[]): Response => ({ snapshots: [], answer: { catalogs: rows } });

const entry = (id: string): ContinueEntry => ({
  video: { id: `${id}:1:1`, name: "Pilot", season: 1, episode: 1, thumbnail: null, airDate: null },
  title: { addon: "cinemeta", id, type: "series", name: id, poster: null, background: null },
  position: 300,
  duration: 600,
  watched: false,
  upNext: false,
});

/** The room's own rule in miniature: the top level over the destination, Back pops. */
function Room({ link, destination }: { link: HostLink; destination: "home" | "search" }) {
  const { session, state } = useSession(link);
  const nav = useNavigation<RemotePayload>();
  const level = nav.levels[nav.levels.length - 1] ?? null;
  return (
    <div
      onKeyDown={(event) => {
        if (keyIntent(event.key, false) === "back" && nav.canGoBack) {
          nav.back();
        }
      }}
    >
      {level ? (
        <RemoteLevel level={level} session={session} state={state} push={nav.push} pop={nav.pop} />
      ) : destination === "home" ? (
        <Home
          session={session}
          state={state}
          push={nav.push}
          choose={(_: Destination) => undefined}
        />
      ) : (
        <Search session={session} state={state} push={nav.push} />
      )}
      <output data-testid="levels">{nav.levels.map((held) => held.payload.kind).join(",")}</output>
    </div>
  );
}

function mount(
  destination: "home" | "search",
  respond: Respond,
  snapshot: Snapshot = SNAPSHOT,
) {
  const host = new FakeHost(snapshot, respond);
  const state = host.state();
  const link: HostLink = {
    snapshot: () => host.snapshot(),
    dispatch: (action) => host.dispatch(action),
    onSnapshot: (handler) => host.onSnapshot(handler),
    onRevision: (handler) => host.onRevision(handler),
    onStreams: (handler) => host.onStreams(handler),
    state: () => state,
    onState: (handler) => host.onState(handler),
    close: () => host.close(),
  };
  render(<Room link={link} destination={destination} />);
  return host;
}

const skipOf = (action: Action) =>
  action.type === "browse_catalog"
    ? Number(action.extra.find((prop) => prop.name === "skip")?.value ?? 0)
    : null;

/** A 30-Title Catalog, then 5 more, then nothing. */
const paged: Respond = (action) => {
  if (action.type !== "browse_catalog") {
    return { snapshots: [], answer: null };
  }
  const skip = skipOf(action) ?? 0;
  if (skip === 0) return ok([row(many(1, 30))]);
  if (skip === 30) return ok([row(many(31, 5))]);
  return ok([row([], 0)]);
};

const levels = () => screen.getByTestId("levels").textContent;

describe("See all on Home", () => {
  test("a Catalog row's See all pushes its grid, named for the row", async () => {
    mount("home", paged);
    const seeAll = await screen.findByRole("button", { name: "See all of Popular (Cinemeta)" });
    fireEvent.click(seeAll);

    expect(levels()).toBe("row-grid");
    const grid = await screen.findByTestId("remote-row-grid");
    expect(within(grid).getByRole("heading", { name: "Popular" })).toBeInTheDocument();
    expect(within(grid).getByText("Cinemeta")).toBeInTheDocument();
    // Home's offset is still on the page: the grid opens at the top.
    expect(scrollTo).toHaveBeenCalledWith(0, 0);
  });

  test("a card opens the Title through the Addon that answered", async () => {
    const host = mount("home", paged);
    fireEvent.click(await screen.findByRole("button", { name: "See all of Popular (Cinemeta)" }));
    fireEvent.click(await screen.findByTestId("row-grid-card-tt25"));

    expect(levels()).toBe("row-grid,title");
    await waitFor(() =>
      expect(host.asked("open_title")).toEqual([
        {
          type: "open_title",
          addon: "cinemeta",
          title: { type: "movie", id: "tt25" },
          preview: expect.objectContaining({ id: "tt25", type: "movie" }),
        },
      ]),
    );
  });

  test("reaching the end asks the row's next page, and Back shows what was read", async () => {
    const host = mount("home", paged);
    // The rail is the first twenty until a grid has read on.
    await screen.findByTestId(`card-cinemeta-tt${HOME_RAIL_ITEMS}`);
    expect(screen.queryByTestId(`card-cinemeta-tt${HOME_RAIL_ITEMS + 1}`)).toBeNull();

    fireEvent.click(await screen.findByRole("button", { name: "See all of Popular (Cinemeta)" }));
    await screen.findByTestId("row-grid-card-tt35");

    const asked = host.asked("browse_catalog").map(skipOf);
    expect(asked).toContain(30);

    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(levels()).toBe("");
    expect(await screen.findByTestId("card-cinemeta-tt35")).toBeInTheDocument();
  });

  test("Escape returns to the row's screen", async () => {
    mount("home", paged);
    fireEvent.click(await screen.findByRole("button", { name: "See all of Popular (Cinemeta)" }));
    await screen.findByTestId("remote-row-grid");
    fireEvent.keyDown(screen.getByTestId("remote-row-grid"), { key: "Escape" });
    expect(levels()).toBe("");
  });

  test("a row with no Titles offers no See all", async () => {
    mount("home", () => ok([row([], 0)]));
    await screen.findByText("No Titles answered from this Catalog.");
    expect(screen.queryByRole("button", { name: /^See all/ })).toBeNull();
  });

  test("Continue watching's grid lists an entry whose Addon is gone, and it can be pressed", async () => {
    const snapshot: Snapshot = {
      ...SNAPSHOT,
      continueWatching: [
        entry("tt1"),
        { ...entry("tt2"), title: { ...entry("tt2").title, addon: "gone" } },
      ],
    };
    const host = mount("home", () => ok([row(many(1, 3))]), snapshot);
    fireEvent.click(await screen.findByRole("button", { name: "See all of Continue watching" }));

    const first = await screen.findByTestId("row-grid-resume-tt1:1:1");
    expect(screen.getByTestId("row-grid-resume-tt2:1:1")).toBeEnabled();
    fireEvent.click(first);
    expect(levels()).toBe("row-grid,title");
    await waitFor(() =>
      expect(host.asked("open_title")).toEqual([
        { type: "open_title", addon: "cinemeta", title: { type: "series", id: "tt1" } },
      ]),
    );
  });

  test("the Watched mark matches the row's", async () => {
    const snapshot: Snapshot = {
      ...SNAPSHOT,
      watchProgress: [
        {
          ...entry("tt2"),
          title: { ...entry("tt2").title, type: "movie" },
          watched: true,
        },
      ],
    };
    mount("home", () => ok([row(many(1, 3))]), snapshot);
    fireEvent.click(await screen.findByRole("button", { name: "See all of Popular (Cinemeta)" }));
    const watched = (await screen.findByTestId("row-grid-card-tt2")).closest("[data-watched]");
    expect(watched).toHaveAttribute("data-watched", "true");
    expect(screen.getByTestId("row-grid-card-tt1").closest("[data-watched]")).toBeNull();
  });
});

describe("See all on Search", () => {
  const SEARCH: Snapshot = {
    ...SNAPSHOT,
    addons: [
      {
        ...CINEMETA,
        catalogs: [
          {
            ...TOP,
            extra: [{ name: "search", isRequired: true, options: [], optionsLimit: 0 }],
          },
        ],
      },
    ],
  };

  async function search(respond: Respond, snapshot = SEARCH) {
    const host = mount("search", respond, snapshot);
    const form = await screen.findByRole("search");
    fireEvent.change(within(form).getByRole("searchbox"), { target: { value: "matrix" } });
    fireEvent.submit(form);
    return host;
  }

  test("an Addon Catalog's row opens its grid, and a card opens through that Addon", async () => {
    const host = await search((action) =>
      action.type === "search_catalogs" ? ok([row(many(1, 4))]) : { snapshots: [], answer: null },
    );
    fireEvent.click(await screen.findByRole("button", { name: /^See all of .*Cinemeta\)$/ }));
    const grid = await screen.findByTestId("remote-row-grid");
    expect(within(grid).getByText(/Cinemeta · “matrix”/)).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("row-grid-card-tt3"));
    expect(levels()).toBe("row-grid,title");
    await waitFor(() =>
      expect(host.asked("open_title")).toEqual([
        {
          type: "open_title",
          addon: "cinemeta",
          title: { type: "movie", id: "tt3" },
          preview: expect.objectContaining({ id: "tt3", type: "movie" }),
        },
      ]),
    );
  });

  test("a TMDB row's grid reads the feed on and opens Titles with no Addon", async () => {
    const tmdb = (id: string, name: string): MetaPreview => ({ ...meta(id, name) });
    const host = await search(
      (action) => {
        if (action.type === "search_catalogs") return ok([]);
        if (action.type === "search" && action.kind === "movie") {
          const page = action.page === 1 ? [tmdb("tmdb:1", "The Matrix")] : action.page === 2 ? [tmdb("tmdb:2", "Reloaded")] : [];
          return {
            snapshots: [],
            answer: { search: { type: "movie", sent: page.length, metas: page, failure: null } },
          };
        }
        return { snapshots: [], answer: { search: { type: "series", sent: 0, metas: [], failure: null } } };
      },
      { ...SEARCH, protection: { backend: "file", tmdbHeld: true, stremioHeld: false } },
    );
    fireEvent.click(await screen.findByRole("button", { name: "See all of Movies (TMDB)" }));

    const grid = await screen.findByTestId("remote-row-grid");
    expect(within(grid).getByText("TMDB · “matrix”")).toBeInTheDocument();
    // jsdom lays nothing out, so the end is always in reach: the grid reads on.
    await screen.findByTestId("row-grid-card-tmdb:2");
    expect(host.asked("search").map((ask) => ask.page)).toContain(2);

    fireEvent.click(screen.getByTestId("row-grid-card-tmdb:2"));
    await waitFor(() =>
      expect(host.asked("open_discovered_title")).toEqual([
        { type: "open_discovered_title", key: expect.anything(), kind: "movie" },
      ]),
    );
  });
});

describe("the grid as a level", () => {
  const grid = rowGridLevel({ kind: "continue" }, "Continue watching");

  test("it is an overlay over the screen, not a sheet, and holds no Title", () => {
    expect(isSheetPayload(grid.payload)).toBe(false);
    expect(levelTitle(grid.payload)).toBeNull();
    expect(grid.kind).toBe("overlay");
    expect(pageSurface("home", grid.payload.kind)).toBe("overlay");
  });
});
