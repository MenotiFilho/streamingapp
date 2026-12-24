import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { useEffect, useSyncExternalStore } from "react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import type { Destination } from "../core/destinations";
import { explain } from "../core/errors";
import { marqueeHomeEmptyState, wideCardNote } from "../core/homeHero";
import { FEATURE_ROTATION_MS } from "../core/homeProgramme";
import type { HostLink } from "../core/link";
import type { NewLevel } from "../core/navigation";
import { Session } from "../core/session";
import { useSession } from "../core/react/useSession";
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
import { FakeHost, type Respond } from "./fakeHost.testing";
import { NOTHING } from "./fakeSocket.testing";
import { titleLevel, type RemotePayload } from "./levels";

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});
afterEach(() => {
  vi.useRealTimers();
});

const TOP: AddonCatalog = { type: "movie", id: "top", name: "Popular", extra: [] };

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
  featuredCatalog: { addon: "cinemeta", catalog: { type: "movie", id: "top" } },
};

function meta(id: string, name: string): MetaPreview {
  return {
    id,
    type: "movie",
    name,
    poster: `https://images.test/${id}.jpg`,
    background: `https://images.test/${id}-bg.jpg`,
    posterShape: "poster",
    releaseInfo: "2024",
    imdbRating: "8.1",
    genres: ["Drama", "Thriller"],
    description: `${name} overview`,
  };
}

function rowOf(metas: MetaPreview[], sent = metas.length): CatalogRow {
  return {
    addon: "cinemeta",
    type: "movie",
    id: "top",
    name: "Popular",
    sent,
    metas,
    failure: null,
  };
}

function ok(rows: CatalogRow[]): Response {
  return { snapshots: [], answer: { catalogs: rows } };
}

function Show({
  link,
  pushes,
  choose,
}: {
  link: HostLink;
  pushes: NewLevel<RemotePayload>[];
  choose: (destination: Destination) => void;
}) {
  const { session, state } = useSession(link);
  return (
    <Home
      session={session}
      state={state}
      push={(level) => {
        pushes.push(level);
        return `level-${pushes.length}`;
      }}
      choose={choose}
    />
  );
}

function doorOf(host: FakeHost): HostLink {
  const state = host.state();
  return {
    snapshot: () => host.snapshot(),
    dispatch: (action) => host.dispatch(action),
    onSnapshot: (handler) => host.onSnapshot(handler),
    onRevision: (handler) => host.onRevision(handler),
    onStreams: (handler) => host.onStreams(handler),
    state: () => state,
    onState: (handler) => host.onState(handler),
    close: () => host.close(),
  };
}

function mount({
  snapshot = SNAPSHOT,
  respond = () => ok([rowOf([meta("tt1", "One"), meta("tt2", "Two")])]),
}: {
  snapshot?: Snapshot;
  respond?: Respond;
} = {}) {
  const host = new FakeHost(snapshot, respond);
  const pushes: NewLevel<RemotePayload>[] = [];
  const choose = vi.fn();
  const view = render(<Show link={doorOf(host)} pushes={pushes} choose={choose} />);
  return { host, pushes, choose, view };
}

describe("Home at hand scale", () => {
  test("first mount syncs declared Catalogs once, renders Featured PhoneHero and Catalog rail", async () => {
    const { host, pushes } = mount();

    const hero = await screen.findByTestId("remote-home-hero");
    expect(within(hero).getByRole("heading", { name: "One" })).toBeInTheDocument();
    expect(within(hero).getByText("IMDb 8.1 · 2024 · Drama · Thriller")).toBeInTheDocument();

    const card = await screen.findByTestId("card-cinemeta-tt1");
    fireEvent.click(card);
    expect(pushes).toEqual([
      titleLevel({
        addon: "cinemeta",
        id: "tt1",
        type: "movie",
        name: "One",
        preview: expect.objectContaining({ id: "tt1", type: "movie" }),
      }),
    ]);

    expect(host.asked("browse_catalog")).toHaveLength(1);
  });

  test("Watch now on Featured Hero resumes when Title has a resumable entry, otherwise opens Title", async () => {
    const { pushes } = mount();
    const hero = await screen.findByTestId("remote-home-hero");
    fireEvent.click(within(hero).getByRole("button", { name: "Watch now" }));
    expect(pushes).toEqual([
      titleLevel({
        addon: "cinemeta",
        id: "tt1",
        type: "movie",
        name: "One",
        preview: expect.objectContaining({ id: "tt1", type: "movie" }),
      }),
    ]);

    cleanup();

    const resumableSnapshot: Snapshot = {
      ...SNAPSHOT,
      continueWatching: [
        {
          video: { id: "tt1", name: null, season: null, episode: null, thumbnail: null, airDate: null },
          title: {
            addon: "cinemeta",
            id: "tt1",
            type: "movie",
            name: "One",
            poster: null,
            background: null,
          },
          position: 120,
          duration: 600,
          watched: false,
          upNext: false,
        },
      ],
    };
    const resumed = mount({ snapshot: resumableSnapshot });
    const hero2 = await screen.findByTestId("remote-home-hero");
    fireEvent.click(within(hero2).getByRole("button", { name: "Watch now" }));
    await waitFor(() =>
      expect(resumed.host.asked("resume")).toEqual([
        { type: "resume", video: { type: "movie", id: "tt1" } },
      ]),
    );
  });

  test("swiping Featured Hero sideways advances to the next slide", async () => {
    mount({
      respond: () => ok([rowOf([meta("tt1", "One"), meta("tt2", "Two")])]),
    });

    const hero = await screen.findByTestId("remote-home-hero");
    const region = within(hero).getByRole("region", { name: "Featured" });
    expect(within(region).getByRole("heading", { name: "One" })).toBeInTheDocument();

    fireEvent.pointerDown(region, { pointerId: 1, clientX: 250, clientY: 200 });
    fireEvent.pointerUp(region, { pointerId: 1, clientX: 120, clientY: 205 });

    await waitFor(() => expect(within(region).getByRole("heading", { name: "Two" })).toBeInTheDocument());
  });

  test("Continue watching draws an entry whose Addon is gone like any other, and presses it", async () => {
    const playable: ContinueEntry = {
      video: { id: "tt1:1:1", name: "Pilot", season: 1, episode: 1, thumbnail: null, airDate: null },
      title: {
        addon: "cinemeta",
        id: "tt1",
        type: "series",
        name: "One",
        poster: null,
        background: null,
        logo: "https://images.test/one-logo.png",
      },
      position: 300,
      duration: 600,
      watched: false,
      upNext: true,
    };
    const orphanEntry: ContinueEntry = {
      ...playable,
      video: { ...playable.video, id: "tt2:1:1" },
      title: { ...playable.title, id: "tt2", name: "Two", addon: "gone" },
    };
    const { pushes } = mount({
      snapshot: { ...SNAPSHOT, continueWatching: [playable, orphanEntry] },
    });

    const row = await screen.findByTestId("remote-continue");
    expect(within(row).getAllByText(wideCardNote(orphanEntry))).toHaveLength(2);
    expect(screen.getByTestId("resume-tt2:1:1")).toBeEnabled();

    fireEvent.click(screen.getByTestId("resume-tt1:1:1"));
    expect(pushes).toEqual([
      titleLevel({
        addon: "cinemeta",
        id: "tt1",
        type: "series",
        name: "One",
        logo: playable.title.logo,
      }),
    ]);
  });

  test("failed Catalog row draws PhoneAddonNotice and retries through session.home.page", async () => {
    const failure = { kind: "fetch", detail: "timed out" } as const;
    let attempt = 0;
    const { host } = mount({
      respond: (action: Action) => {
        if (action.type !== "browse_catalog") {
          return { snapshots: [], answer: null };
        }
        attempt += 1;
        return attempt === 1
          ? ok([{ ...rowOf([]), failure }])
          : ok([rowOf([meta("tt9", "Recovered")])]);
      },
    });

    const row = await screen.findByTestId("remote-row-cinemeta/movie/top");
    expect(within(row).getByRole("status")).toHaveTextContent(explain(failure));

    fireEvent.click(within(row).getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("card-cinemeta-tt9")).toBeInTheDocument();
    expect(host.asked("browse_catalog")).toHaveLength(2);
  });

  test("no declared Catalogs draws empty state and Open Addons jumps to addons", async () => {
    const noCatalogs = { ...NOTHING, addons: [] };
    const { choose } = mount({ snapshot: noCatalogs });
    const expected = marqueeHomeEmptyState(noCatalogs, 0)!;

    const empty = await screen.findByTestId("remote-empty");
    expect(empty).toHaveTextContent(expected.title);
    fireEvent.click(within(empty).getByRole("button", { name: "Open Addons" }));
    expect(choose).toHaveBeenCalledWith("addons");
  });

  test("Featured Hero rotates on FEATURE_CLOCK_MS across FEATURE_ROTATION_MS and wraps at the end", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    mount({
      respond: () => ok([rowOf([meta("tt1", "One"), meta("tt2", "Two")])]),
    });

    const hero = await screen.findByTestId("remote-home-hero");
    const region = within(hero).getByRole("region", { name: "Featured" });
    expect(within(region).getByRole("heading", { name: "One" })).toBeInTheDocument();

    act(() => vi.advanceTimersByTime(FEATURE_ROTATION_MS));
    expect(within(region).getByRole("heading", { name: "Two" })).toBeInTheDocument();

    act(() => vi.advanceTimersByTime(FEATURE_ROTATION_MS));
    expect(within(region).getByRole("heading", { name: "One" })).toBeInTheDocument();
  });

  test("leaving Home and returning keeps cached rows without re-asking, and Catalog changes sync incrementally", async () => {
    const OTHER: AddonCatalog = { type: "movie", id: "other", name: "Other", extra: [] };
    const host = new FakeHost(SNAPSHOT, (action) => {
      if (action.type !== "browse_catalog") {
        return { snapshots: [], answer: null };
      }
      return action.catalog.id === "top"
        ? ok([rowOf([meta("tt1", "One")])])
        : ok([
            {
              addon: "cinemeta",
              type: "movie",
              id: "other",
              name: "Other",
              sent: 1,
              metas: [meta("tt9", "Nine")],
              failure: null,
            },
          ]);
    });
    const session = new Session(doorOf(host));

    function Attached() {
      useEffect(() => session.start(), []);
      const state = useSyncExternalStore(session.subscribe, session.getState);
      return <Home session={session} state={state} push={() => "l1"} choose={() => {}} />;
    }

    const first = render(<Attached />);
    await screen.findByTestId("card-cinemeta-tt1");
    const initialAsks = host.asked("browse_catalog").length;
    first.unmount();

    // Returning to Home keeps cached rows and asks nothing again.
    render(<Attached />);
    expect(await screen.findByTestId("card-cinemeta-tt1")).toBeInTheDocument();
    await act(async () => {
      await Promise.resolve();
    });
    expect(host.asked("browse_catalog")).toHaveLength(initialAsks);

    // Incremental catalog sync keeps surviving rows and asks only for the new Catalog.
    act(() => {
      host.publish({
        ...SNAPSHOT,
        revision: 2,
        addons: [{ ...CINEMETA, catalogs: [TOP, OTHER] }],
      });
    });

    expect(await screen.findByTestId("card-cinemeta-tt9")).toBeInTheDocument();
    expect(screen.getByTestId("card-cinemeta-tt1")).toBeInTheDocument();
    expect(host.asked("browse_catalog").slice(initialAsks)).toEqual([
      {
        type: "browse_catalog",
        addon: "cinemeta",
        catalog: { type: "movie", id: "other" },
        extra: [],
      },
    ]);
  });

  test("Continue watching draws one card per Host entry, and watchProgress alone draws no rail", async () => {
    const entry: ContinueEntry = {
      video: { id: "tt1:1:1", name: "Pilot", season: 1, episode: 1, thumbnail: null, airDate: null },
      title: {
        addon: "cinemeta",
        id: "tt1",
        type: "series",
        name: "One",
        poster: null,
        background: null,
      },
      position: 300,
      duration: 600,
      watched: false,
      upNext: false,
    };
    mount({
      snapshot: {
        ...SNAPSHOT,
        continueWatching: [entry],
        watchProgress: [
          entry,
          { ...entry, video: { ...entry.video, id: "tt1:1:2", name: "Second", episode: 2 } },
        ],
      },
    });

    await screen.findByTestId("resume-tt1:1:1");
    expect(screen.queryByTestId("resume-tt1:1:2")).toBeNull();

    cleanup();

    mount({
      snapshot: { ...SNAPSHOT, continueWatching: [], watchProgress: [entry] },
    });
    await screen.findByTestId("remote-home");
    expect(screen.queryByTestId("remote-continue")).toBeNull();
  });

  test("empty Catalog row draws its header and empty copy", async () => {
    mount({
      respond: () => ok([rowOf([], 0)]),
    });

    const row = await screen.findByTestId("remote-row-cinemeta/movie/top");
    expect(within(row).getByText("No Titles answered from this Catalog.")).toBeInTheDocument();
    expect(within(row).queryByTestId("more-card-cinemeta/movie/top")).toBeNull();
  });

  test("More reveals held cards with no Action, then pages with skip, turns Try again on failure, and disappears when done", async () => {
    const PAGEABLE: AddonCatalog = {
      type: "movie",
      id: "top",
      name: "Popular",
      extra: [{ name: "skip", isRequired: false, options: [] }],
    };
    const many = (from: number, count: number) =>
      Array.from({ length: count }, (_, index) => meta(`tt${from + index}`, `Title ${from + index}`));
    let pageCalls = 0;
    let releasePage: (value: Response) => void = () => undefined;
    const { host } = mount({
      snapshot: { ...SNAPSHOT, addons: [{ ...CINEMETA, catalogs: [PAGEABLE] }] },
      respond: (action: Action) => {
        if (action.type !== "browse_catalog") {
          return { snapshots: [], answer: null };
        }
        pageCalls += 1;
        if (pageCalls === 1) {
          return ok([rowOf(many(0, 25))]);
        }
        return new Promise<Response>((resolve) => {
          releasePage = resolve;
        });
      },
    });

    const row = await screen.findByTestId("remote-row-cinemeta/movie/top");
    expect(within(row).getByTestId("card-cinemeta-tt19")).toBeInTheDocument();
    expect(within(row).queryByTestId("card-cinemeta-tt20")).toBeNull();

    // First press reveals the 5 held cards without sending an Action.
    const more = within(row).getByTestId("more-card-cinemeta/movie/top");
    fireEvent.click(more);
    expect(host.asked("browse_catalog")).toHaveLength(1);
    expect(within(row).getByTestId("card-cinemeta-tt24")).toBeInTheDocument();

    // Second press asks skip=25, stays busy and ignores a duplicate press.
    fireEvent.click(more);
    expect(more).toHaveAttribute("aria-busy", "true");
    expect(more).toHaveTextContent("Reading…");
    fireEvent.click(more);
    expect(host.asked("browse_catalog")).toHaveLength(2);
    expect(host.asked("browse_catalog")[1]).toMatchObject({
      type: "browse_catalog",
      extra: [{ name: "skip", value: "25" }],
    });

    // Fail the page: card becomes Try again and keeps the 25 cards.
    await act(async () => {
      releasePage(ok([{ ...rowOf([]), failure: { kind: "fetch", detail: "down" } }]));
    });
    expect(more).toHaveTextContent("Try again");
    expect(within(row).getByTestId("card-cinemeta-tt24")).toBeInTheDocument();

    // Retry returns 3 new cards.
    fireEvent.click(more);
    await act(async () => {
      releasePage(ok([rowOf(many(25, 3))]));
    });
    expect(await within(row).findByTestId("card-cinemeta-tt27")).toBeInTheDocument();

    // Next page is empty: More card leaves.
    fireEvent.click(within(row).getByTestId("more-card-cinemeta/movie/top"));
    await act(async () => {
      releasePage(ok([rowOf([], 0)]));
    });
    await waitFor(() =>
      expect(within(row).queryByTestId("more-card-cinemeta/movie/top")).toBeNull(),
    );
  });

  test("a Catalog with no skip and nothing held back draws no More card", async () => {
    mount({
      respond: () => ok([rowOf([meta("tt1", "One"), meta("tt2", "Two")])]),
    });

    const row = await screen.findByTestId("remote-row-cinemeta/movie/top");
    expect(within(row).queryByTestId("more-card-cinemeta/movie/top")).toBeNull();
  });
});
