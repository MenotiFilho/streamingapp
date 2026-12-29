import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import { markNavigation, markPointer } from "../../core/inputModality";
import { SNAPSHOT_EVENT } from "../../core/wire";
import type {
  Action,
  AddonManifest,
  MetaPreview,
  PlaybackSnapshot,
  Snapshot,
  Stream,
  Title,
} from "../../core/wire";
import { TauriLink, type Transport } from "../tauriLink";
import { MarqueeEntry } from "./MarqueeEntry";
import { NO_TITLE_FACTS } from "../../core/testing/titleFacts";

/**
 * The gate's one journey (`docs/agents/testing.md`): Home → Title → Streams →
 * play → OSD → Stop → Title, with every Action at the boundary and focus
 * restored where it was left.
 *
 * The DOM is the harness: a card is found and pressed, and the assertions are
 * the Actions the fake Host was sent, the Level on the stack, and the control
 * that holds focus (ADR-0032).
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
  vi.restoreAllMocks();
});

const CINEMETA: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [
    { name: "catalog", types: ["series"], idPrefixes: ["tt"] },
    { name: "meta", types: ["series"], idPrefixes: ["tt"] },
  ],
  types: ["series"],
  catalogs: [
    {
      type: "series",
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

const TORRENTIO: AddonManifest = {
  ...CINEMETA,
  id: "torrentio",
  name: "Torrentio",
  resources: [{ name: "stream", types: ["series"], idPrefixes: ["tt"] }],
  catalogs: [],
};

const IDLE: PlaybackSnapshot = {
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
};

const SNAPSHOT: Snapshot = {
  revision: 1,
  profiles: [],
  openProfile: null,
  signInAgainToSwitch: false,
  playback: IDLE,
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
  addons: [CINEMETA, TORRENTIO],
  featuredCatalog: { addon: "cinemeta", catalog: { type: "series", id: "top" } },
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

const PREVIEW: MetaPreview = {
  id: "tt0903747",
  type: "series",
  name: "Breaking Bad",
  poster: "https://images.test/bb-poster.jpg",
  posterShape: "poster",
  background: "https://images.test/bb-backdrop.jpg",
  releaseInfo: "2008",
  imdbRating: "9.5",
  genres: ["Crime"],
  description: "A chemistry teacher turns to crime.",
};

const SERIES: Title = {
  addon: "cinemeta",
  id: "tt0903747",
  ...NO_TITLE_FACTS,
  key: { kind: "addon", addon: "cinemeta", id: "tt0903747" },
  type: "series",
  name: "Breaking Bad",
  poster: PREVIEW.poster,
  background: PREVIEW.background ?? null,
  logo: null,
  description: PREVIEW.description,
  releaseInfo: "2008",
  runtime: "49 min",
  imdbRating: "9.5",
  genres: ["Crime"],
  videos: [
    {
      id: "tt0903747:1:1",
      name: "Pilot",
      season: 1,
      episode: 1,
      thumbnail: null,
      airDate: null,
    },
  ],
};

const STREAM: Stream = {
  name: "Torrentio\n4k HDR",
  description: "Breaking Bad S01E01 2160p BluRay",
  playback: { kind: "direct", url: "https://stream.example.org/bb-s1e1.mkv" },
  filename: "Breaking.Bad.S01E01.2160p.mkv",
  bingeGroup: null,
};

const PLAYING: PlaybackSnapshot = {
  ...IDLE,
  state: "playing",
  nowPlaying: {
    video: { type: "series", id: "tt0903747:1:1" },
    addon: "torrentio",
    name: STREAM.name,
    description: STREAM.description,
    filename: STREAM.filename,
    bingeGroup: null,
  },
  episode: { season: 1, episode: 1 },
  position: 60,
  duration: 2940,
  volume: 60,
  muted: false,
  speed: 1,
  subtitleDelay: 0,
};

function answerFor(action: Action): unknown {
  switch (action.type) {
    case "browse_catalog":
      return {
        catalogs: [
          {
            addon: "cinemeta",
            type: "series",
            id: "top",
            name: "Popular",
            sent: 1,
            metas: [PREVIEW],
            failure: null,
          },
        ],
      };
    case "search_catalogs":
      return {
        catalogs: [
          {
            addon: "cinemeta",
            type: "series",
            id: "top",
            name: "Popular",
            sent: 1,
            metas: [PREVIEW],
            failure: null,
          },
        ],
      };
    case "discover":
      return {
        discover: [
          {
            type: action.kind,
            sent: 1,
            metas: [{ ...PREVIEW, id: "tmdb:1396", type: action.kind }],
            failure: null,
          },
        ],
      };
    case "library":
      return {
        library: {
          entries: [
            {
              id: "tt0903747",
              name: "Breaking Bad",
              type: "series",
              poster: PREVIEW.poster,
              posterShape: "poster",
              mtime: 1,
              videoId: null,
              position: null,
              duration: null,
              continueWatching: false,
            },
          ],
          failure: null,
        },
      };
    case "open_title":
    case "open_discovered_title":
      return { title: SERIES };
    case "find_streams":
      return { streams: [{ addon: "torrentio", streams: [STREAM], failure: null }] };
    default:
      return null;
  }
}

function fakeHost(
  initial: Snapshot = SNAPSHOT,
  stop?: Promise<Snapshot[]>,
  answers: (action: Action) => unknown = answerFor,
) {
  const invocations: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const listeners = new Map<string, (event: { payload: Snapshot }) => void>();
  let current = initial;

  const transport: Transport = {
    invoke: async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
      invocations.push({ command, args });
      if (command === "snapshot") {
        return current as T;
      }
      const action = (args?.envelope as { action: Action }).action;
      if (stop && action.type === "stop_playback") {
        return { snapshots: await stop, answer: null } as T;
      }
      return { snapshots: [], answer: answers(action) } as T;
    },
    listen: async <T,>(event: string, handler: (event: { payload: T }) => void) => {
      const listener = handler as (event: { payload: Snapshot }) => void;
      listeners.set(event, listener);
      return () => {
        if (listeners.get(event) === listener) {
          listeners.delete(event);
        }
      };
    },
  };

  return {
    client: new TauriLink(transport),
    actions(): Action[] {
      return invocations
        .filter(({ command }) => command === "dispatch")
        .map(({ args }) => (args?.envelope as { action: Action }).action);
    },
    async publish(next: Snapshot) {
      current = next;
      await act(async () => {
        listeners.get(SNAPSHOT_EVENT)?.({ payload: next });
        await Promise.resolve();
      });
    },
  };
}

/** A D-pad's OK on a control: it holds focus, and it is activated. */
function activate(control: HTMLElement): void {
  act(() => control.focus());
  fireEvent.click(control);
}

const back = () => fireEvent.keyDown(document, { key: "Escape" });

// A journey walks a dozen levels end to end; under a loaded CI machine the
// default 5 s per test is too tight for it, though no single step is slow.
const JOURNEY_TIMEOUT_MS = 20_000;

describe("the Marquee journey", () => {
  test("Title → More like this → Title → Back lands on the card", async () => {
    const source: Snapshot = {
      ...SNAPSHOT,
      addons: [
        {
          ...CINEMETA,
          catalogs: [
            ...CINEMETA.catalogs,
            {
              type: "series",
              id: "alike",
              name: "Alike",
              extra: [{ name: "similar", isRequired: true, options: [] }],
            },
          ],
        },
        TORRENTIO,
      ],
      metadataSource: { chosen: "cinemeta", inEffect: "cinemeta", choices: ["cinemeta"] },
    };
    const keyed: Title = { ...SERIES, id: "tmdb:1396", key: { kind: "tmdb", id: 1396 } };
    const alike = { ...PREVIEW, id: "tmdb:60059", name: "Better Call Saul" };
    const host = fakeHost(source, undefined, (action) => {
      if (action.type === "browse_catalog" && action.catalog.id === "alike") {
        const catalog = { addon: "cinemeta", type: "series", id: "alike", name: "Alike" };
        return { catalogs: [{ ...catalog, sent: 1, metas: [alike], failure: null }] };
      }
      if (action.type === "open_title") {
        return action.title.id === alike.id
          ? { title: { ...keyed, id: alike.id, key: { kind: "tmdb", id: 60059 }, name: alike.name } }
          : { title: keyed };
      }
      return answerFor(action);
    });
    render(<MarqueeEntry client={host.client} />);
    activate(await screen.findByTestId("card-cinemeta-tt0903747"));
    await screen.findByTestId("title-tmdb:1396");

    const row = await screen.findByRole("list", { name: "More like this" });
    const card = within(row).getByRole("button", { name: alike.name });
    activate(card);
    await screen.findByTestId("title-tmdb:60059");

    back();
    await waitFor(() => expect(screen.queryByTestId("title-tmdb:60059")).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(card));
  }, JOURNEY_TIMEOUT_MS);

  test("Home → Title → Streams → play → OSD → Stop → Title, with focus restored", async () => {
    const host = fakeHost();
    render(<MarqueeEntry client={host.client} />);

    const card = await screen.findByTestId("card-cinemeta-tt0903747");
    activate(card);

    const episode = await screen.findByTestId("episode-tt0903747:1:1");
    expect(host.actions()).toContainEqual({
      type: "open_title",
      addon: "cinemeta",
      title: { type: "series", id: "tt0903747" },
      preview: expect.objectContaining({ id: "tt0903747", type: "series" }),
    });
    activate(episode);

    const candidate = within(await screen.findByTestId("candidate-torrentio-0")).getByRole(
      "button",
    );
    expect(host.actions()).toContainEqual({
      type: "find_streams",
      video: { type: "series", id: "tt0903747:1:1" },
    });
    activate(candidate);
    await waitFor(() =>
      expect(host.actions()).toContainEqual(
        expect.objectContaining({
          type: "play_stream",
          video: { type: "series", id: "tt0903747:1:1" },
          addon: "torrentio",
          stream: STREAM,
        }),
      ),
    );

    await host.publish({ ...SNAPSHOT, revision: 2, playback: PLAYING });
    await screen.findByTestId("shell-player");
    expect(screen.getByTestId("shell-osd")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Pause" })).toHaveFocus(),
    );

    // Stop is the OSD's own way out.
    activate(screen.getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(host.actions()).toContainEqual({ type: "stop_playback" }),
    );
    await host.publish({ ...SNAPSHOT, revision: 3 });
    await waitFor(() =>
      expect(screen.queryByTestId("shell-player")).not.toBeInTheDocument(),
    );

    // The list the Stream was chosen from is still there (#27), on its row.
    await waitFor(() => expect(candidate).toHaveFocus());

    back();
    await waitFor(() => expect(screen.queryByTestId("streams")).not.toBeInTheDocument());
    expect(screen.getByTestId("title-tt0903747")).toBeInTheDocument();
    await waitFor(() =>
      expect(episode, "the episode the Streams were opened from").toHaveFocus(),
    );

    back();
    await waitFor(() =>
      expect(screen.queryByTestId("title-tt0903747")).not.toBeInTheDocument(),
    );
    await waitFor(() => expect(card, "the card the Title was opened from").toHaveFocus());
  }, JOURNEY_TIMEOUT_MS);

  const RESUMABLE = {
    video: SERIES.videos[0]!,
    title: {
      addon: "cinemeta",
      id: SERIES.id,
      type: "series",
      name: SERIES.name,
      poster: SERIES.poster,
      background: SERIES.background,
      logo: null,
    },
    position: 60,
    duration: 2940,
    watched: false,
    upNext: false,
  };

  /** Home → Title → Choose stream → play, leaving the player on screen. */
  async function playFromChooseStream() {
    const host = fakeHost();
    render(<MarqueeEntry client={host.client} />);
    activate(await screen.findByTestId("card-cinemeta-tt0903747"));
    activate(await screen.findByTestId("title-choose-stream"));
    const candidate = within(await screen.findByTestId("candidate-torrentio-0")).getByRole(
      "button",
    );
    activate(candidate);
    await host.publish({ ...SNAPSHOT, revision: 2, playback: PLAYING });
    await screen.findByTestId("shell-player");
    return { host, candidate };
  }

  test("after leaving a Stream that can be resumed, the Title's focus is on Resume", async () => {
    const { host, candidate } = await playFromChooseStream();

    activate(screen.getByRole("button", { name: "Close" }));
    await host.publish({ ...SNAPSHOT, revision: 3, continueWatching: [RESUMABLE] });
    await waitFor(() => expect(candidate, "the played row first (#431)").toHaveFocus());

    back();

    await waitFor(() => expect(screen.getByTestId("title-main")).toHaveFocus());
    expect(screen.getByTestId("title-main")).toHaveTextContent("Resume");

    // Once: the person's next move stands.
    act(() => screen.getByTestId("title-choose-stream").focus());
    await host.publish({ ...SNAPSHOT, revision: 4, continueWatching: [RESUMABLE] });
    expect(screen.getByTestId("title-choose-stream")).toHaveFocus();
  }, JOURNEY_TIMEOUT_MS);

  test("after leaving a Stream with nothing to resume, the Title's focus is where it was", async () => {
    const { host, candidate } = await playFromChooseStream();

    activate(screen.getByRole("button", { name: "Close" }));
    await host.publish({ ...SNAPSHOT, revision: 3 });
    await waitFor(() => expect(candidate).toHaveFocus());
    back();

    await waitFor(() => expect(screen.getByTestId("title-choose-stream")).toHaveFocus());
  }, JOURNEY_TIMEOUT_MS);

  const HALF_WATCHED: Snapshot = { ...SNAPSHOT, continueWatching: [RESUMABLE] };

  test("a Stop answered after the person has moved leaves focus where they put it", async () => {
    const host = fakeHost(HALF_WATCHED);
    render(<MarqueeEntry client={host.client} />);
    activate(await screen.findByTestId("card-cinemeta-tt0903747"));
    activate(await screen.findByTestId("title-main"));
    await host.publish({ ...HALF_WATCHED, revision: 2, playback: PLAYING });
    await screen.findByTestId("shell-player");

    activate(screen.getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.getByTestId("title-main")).toHaveFocus());
    act(() => screen.getByTestId("title-choose-stream").focus());
    await host.publish({ ...HALF_WATCHED, revision: 3 });

    expect(screen.getByTestId("title-choose-stream")).toHaveFocus();
  }, JOURNEY_TIMEOUT_MS);

  test("a Stream begun before the Stop is answered has its player", async () => {
    let answer!: (snapshots: Snapshot[]) => void;
    const stopped = new Promise<Snapshot[]>((resolve) => {
      answer = resolve;
    });
    const host = fakeHost(HALF_WATCHED, stopped);
    render(<MarqueeEntry client={host.client} />);
    activate(await screen.findByTestId("card-cinemeta-tt0903747"));
    activate(await screen.findByTestId("title-main"));
    await host.publish({ ...HALF_WATCHED, revision: 2, playback: PLAYING });
    await screen.findByTestId("shell-player");
    activate(screen.getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("shell-player")).not.toBeInTheDocument());

    // The next Stream's Snapshot overtakes the idle one, which is then dropped.
    await host.publish({ ...HALF_WATCHED, revision: 4, playback: PLAYING });
    await act(async () => answer([{ ...HALF_WATCHED, revision: 3 }]));

    expect(await screen.findByTestId("shell-player")).toBeInTheDocument();
  }, JOURNEY_TIMEOUT_MS);

  test("the rail routes every destination, stays live beside a Settings part, and Back returns Home", async () => {
    const host = fakeHost();
    render(<MarqueeEntry client={host.client} />);
    await screen.findByTestId("home-screen");
    const rail = screen.getByRole("navigation", { name: "Destinations" });
    const choose = (name: string) => {
      const item = within(rail).getByRole("button", { name });
      activate(item);
      return item;
    };

    for (const [name, screenId] of [
      ["Discover", "discover-screen"],
      ["Search", "search-screen"],
      ["Library", "screen-library"],
      ["Addons", "addons-screen"],
      ["Settings", "settings-categories"],
    ] as const) {
      choose(name);
      expect(await screen.findByTestId(screenId)).toBeInTheDocument();
      // The rail hands focus to the page (#447).
      await waitFor(() =>
        expect(screen.getByTestId(screenId).contains(document.activeElement)).toBe(true),
      );
    }

    const part = screen.getByRole("button", { name: /Subtitle appearance/ });
    activate(part);
    expect(
      await screen.findByTestId("settings-sublevel-subtitle-appearance"),
    ).toBeInTheDocument();
    expect(rail.closest("[inert]")).toBeNull();

    choose("Addons");
    expect(await screen.findByTestId("addons-screen")).toBeInTheDocument();
    await waitFor(() =>
      expect(
        screen.queryByTestId("settings-sublevel-subtitle-appearance"),
      ).not.toBeInTheDocument(),
    );

    // Out to the rail, then to Home and into it (#491).
    act(() => markNavigation());
    back();
    expect(within(rail).getByRole("button", { name: "Addons" })).toHaveFocus();
    back();
    expect(await screen.findByTestId("home-screen")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByTestId("home-screen").contains(document.activeElement)).toBe(true),
    );
    markPointer();
  }, JOURNEY_TIMEOUT_MS);

  test("a Stream that failed to open is said beside Home, with no player", async () => {
    const host = fakeHost();
    render(<MarqueeEntry client={host.client} />);
    await screen.findByTestId("home-screen");

    await host.publish({
      ...SNAPSHOT,
      revision: 2,
      playback: { ...IDLE, failure: "The Stream could not be opened." },
    });

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The Stream could not be opened. Pick another Stream from the list.",
    );
    expect(screen.queryByTestId("shell-player")).not.toBeInTheDocument();
    expect(screen.getByTestId("home-screen")).toBeInTheDocument();
  });

  test.each([
    {
      destination: "Discover",
      card: "discover-card-tmdb:1396",
      protection: { backend: "file", tmdbHeld: true, stremioHeld: false },
      opens: { type: "open_discovered_title", key: expect.anything(), kind: "movie" },
    },
    {
      destination: "Search",
      card: "search-card-cinemeta-tt0903747",
      protection: SNAPSHOT.protection,
      opens: {
        type: "open_title",
        addon: "cinemeta",
        title: { type: "series", id: "tt0903747" },
        preview: expect.objectContaining({ id: "tt0903747", type: "series" }),
      },
    },
    {
      destination: "Library",
      card: "library-card-tt0903747",
      protection: { backend: "file", tmdbHeld: true, stremioHeld: true },
      opens: {
        type: "open_title",
        addon: "cinemeta",
        title: { type: "series", id: "tt0903747" },
        preview: expect.objectContaining({ id: "tt0903747", type: "series" }),
      },
    },
  ] as const)(
    "a card on $destination opens the same Title, and Back returns to the card",
    async ({ destination, card, protection, opens }) => {
      const host = fakeHost({ ...SNAPSHOT, protection });
      render(<MarqueeEntry client={host.client} />);

      fireEvent.click(await screen.findByRole("button", { name: destination }));
      if (destination === "Search") {
        fireEvent.change(await screen.findByLabelText("Search for a Title"), {
          target: { value: "breaking" },
        });
        fireEvent.submit(screen.getByRole("search", { name: "Search" }));
      }
      const pressed = await screen.findByTestId(card);
      activate(pressed);

      expect(await screen.findByTestId("title-tt0903747")).toBeInTheDocument();
      expect(host.actions()).toContainEqual(opens);
      activate(screen.getByTestId("episode-tt0903747:1:1"));
      await screen.findByTestId("candidate-torrentio-0");
      expect(host.actions()).toContainEqual({
        type: "find_streams",
        video: { type: "series", id: "tt0903747:1:1" },
      });

      back();
      await waitFor(() => expect(screen.queryByTestId("streams")).not.toBeInTheDocument());
      back();
      await waitFor(() =>
        expect(screen.queryByTestId("title-tt0903747")).not.toBeInTheDocument(),
      );
      await waitFor(() => expect(pressed).toHaveFocus());
    },
  );
});
