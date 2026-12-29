import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { useCallback, useRef, useState, type ReactNode } from "react";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { actionKey } from "../../core/actionKey";
import { HomeStore } from "../../core/homeStore";
import { ROW_BATCH } from "../../core/drawnRows";
import { NO_CANDIDATES } from "../../core/streamsList";
import type { Session } from "../../core/session";
import type { Action, AddonManifest, AddonStreams, Snapshot, Stream, StreamsSoFar, Title } from "../../core/wire";
import { ShellContext, type ActionOutcome, type ShellContextValue } from "../context";
import { quietSession } from "../session.testing";
import { useSpatialFocus } from "../useSpatialFocus";
import { MarqueeStreamsLoader, MarqueeStreamsScreen } from "./MarqueeStreams";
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
  vi.unstubAllGlobals();
});

const TORRENTIO: AddonManifest = {
  id: "torrentio",
  name: "Torrentio",
  version: "0.0.14",
  resources: [{ name: "stream", types: ["movie", "series"], idPrefixes: ["tt"] }],
  types: ["movie", "series"],
  catalogs: [],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

const COMET: AddonManifest = {
  ...TORRENTIO,
  id: "comet",
  name: "Comet",
};

const MEDIAFUSION: AddonManifest = {
  ...TORRENTIO,
  id: "mediafusion",
  name: "MediaFusion",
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
  addons: [TORRENTIO, COMET, MEDIAFUSION],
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

const SERIES: Title = {
  addon: "cinemeta",
  id: "tt11280740",
  ...NO_TITLE_FACTS,
  key: { kind: "addon", addon: "cinemeta", id: "tt11280740" },
  type: "series",
  name: "Severance",
  poster: null,
  background: "https://images.test/sev-backdrop.jpg",
  logo: "https://images.test/sev-logo.png",
  description: null,
  releaseInfo: "2022–",
  runtime: "49 min",
  imdbRating: "8.6",
  genres: ["Drama"],
  videos: [
    {
      id: "tt11280740:2:3",
      name: "Who Is Alive?",
      season: 2,
      episode: 3,
      thumbnail: null,
      airDate: "2025-01-31",
    },
  ],
};

const TORRENT_4K: Stream = {
  name: "Torrentio\n4k DV",
  description: "Severance S02E03 2160p\n👤 214 💾 8.4 GB ⚙️ ThePirateBay",
  playback: {
    kind: "torrent",
    infoHash: "a584351126afcf50d32be068f3c9a62550d41ecc",
    fileIdx: 0,
    sources: ["tracker:udp://tracker.example.org:1337"],
  },
  filename: "Severance.S02E03.2160p.ATVP.mkv",
  bingeGroup: "torrentio|4k",
};

const DIRECT_HD: Stream = {
  name: "Comet\n1080p",
  description: "Severance S02E03 1080p\n💾 1.8 GB 🌐 Comet · direct",
  playback: { kind: "direct", url: "https://comet.example/s2e3.mkv" },
  filename: "Severance.S02E03.1080p.mkv",
  bingeGroup: null,
};

const INVALID_URL: Stream = {
  name: "Torrentio\n4k HDR",
  description: "Severance S02E03 2160p",
  playback: { kind: "direct", url: "ftp://example.test/s2e3.mkv" },
  filename: "Severance.S02E03.Invalid.mkv",
  bingeGroup: null,
};

const UNSUPPORTED: Stream = {
  ...INVALID_URL,
  name: "Watch on YouTube",
  playback: { kind: "unsupported", location: "ytId" },
};

function harness(overrides: Partial<ShellContextValue> = {}) {
  const take = vi.fn(async (_action: Action) => null);
  const ask = (overrides.ask ??
    vi.fn(async (_action: Action) => ({ response: null, error: null }))) as ShellContextValue["ask"];
  const value: ShellContextValue = {
    session: quietSession(ask),
    snapshot: SNAPSHOT,
    error: null,
    destination: "home",
    chosenDestination: false,
    popover: null,
    pending: new Set<string>(),
    choose: vi.fn(),
    push: vi.fn(() => "level-1"),
    remove: vi.fn(),
    levelExists: vi.fn(() => true),
    pop: vi.fn(),
    back: vi.fn(),
    ask,
    take,
    hint: vi.fn(),
    home: new HomeStore(ask),
    setIntentHandler: vi.fn(),
    setBaseIntentHandler: vi.fn(() => () => {}),
    ...overrides,
  };

  return { value, take, ask };
}

function withShell(value: ShellContextValue, children: ReactNode) {
  return <ShellContext.Provider value={value}>{children}</ShellContext.Provider>;
}

describe("MarqueeStreamsScreen", () => {
  it("filters grouped Stream rows by Addon chip and preserves Host order", () => {
    const { value } = harness();
    render(
      withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[
            { addon: "torrentio", streams: [TORRENT_4K], failure: null },
            { addon: "comet", streams: [DIRECT_HD], failure: null },
          ]}
        />,
      ),
    );

    expect(screen.getByTestId("streams-torrentio")).toBeInTheDocument();
    expect(screen.getByTestId("streams-comet")).toBeInTheDocument();
    expect(screen.getByTestId("streams-filter-all")).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(screen.getByTestId("streams-filter-comet"));
    expect(screen.getByTestId("streams-filter-comet")).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByTestId("streams-torrentio")).toBeNull();
    expect(screen.getByTestId("streams-comet")).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("streams-filter-all"));
    expect(screen.getByTestId("streams-torrentio")).toBeInTheDocument();
    expect(screen.getByTestId("streams-comet")).toBeInTheDocument();
  });

  it("sends play_stream for playable candidates and locks every row while pending", async () => {
    let release!: () => void;
    const gate = new Promise<null>((resolve) => {
      release = () => resolve(null);
    });

    function PendingHarness() {
      const [pending, setPending] = useState<ReadonlySet<string>>(() => new Set());
      const take = useCallback(async (action: Action) => {
        setPending(new Set([actionKey(action)]));
        try {
          return await gate;
        } finally {
          setPending(new Set());
        }
      }, []);
      const { value } = harness({ pending, take });
      return withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[
            { addon: "torrentio", streams: [TORRENT_4K], failure: null },
            { addon: "comet", streams: [DIRECT_HD], failure: null },
          ]}
        />,
      );
    }

    render(<PendingHarness />);

    const firstButton = within(screen.getByTestId("candidate-torrentio-0")).getByRole("button");
    const secondButton = within(screen.getByTestId("candidate-comet-0")).getByRole("button");
    fireEvent.click(firstButton);

    await waitFor(() => expect(firstButton).toBeDisabled());
    expect(secondButton).toBeDisabled();

    await act(async () => {
      release();
      await gate;
    });
    await waitFor(() => expect(secondButton).toBeEnabled());
  });

  it("names a readable row by its facts then the Addon, and the focused one in full", () => {
    const { value } = harness();
    render(
      withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[{ addon: "torrentio", streams: [TORRENT_4K], failure: null }]}
        />,
      ),
    );

    const row = screen.getByRole("button", { name: "4K, Dolby Vision, 8.4 GB, Torrentio" });
    // Arriving focuses the first row, whose words are then shown in full.
    expect(row).toHaveFocus();
    expect(screen.getByTestId("stream-full-text")).toHaveTextContent("ThePirateBay");
    act(() => screen.getByTestId("streams-filter-all").focus());
    expect(screen.getByTestId("stream-full-text")).toBeEmptyDOMElement();
  });

  it("names a row's languages in full, the person's own first", () => {
    const { value } = harness({
      snapshot: {
        ...SNAPSHOT,
        preferences: { ...SNAPSHOT.preferences, audioLanguages: ["pt-BR"] },
      },
    });
    render(
      withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[
            {
              addon: "torrentio",
              streams: [{ ...TORRENT_4K, description: "🔊 EN, FR, DE, PT-BR\n🇮🇹" }],
              failure: null,
            },
          ]}
        />,
      ),
    );

    const row = screen.getByRole("button", { name: /Audio Portuguese \(Brazil\), English, French, German, Languages Italian, Torrentio/ });
    expect(row).toHaveTextContent("PT-BR EN FR +1");
  });

  it("draws every Stream in the Addon's own words where the Host says to", () => {
    const { value } = harness({
      snapshot: {
        ...SNAPSHOT,
        preferences: { ...SNAPSHOT.preferences, showAddonText: true },
      },
    });
    render(
      withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[{ addon: "torrentio", streams: [TORRENT_4K], failure: null }]}
        />,
      ),
    );

    expect(
      screen.getByRole("button", { name: /Severance\.S02E03\.2160p\.ATVP\.mkv/ }),
    ).toBeInTheDocument();
    expect(screen.queryByTestId("stream-full-text")).toBeNull();
  });

  it("groups by Addon and keeps its words and the filename, with no mark and no warning", () => {
    const { value } = harness({
      snapshot: {
        ...SNAPSHOT,
        preferences: { ...SNAPSHOT.preferences, showAddonText: true },
      },
    });
    render(
      withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[
            { addon: "torrentio", streams: [INVALID_URL], failure: null },
            { addon: "comet", streams: [DIRECT_HD], failure: null },
          ]}
        />,
      ),
    );

    const torrentio = screen.getByTestId("streams-torrentio");
    expect(torrentio).toHaveTextContent("Torrentio");
    expect(
      within(torrentio).getByText("Severance.S02E03.Invalid.mkv"),
    ).toBeInTheDocument();
    expect(within(torrentio).getByText("4k HDR")).toBeInTheDocument();
    expect(within(torrentio).queryByText(/unplayable/i)).not.toBeInTheDocument();

    const comet = screen.getByTestId("streams-comet");
    expect(within(comet).queryByLabelText(/request headers/i)).not.toBeInTheDocument();
    expect(within(comet).queryByText(/unplayable/i)).not.toBeInTheDocument();
  });

  it("keeps a failed Addon and an empty one on their own groups without blanking the rest", () => {
    const { value } = harness();
    render(
      withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[
            {
              addon: "torrentio",
              streams: [],
              failure: { kind: "fetch", detail: "the Addon answered with status 503" },
            },
            { addon: "mediafusion", streams: [], failure: null },
            { addon: "comet", streams: [DIRECT_HD], failure: null },
          ]}
        />,
      ),
    );

    expect(
      within(screen.getByTestId("streams-failure-torrentio")).getByText(/status 503/),
    ).toBeInTheDocument();
    expect(screen.getByTestId("streams-mediafusion")).toHaveTextContent(NO_CANDIDATES);
    expect(screen.getByTestId("candidate-comet-0")).toBeInTheDocument();
  });

  it("lists a torrent with no warning, and sends the whole Stream with its Addon and Title", async () => {
    const { value, take } = harness();
    render(
      withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[{ addon: "torrentio", streams: [TORRENT_4K], failure: null }]}
        />,
      ),
    );

    const row = screen.getByTestId("candidate-torrentio-0");
    expect(within(row).queryByLabelText(/Peer-to-peer/)).not.toBeInTheDocument();
    fireEvent.click(within(row).getByRole("button"));

    await waitFor(() => expect(take).toHaveBeenCalledTimes(1));
    expect(take.mock.calls[0]?.[0]).toMatchObject({
      type: "play_stream",
      video: { type: "series", id: "tt11280740:2:3" },
      addon: "torrentio",
      stream: TORRENT_4K,
      title: { id: "tt11280740", name: "Severance" },
    });
  });

  it("drops a second Stream pressed in the same tick, before the rows lock", async () => {
    let release!: () => void;
    const gate = new Promise<null>((resolve) => {
      release = () => resolve(null);
    });
    const take = vi.fn((_action: Action) => gate);
    const { value } = harness({ take });
    render(
      withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[
            { addon: "torrentio", streams: [TORRENT_4K], failure: null },
            { addon: "comet", streams: [DIRECT_HD], failure: null },
          ]}
        />,
      ),
    );
    const press = (testId: string) =>
      fireEvent.click(within(screen.getByTestId(testId)).getByRole("button"));

    // Both clicks in one act: the rows have not painted disabled yet, so the
    // control's own ref is what drops the second Stream.
    act(() => {
      press("candidate-torrentio-0");
      press("candidate-comet-0");
    });

    expect(take).toHaveBeenCalledTimes(1);
    expect(take.mock.calls[0]?.[0]).toMatchObject({ stream: TORRENT_4K });

    await act(async () => {
      release();
      await gate;
    });
    press("candidate-comet-0");
    await waitFor(() => expect(take).toHaveBeenCalledTimes(2));
    expect(take.mock.calls[1]?.[0]).toMatchObject({ stream: DIRECT_HD });
  });

  it("sends a candidate the Host will refuse like any other, and leaves its row pressable", async () => {
    const { value, take } = harness();
    render(
      withShell(
        value,
        <MarqueeStreamsScreen
          title={SERIES}
          video={SERIES.videos[0]!}
          groups={[
            {
              addon: "torrentio",
              streams: [INVALID_URL, UNSUPPORTED],
              failure: null,
            },
          ]}
        />,
      ),
    );

    for (const [index, stream] of [INVALID_URL, UNSUPPORTED].entries()) {
      const button = within(screen.getByTestId(`candidate-torrentio-${index}`)).getByRole("button");
      expect(button).toBeEnabled();
      fireEvent.click(button);
      await waitFor(() => expect(take).toHaveBeenCalledTimes(index + 1));
      expect(take.mock.calls[index]?.[0]).toMatchObject({ type: "play_stream", stream });
      await waitFor(() => expect(button).toBeEnabled());
    }
  });

  it("shows empty state when no configured Addon offers Streams", () => {
    const { value } = harness();
    render(
      withShell(
        value,
        <MarqueeStreamsScreen title={SERIES} video={SERIES.videos[0]!} groups={[]} />,
      ),
    );

    expect(screen.getByTestId("streams-none")).toHaveTextContent(
      "No configured Addon offers Streams for this Video.",
    );
  });
});

describe("MarqueeStreamsLoader per-Addon Try again and failure states", () => {
  it("shows AddonNotice with the Host reason and retries only the failed Addon on Try again", async () => {
    let calls = 0;
    const initialGroups: AddonStreams[] = [
      { addon: "torrentio", streams: [TORRENT_4K], failure: null },
      {
        addon: "mediafusion",
        streams: [],
        failure: { kind: "fetch", detail: "addon_unreachable" },
      },
    ];
    const retriedGroups: AddonStreams[] = [
      // Even if torrentio changed on the wire, retry replaces only mediafusion.
      { addon: "torrentio", streams: [], failure: { kind: "fetch", detail: "changed" } },
      { addon: "mediafusion", streams: [DIRECT_HD], failure: null },
    ];

    const ask = vi.fn(async (_action: Action): Promise<ActionOutcome> => {
      calls += 1;
      return {
        response: {
          snapshots: [],
          answer: { streams: calls === 1 ? initialGroups : retriedGroups },
        },
        error: null,
      };
    });
    const { value } = harness({ ask });

    render(withShell(value, <MarqueeStreamsLoader title={SERIES} video={SERIES.videos[0]!} />));

    const failure = await screen.findByTestId("streams-failure-mediafusion");
    expect(failure).toHaveTextContent("MediaFusion did not answer");
    expect(failure).toHaveTextContent("addon_unreachable");

    fireEvent.click(within(failure).getByRole("button", { name: "Try again" }));

    await waitFor(() =>
      expect(screen.getByTestId("candidate-mediafusion-0")).toBeInTheDocument(),
    );
    expect(ask).toHaveBeenCalledTimes(2);
    expect(screen.getByTestId("candidate-torrentio-0")).toBeInTheDocument();
  });

  it("shows an error EmptyState when find_streams itself fails and retries on Try again", async () => {
    let calls = 0;
    const ask = vi.fn(async (): Promise<ActionOutcome> => {
      calls += 1;
      if (calls === 1) {
        return { response: null, error: { kind: "unreachable", detail: "offline" } };
      }
      return {
        response: {
          snapshots: [],
          answer: { streams: [{ addon: "torrentio", streams: [TORRENT_4K], failure: null }] },
        },
        error: null,
      };
    });
    const { value } = harness({ ask });

    render(withShell(value, <MarqueeStreamsLoader title={SERIES} video={SERIES.videos[0]!} />));

    const alert = await screen.findByTestId("streams-failure");
    expect(alert).toHaveTextContent("offline");

    fireEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    await waitFor(() =>
      expect(screen.getByTestId("candidate-torrentio-0")).toBeInTheDocument(),
    );
  });
});

describe("MarqueeStreamsLoader focus", () => {
  const ANSWER: AddonStreams[] = [
    { addon: "torrentio", streams: [], failure: { kind: "fetch", detail: "down" } },
    { addon: "mediafusion", streams: [], failure: null },
    { addon: "comet", streams: [DIRECT_HD, TORRENT_4K], failure: null },
  ];

  /** The loader with its answer held until the test lets it arrive. */
  function loading(groups: AddonStreams[] = ANSWER, take?: ShellContextValue["take"]) {
    let arrive!: () => void;
    const ask = vi.fn(
      (_action: Action) =>
        new Promise<ActionOutcome>((resolve) => {
          arrive = () =>
            resolve({ response: { snapshots: [], answer: { streams: groups } }, error: null });
        }),
    );

    function Harness() {
      const [pending, setPending] = useState<ReadonlySet<string>>(() => new Set());
      const pendingTake = useCallback(async (action: Action) => {
        setPending(new Set([actionKey(action)]));
        try {
          return await (take ?? (async () => null))(action);
        } finally {
          setPending(new Set());
        }
      }, []);
      const { value } = harness({ ask, pending, take: pendingTake });
      return withShell(value, <MarqueeStreamsLoader title={SERIES} video={SERIES.videos[0]!} />);
    }

    const view = render(
      <>
        <button type="button">Full screen</button>
        <div data-testid="level">
          <Harness />
        </div>
      </>,
    );
    return { ...view, arrive: () => act(async () => arrive()) };
  }

  const row = (testId: string) => within(screen.getByTestId(testId)).getByRole("button");

  it("focuses the first Stream when the list arrives, past empty and failed groups", async () => {
    const { arrive } = loading();
    screen.getByRole("button", { name: "Back" }).focus();

    await arrive();

    expect(row("candidate-comet-0")).toHaveFocus();
  });

  it("keeps the same screen and panel when the list arrives", async () => {
    const { arrive } = loading();
    const before = [screen.getByTestId("streams"), screen.getByRole("dialog")];

    await arrive();

    expect(row("candidate-comet-0")).toBeInTheDocument();
    expect(screen.getByTestId("streams")).toBe(before[0]);
    expect(screen.getByRole("dialog")).toBe(before[1]);
  });

  it("does not take focus the person has moved elsewhere", async () => {
    const { arrive } = loading();
    screen.getByRole("button", { name: "Full screen" }).focus();

    await arrive();

    expect(screen.getByRole("button", { name: "Full screen" })).toHaveFocus();
  });

  it("does not take focus while something on top has the level inert", async () => {
    const { arrive } = loading();
    screen.getByTestId("level").setAttribute("inert", "");

    await arrive();

    expect(document.body).toHaveFocus();
  });

  it("leaves focus alone when no group has a Stream", async () => {
    const { arrive } = loading([ANSWER[0]!, ANSWER[1]!]);

    await arrive();

    expect(document.body).toHaveFocus();
  });

  it("leaves focus on the Addon filter when the filter changes", async () => {
    const { arrive } = loading();
    await arrive();

    for (const id of ["comet", "all"]) {
      const chip = screen.getByTestId(`streams-filter-${id}`);
      chip.focus();
      fireEvent.click(chip);
      expect(chip).toHaveFocus();
    }
  });

  it("marks only the pressed row as opening, and returns focus to it after a refusal", async () => {
    let refuse!: () => void;
    const refusal = new Promise<null>((resolve) => {
      refuse = () => resolve(null);
    });
    const { arrive } = loading(ANSWER, () => refusal);
    await arrive();
    const pressed = row("candidate-comet-1");
    pressed.focus();

    fireEvent.click(pressed);

    await waitFor(() => expect(pressed).toBeDisabled());
    expect(pressed).toHaveTextContent("Severance.S02E03.2160p.ATVP.mkv");
    expect(pressed).toHaveTextContent("Opening…");
    expect(pressed).toHaveAttribute("data-opening", "true");
    expect(row("candidate-comet-0")).not.toHaveAttribute("data-opening");
    // A browser drops the focus of a control that turns disabled; jsdom does not.
    pressed.blur();

    await act(async () => {
      refuse();
      await refusal;
    });

    await waitFor(() => expect(pressed).toBeEnabled());
    expect(pressed).toHaveFocus();
    expect(pressed).not.toHaveAttribute("data-opening");
  });
});

describe("MarqueeStreamsLoader while Addons are still answering (#437)", () => {
  function answering() {
    const told = new Set<(soFar: StreamsSoFar) => void>();
    const session = {
      onStreams: (handler: (soFar: StreamsSoFar) => void) => {
        told.add(handler);
        return () => told.delete(handler);
      },
    } as unknown as Session;
    let finish!: (groups: AddonStreams[]) => void;
    const ask = vi.fn(
      (_action: Action) =>
        new Promise<ActionOutcome>((resolve) => {
          finish = (streams) =>
            resolve({ response: { snapshots: [], answer: { streams } }, error: null });
        }),
    );
    const { value } = harness({ ask, session });
    render(withShell(value, <MarqueeStreamsLoader title={SERIES} video={SERIES.videos[0]!} />));
    return {
      tell: (groups: AddonStreams[], waiting: string[]) =>
        act(async () => {
          for (const handler of told) {
            handler({ video: { type: "series", id: "tt11280740:2:3" }, groups, waiting });
          }
        }),
      finish: (groups: AddonStreams[]) => act(async () => finish(groups)),
    };
  }

  const row = (testId: string) => within(screen.getByTestId(testId)).getByRole("button");
  const shownGroups = () =>
    screen.queryAllByTestId(/^streams-(torrentio|comet|mediafusion)$/).map((node) => node.dataset.testid);
  const comet: AddonStreams = { addon: "comet", streams: [DIRECT_HD], failure: null };
  const torrentio: AddonStreams = { addon: "torrentio", streams: [TORRENT_4K], failure: null };
  const nothing: AddonStreams = { addon: "mediafusion", streams: [], failure: null };

  it("names who is waited for, and says no Streams only once all have answered", async () => {
    const { tell, finish } = answering();

    await tell([], ["mediafusion", "comet"]);
    await tell([nothing], ["comet"]);

    expect(screen.getByTestId("streams-waiting")).toHaveTextContent("Waiting for Comet");
    expect(screen.queryByTestId("streams-none")).not.toBeInTheDocument();
    expect(screen.getByTestId("streams-loading")).toBeInTheDocument();

    await finish([nothing, { ...comet, streams: [] }]);

    expect(screen.getByTestId("streams-none")).toBeInTheDocument();
    expect(screen.getByTestId("streams-waiting")).toHaveTextContent("");
  });

  it("opens with the first group and focuses it once; a later group goes below", async () => {
    const { tell, finish } = answering();
    screen.getByRole("button", { name: "Back" }).focus();

    await tell([comet], ["torrentio", "mediafusion"]);
    expect(row("candidate-comet-0")).toHaveFocus();
    const focused = row("candidate-comet-0");

    await tell([torrentio], ["mediafusion"]);
    expect(focused).toHaveFocus();
    expect(shownGroups()).toEqual(["streams-comet", "streams-torrentio"]);

    await finish([torrentio, nothing, comet]);
    expect(row("candidate-comet-0")).toBe(focused);
    expect(focused).toHaveFocus();
    expect(shownGroups()).toEqual(["streams-comet", "streams-torrentio", "streams-mediafusion"]);
    expect(screen.getByTestId("streams-waiting")).toHaveTextContent("");
  });

  it("leaves focus on Back or a filter chip when more arrive", async () => {
    const { tell } = answering();
    await tell([comet], ["torrentio", "mediafusion"]);

    for (const control of [
      screen.getByRole("button", { name: "Back" }),
      screen.getByTestId("streams-filter-comet"),
    ]) {
      control.focus();
      await tell([torrentio], ["mediafusion"]);
      expect(control).toHaveFocus();
    }
  });
});

describe("MarqueeStreamsScreen with a long list (#436)", () => {
  const TOTAL = 1400;
  const long = (addon: string, count: number): AddonStreams => ({
    addon,
    failure: null,
    streams: Array.from({ length: count }, (_, index) => ({
      ...DIRECT_HD,
      filename: `${addon}-${index}.mkv`,
    })),
  });
  const GROUPS = [long("torrentio", 900), long("comet", TOTAL - 900)];

  // jsdom lays nothing out: the rows are stacked in the order they are drawn,
  // far below the window's fold so only focus can reach the end of them.
  beforeEach(() => {
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
      this: HTMLElement,
    ) {
      const [, addon, index] =
        /^candidate-(\w+)-(\d+)$/.exec(this.parentElement?.getAttribute("data-testid") ?? "") ?? [];
      const at = addon ? Number(index) + (addon === "comet" ? 900 : 0) : -1;
      const y = at < 0 ? 100_000 : 2_000 + at * 100;
      return { x: 0, y, top: y, left: 0, width: 800, height: 90, bottom: y + 90, right: 800 } as DOMRect;
    });
  });
  afterEach(() => vi.restoreAllMocks());

  function Level({ value, onBack }: { value: ShellContextValue; onBack: () => void }) {
    const root = useRef<HTMLDivElement>(null);
    useSpatialFocus({ root: () => root.current, levelKey: "streams", onBack });
    return (
      <div ref={root}>
        {withShell(
          value,
          <MarqueeStreamsScreen title={SERIES} video={SERIES.videos[0]!} groups={GROUPS} />,
        )}
      </div>
    );
  }

  const list = () => document.querySelectorAll<HTMLElement>("[data-grid-card]");
  const row = (testId: string) => within(screen.getByTestId(testId)).getByRole("button");

  it("walks Down past the first batch to the last Stream", () => {
    render(<Level value={harness().value} onBack={() => {}} />);
    expect(list()).toHaveLength(ROW_BATCH);

    // Each move measures every drawn row, so the walk is over a short list's
    // worth of seams, from the last drawn row on, then jumps to the end.
    for (let at = 0; at < ROW_BATCH * 2; at += 1) {
      fireEvent.keyDown(document, { key: "ArrowDown" });
    }
    expect(row(`candidate-torrentio-${ROW_BATCH * 2}`)).toHaveFocus();

    while (!screen.queryByTestId("candidate-comet-499")) {
      act(() => list()[list().length - 1]!.focus());
    }
    act(() => row("candidate-comet-498").focus());
    fireEvent.keyDown(document, { key: "ArrowDown" });
    expect(row("candidate-comet-499")).toHaveFocus();
  }, 30_000);

  it("hears Back as soon as the list is up, having drawn only a batch", () => {
    const onBack = vi.fn();
    render(<Level value={harness().value} onBack={onBack} />);

    fireEvent.keyDown(document, { key: "Escape" });

    expect(onBack).toHaveBeenCalledOnce();
    expect(list()).toHaveLength(ROW_BATCH);
  });

  it("draws the Stream playing with the first batch, and keeps it drawn after Stop", () => {
    const playing = harness({
      snapshot: {
        ...SNAPSHOT,
        playback: {
          ...SNAPSHOT.playback,
          state: "playing",
          nowPlaying: {
            video: { type: "series", id: SERIES.videos[0]!.id },
            addon: "torrentio",
            name: DIRECT_HD.name,
            description: DIRECT_HD.description,
            filename: "torrentio-899.mkv",
            bingeGroup: null,
          },
        },
      },
    }).value;
    const { rerender } = render(<Level value={playing} onBack={() => {}} />);
    expect(row("candidate-torrentio-899")).toHaveAttribute("aria-current", "true");
    act(() => row("candidate-torrentio-899").focus());

    rerender(<Level value={harness().value} onBack={() => {}} />);

    expect(row("candidate-torrentio-899")).toHaveFocus();
  });

  it("starts again from the top when the Addon filter changes, still saying the real count", () => {
    render(<Level value={harness().value} onBack={() => {}} />);
    act(() => list()[ROW_BATCH - 1]!.focus());
    expect(list().length).toBeGreaterThan(ROW_BATCH);

    fireEvent.click(screen.getByTestId("streams-filter-comet"));

    expect(list()).toHaveLength(ROW_BATCH);
    expect(screen.getByTestId("candidate-comet-0")).toHaveAttribute("aria-setsize", "500");
    expect(screen.getByRole("dialog")).toHaveTextContent("500 from Comet");
  });
});
