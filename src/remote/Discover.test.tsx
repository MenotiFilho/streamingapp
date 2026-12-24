import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { useState, useSyncExternalStore } from "react";
import { afterAll, beforeAll, describe, expect, test } from "vitest";

import { explain, type ActionError } from "../core/errors";
import type { HostLink } from "../core/link";
import type { NewLevel } from "../core/navigation";
import { useNavigation } from "../core/react/useNavigation";
import { Session } from "../core/session";
import { useSession } from "../core/react/useSession";
import type {
  Action,
  AddonCatalog,
  AddonManifest,
  CatalogRow,
  DiscoverRow,
  MetaPreview,
  Response,
  Snapshot,
} from "../core/wire";
import { Discover } from "./Discover";
import { FakeHost, type Respond } from "./fakeHost.testing";
import { NOTHING } from "./fakeSocket.testing";
import { RemoteLevel, titleLevel, type RemotePayload } from "./levels";

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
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

const WITH_KEY: Snapshot = {
  ...NOTHING,
  addons: [CINEMETA],
  protection: { backend: "file", tmdbHeld: true, stremioHeld: false },
};

function tmdbMeta(id: string, name: string, type: "movie" | "series" = "movie"): MetaPreview {
  return {
    id,
    type,
    name,
    poster: `https://images.test/${id}.jpg`,
    posterShape: "poster",
    releaseInfo: "2023",
    imdbRating: "7.8",
    genres: ["Drama"],
    description: `${name} description`,
  };
}

function discoverResponse(metas: MetaPreview[], sent = metas.length): Response {
  const row: DiscoverRow = {
    type: metas[0]?.type ?? "movie",
    sent,
    metas,
    failure: null,
  };
  return {
    snapshots: [],
    answer: {
      discover: [row],
    },
  };
}

function Show({
  link,
  pushes,
}: {
  link: HostLink;
  pushes: NewLevel<RemotePayload>[];
}) {
  const { session, state } = useSession(link);
  return (
    <Discover
      session={session}
      state={state}
      push={(level) => {
        pushes.push(level);
        return `level-${pushes.length}`;
      }}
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
  snapshot = WITH_KEY,
  respond = () => discoverResponse([tmdbMeta("tmdb:m1", "Dune")]),
}: {
  snapshot?: Snapshot;
  respond?: Respond;
} = {}) {
  const host = new FakeHost(snapshot, respond);
  const pushes: NewLevel<RemotePayload>[] = [];
  const view = render(<Show link={doorOf(host)} pushes={pushes} />);
  return { host, pushes, view };
}

describe("Discover over TMDB", () => {
  test("first mount shows From TMDB subtitle, asks Movies by default and opens Discovered Title without Addon on tap", async () => {
    const { host, pushes } = mount();

    const card = await screen.findByTestId("discover-card-tmdb:m1");
    expect(within(screen.getByTestId("remote-discover")).getByText("From TMDB")).toBeInTheDocument();
    expect(host.asked("discover")[0]).toEqual({
      type: "discover",
      kind: "movie",
      page: 1,
      sort: "popularity.desc",
    });

    fireEvent.click(card);
    expect(pushes).toEqual([
      titleLevel({ addon: null, id: "tmdb:m1", type: "movie", name: "Dune" }),
    ]);
  });

  test("switching Type dropdown to Series and selecting Genre and Sort updates the discover request", async () => {
    const { host } = mount({
      respond: (action: Action) => {
        if (action.type !== "discover") {
          return { snapshots: [], answer: null };
        }
        return action.kind === "series"
          ? discoverResponse([tmdbMeta("tmdb:s1", "Severance", "series")])
          : discoverResponse([tmdbMeta("tmdb:m1", "Dune")]);
      },
    });

    await screen.findByTestId("discover-card-tmdb:m1");

    const filters = screen.getByTestId("discover-filters");
    fireEvent.click(within(filters).getByRole("button", { name: /Sort/ }));
    fireEvent.click(await screen.findByRole("option", { name: "Highest rated" }));
    await waitFor(() =>
      expect(host.asked("discover")).toContainEqual({
        type: "discover",
        kind: "movie",
        page: 1,
        sort: "vote_average.desc",
      }),
    );

    fireEvent.click(within(filters).getByRole("button", { name: /Type/ }));
    fireEvent.click(await screen.findByRole("option", { name: "Series" }));

    expect(await screen.findByTestId("discover-card-tmdb:s1")).toBeInTheDocument();

    fireEvent.click(within(filters).getByRole("button", { name: /Genre/ }));
    fireEvent.click(await screen.findByRole("option", { name: "Drama" }));

    await waitFor(() =>
      expect(
        host.asked("discover").some(
          (a) =>
            a.type === "discover" &&
            a.kind === "series" &&
            a.genre === 18 &&
            a.sort === "vote_average.desc",
        ),
      ).toBe(true),
    );
  });

  test("pages automatically via useGridEnd, shows Reading on… while in flight, and stops when done", async () => {
    let releasePage2!: (value: Response) => void;
    const page2 = new Promise<Response>((resolve) => {
      releasePage2 = resolve;
    });
    const { host } = mount({
      respond: (action: Action) => {
        if (action.type !== "discover") {
          return { snapshots: [], answer: null };
        }
        if (action.page === 1) {
          return discoverResponse([tmdbMeta("tmdb:m1", "Dune")]);
        }
        if (action.page === 2) {
          return page2;
        }
        return discoverResponse([], 0);
      },
    });

    await screen.findByTestId("discover-card-tmdb:m1");

    await waitFor(() =>
      expect(host.asked("discover").filter((a) => a.page === 2)).toHaveLength(1),
    );
    expect(screen.getByRole("status")).toHaveTextContent("Reading on…");

    fireEvent.scroll(window);
    expect(host.asked("discover").filter((a) => a.page === 2)).toHaveLength(1);

    await act(async () => {
      releasePage2(discoverResponse([tmdbMeta("tmdb:m2", "Arrival")]));
      await page2;
    });

    expect(await screen.findByTestId("discover-card-tmdb:m2")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.queryByText("Reading on…")).not.toBeInTheDocument(),
    );
  });

  test("state (Type, Genre, Sort, and loaded pages) is kept across Back from a Title", async () => {
    const host = new FakeHost(WITH_KEY, (action: Action) => {
      if (action.type !== "discover") {
        return { snapshots: [], answer: null };
      }
      if (action.page === 1) {
        return discoverResponse([tmdbMeta("tmdb:m1", "Dune")]);
      }
      if (action.page === 2) {
        return discoverResponse([tmdbMeta("tmdb:m2", "Arrival")]);
      }
      return discoverResponse([], 0);
    });
    const session = new Session(doorOf(host));
    session.start();

    function Room() {
      const state = useSyncExternalStore(session.subscribe, session.getState);
      const [away, setAway] = useState(false);
      if (away) {
        return (
          <button type="button" onClick={() => setAway(false)}>
            Back from Title
          </button>
        );
      }
      return (
        <Discover
          session={session}
          state={state}
          push={() => {
            setAway(true);
            return "title-1";
          }}
        />
      );
    }

    render(<Room />);
    await screen.findByTestId("discover-card-tmdb:m1");

    const filters = screen.getByTestId("discover-filters");
    fireEvent.click(within(filters).getByRole("button", { name: /Genre/ }));
    fireEvent.click(await screen.findByRole("option", { name: "Drama" }));
    fireEvent.click(within(filters).getByRole("button", { name: /Sort/ }));
    fireEvent.click(await screen.findByRole("option", { name: "Highest rated" }));

    await screen.findByTestId("discover-card-tmdb:m2");
    const asksBeforeAway = host
      .asked("discover")
      .filter((a) => a.genre === 18 && a.sort === "vote_average.desc" && a.page === 1).length;

    fireEvent.click(screen.getByTestId("discover-card-tmdb:m2"));
    fireEvent.click(await screen.findByRole("button", { name: "Back from Title" }));

    expect(await screen.findByTestId("discover-card-tmdb:m2")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Genre: Drama" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Sort: Highest rated" })).toBeInTheDocument();
    expect(
      host
        .asked("discover")
        .filter((a) => a.genre === 18 && a.sort === "vote_average.desc" && a.page === 1),
    ).toHaveLength(asksBeforeAway);
  });

  test("draws a card no configured Addon can answer for like any other", async () => {
    mount({
      snapshot: { ...WITH_KEY, addons: [] },
    });

    const card = await screen.findByTestId("discover-card-tmdb:m1");
    expect(card).toBeEnabled();
  });

  test("draws PhoneAddonNotice on failure and retries cleanly", async () => {
    const failure: ActionError = { kind: "tmdb", detail: "TMDB rate limited" };
    let attempt = 0;
    const { host } = mount({
      respond: () => {
        attempt += 1;
        return attempt === 1
          ? {
              snapshots: [],
              answer: {
                discover: [{ type: "movie", sent: 0, metas: [], failure }],
              },
            }
          : discoverResponse([tmdbMeta("tmdb:m2", "Arrival")]);
      },
    });

    const notice = await screen.findByTestId("discover-failure");
    expect(notice).toHaveTextContent(explain(failure));

    fireEvent.click(within(notice).getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("discover-card-tmdb:m2")).toBeInTheDocument();
    expect(host.asked("discover").filter((a) => a.page === 1)).toHaveLength(2);
  });
});

const LONG_NAME = "Critically acclaimed pictures of the last twenty years";

function catalog(
  type: string,
  id: string,
  name: string,
  { genres = [] as string[], required = false, skip = true, search = false } = {},
): AddonCatalog {
  return {
    type,
    id,
    name,
    extra: [
      ...(genres.length > 0 ? [{ name: "genre", isRequired: required, options: genres }] : []),
      ...(skip ? [{ name: "skip", isRequired: false, options: [] }] : []),
      ...(search ? [{ name: "search", isRequired: true, options: [] }] : []),
    ],
  };
}

const SOURCE: AddonManifest = {
  ...CINEMETA,
  id: "reel",
  name: "Reel Index",
  catalogs: [
    catalog("movie", "popular", "Popular", { genres: ["Drama", "Noir"] }),
    catalog("movie", "acclaimed", LONG_NAME),
    catalog("movie", "find", "Find", { search: true }),
    catalog("series", "airing", "Airing"),
    catalog("series", "acclaimed", LONG_NAME),
  ],
};

const sourced = (inEffect: string | null, addon: AddonManifest = SOURCE): Snapshot => ({
  ...WITH_KEY,
  addons: [CINEMETA, addon],
  metadataSource: { chosen: addon.id, inEffect, choices: [addon.id] },
});

function catalogResponse(metas: MetaPreview[], failure: ActionError | null = null): Response {
  const row: CatalogRow = {
    addon: "reel",
    type: "movie",
    id: "popular",
    name: "Popular",
    sent: metas.length,
    metas,
    failure,
  };
  return { snapshots: [], answer: { catalogs: [row] } };
}

/** One card for the first page of any Catalog, nothing after it. */
const oneCard: Respond = (action) => {
  if (action.type === "discover") {
    return discoverResponse([tmdbMeta("tmdb:m1", "Dune")]);
  }
  if (action.type !== "browse_catalog") {
    return { snapshots: [], answer: null };
  }
  const skipped = action.extra.some((prop) => prop.name === "skip");
  return catalogResponse(
    skipped ? [] : [tmdbMeta(`reel:${action.catalog.id}`, "Solaris", action.catalog.type as "movie")],
  );
};

/** Discover with the levels it pushes drawn over it, as the Remote's room does. */
function Room({ link, pushes }: { link: HostLink; pushes: NewLevel<RemotePayload>[] }) {
  const { session, state } = useSession(link);
  const nav = useNavigation<RemotePayload>();
  const top = nav.levels[nav.levels.length - 1];
  return (
    <>
      <Discover
        session={session}
        state={state}
        push={(level) => {
          pushes.push(level);
          return level.payload.kind === "title" ? "title" : nav.push(level);
        }}
      />
      {top ? (
        <RemoteLevel level={top} session={session} state={state} push={nav.push} pop={nav.pop} />
      ) : null}
    </>
  );
}

function enter(snapshot: Snapshot, respond: Respond = oneCard) {
  const host = new FakeHost(snapshot, respond);
  const pushes: NewLevel<RemotePayload>[] = [];
  render(<Room link={doorOf(host)} pushes={pushes} />);
  return { host, pushes };
}

const press = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));

const choicesIn = (name: string) =>
  within(screen.getByRole("dialog", { name }))
    .getAllByRole("button")
    .filter((button) => button.hasAttribute("aria-pressed"))
    .map((button) => button.textContent);

async function choose(menu: "Catalog" | "Filter", option: string) {
  press(new RegExp(`^${menu}:`));
  const sheet = screen.getByRole("dialog", { name: menu });
  fireEvent.click(within(sheet).getByRole("button", { name: option }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

const lastAsk = (host: FakeHost) => host.asked("browse_catalog").at(-1);

describe("Discover over an Addon as the Metadata source", () => {
  test("reads the Addon's first Catalog, pages it by skip and opens a card with its preview", async () => {
    const { host, pushes } = enter(sourced("reel"));

    const card = await screen.findByTestId("discover-card-reel:popular");
    expect(screen.getByText("From Reel Index")).toBeInTheDocument();
    expect(host.asked("discover")).toEqual([]);
    await waitFor(() => expect(host.asked("browse_catalog")).toHaveLength(2));
    expect(host.asked("browse_catalog").map((ask) => ask.extra)).toEqual([
      [],
      [{ name: "skip", value: "1" }],
    ]);

    fireEvent.click(card);
    const preview = tmdbMeta("reel:popular", "Solaris");
    expect(pushes).toEqual([
      titleLevel({ addon: "reel", id: preview.id, type: "movie", name: "Solaris", preview }),
    ]);
  });

  test("Catalog and Filter are chosen from a sheet", async () => {
    const { host } = enter(sourced("reel"));
    await screen.findByTestId("discover-card-reel:popular");

    press(/^Filter:/);
    expect(choicesIn("Filter")).toEqual(["All", "Drama", "Noir"]);
    press("Close");

    await choose("Filter", "Noir");
    await waitFor(() =>
      expect(host.asked("browse_catalog").map((ask) => ask.extra)).toContainEqual([
        { name: "genre", value: "Noir" },
      ]),
    );

    press(/^Catalog:/);
    expect(choicesIn("Catalog")).toEqual(["Popular", LONG_NAME]);
    press("Close");

    await choose("Catalog", LONG_NAME);
    expect(await screen.findByTestId("discover-card-reel:acclaimed")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Filter:/ })).not.toBeInTheDocument();
  });

  test("changing Type keeps the Catalog of the same name", async () => {
    const { host } = enter(sourced("reel"));
    await screen.findByTestId("discover-card-reel:popular");
    await choose("Catalog", LONG_NAME);

    press(/^Type:/);
    fireEvent.click(await screen.findByRole("option", { name: "Series" }));

    expect(screen.getByRole("button", { name: `Catalog: ${LONG_NAME}` })).toBeInTheDocument();
    await waitFor(() => expect(lastAsk(host)?.catalog).toEqual({ type: "series", id: "acclaimed" }));
  });

  test("the empty copy names the Addon", async () => {
    enter(sourced("reel"), () => catalogResponse([]));

    const empty = await screen.findByTestId("discover-empty");
    expect(empty).toHaveTextContent("Reel Index returned no titles for this selection.");
  });

  test("the failure names the Addon", async () => {
    enter(sourced("reel"), () => catalogResponse([], { kind: "fetch", detail: "503" }));

    const notice = await screen.findByTestId("discover-failure");
    expect(notice).toHaveTextContent("Reel Index");
    expect(notice).not.toHaveTextContent("TMDB");
  });

  test("says so where the Addon has no Catalog of the Type, and asks nothing", async () => {
    const films = { ...SOURCE, catalogs: [catalog("series", "airing", "Airing")] };
    const { host } = enter(sourced("reel", films));

    const empty = await screen.findByTestId("discover-empty");
    expect(empty).toHaveTextContent("Reel Index has no movie catalog to browse here.");
    expect(screen.queryByRole("button", { name: /^Catalog:/ })).not.toBeInTheDocument();
    expect(host.asked("browse_catalog")).toEqual([]);
  });

  test("the source changing while the screen is open changes what is browsed", async () => {
    const { host } = enter(sourced(null));
    await screen.findByTestId("discover-card-tmdb:m1");

    act(() => host.publish(sourced("reel")));
    expect(await screen.findByTestId("discover-card-reel:popular")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Genre:/ })).not.toBeInTheDocument();

    press(/^Catalog:/);
    act(() => host.publish(sourced(null)));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByTestId("discover-card-tmdb:m1")).toBeInTheDocument();
    expect(screen.getByText("From TMDB")).toBeInTheDocument();
  });
});
