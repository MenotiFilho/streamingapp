import { ROW_BATCH } from "../core/drawnRows";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useEffect, useSyncExternalStore } from "react";
import { describe, expect, test, vi } from "vitest";

import { explain } from "../core/errors";
import { streamsEmptyState } from "../core/marqueeStreams";
import type { Session } from "../core/session";
import { Session as SessionClass } from "../core/session";
import { playStreamAction } from "../core/stream";
import type { AddonStreams, AddonManifest, Response, Snapshot, Stream, Title, Video } from "../core/wire";
import { FakeHost, type Respond } from "./fakeHost.testing";
import { NOTHING } from "./fakeSocket.testing";
import { StreamsScreen } from "./StreamsScreen";
import { NO_TITLE_FACTS } from "../core/testing/titleFacts";

const CINEMETA: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [{ name: "stream", types: ["movie", "series"], idPrefixes: ["tt"] }],
  types: ["movie", "series"],
  catalogs: [],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

const TORRENTIO: AddonManifest = {
  ...CINEMETA,
  id: "torrentio",
  name: "Torrentio",
};

const SNAPSHOT: Snapshot = { ...NOTHING, addons: [CINEMETA, TORRENTIO] };

const TITLE: Title = {
  addon: "cinemeta",
  id: "tt1",
  ...NO_TITLE_FACTS,
  key: { kind: "addon", addon: "cinemeta", id: "tt1" },
  type: "movie",
  name: "One",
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

const VIDEO: Video = {
  id: "tt1",
  name: null,
  season: null,
  episode: null,
  thumbnail: null,
  airDate: null,
};

const DIRECT: Stream = {
  name: "Torrentio\n4k DV",
  description: "A release, in the Addon's words.",
  playback: { kind: "direct", url: "https://example.test/film.mkv" },
  filename: "film.mkv",
  bingeGroup: null,
};

const OTHER: Stream = {
  ...DIRECT,
  name: "Cinemeta",
  filename: "other.mkv",
};

const TORRENT: Stream = {
  name: "Torrentio",
  description: null,
  playback: {
    kind: "torrent",
    infoHash: "0123456789abcdef0123456789abcdef01234567",
    fileIdx: 0,
    sources: [],
  },
  filename: "torrent.mkv",
  bingeGroup: null,
};

const HASH: Stream = {
  name: "Invalid address",
  description: null,
  playback: { kind: "direct", url: "ftp://example.test/film.mkv" },
  filename: null,
  bingeGroup: null,
};

function group(
  addon: string,
  streams: Stream[] = [],
  failure: AddonStreams["failure"] = null,
): AddonStreams {
  return { addon, streams, failure };
}

function answer(groups: AddonStreams[]): Response {
  return { snapshots: [], answer: { streams: groups } };
}

function Shown({ session, onOpened }: { session: Session; onOpened?: () => void }) {
  const state = useSyncExternalStore(session.subscribe, session.getState);
  useEffect(() => session.start(), [session]);
  return (
    <StreamsScreen
      title={TITLE}
      video={VIDEO}
      session={session}
      state={state}
      onOpened={onOpened ?? (() => undefined)}
    />
  );
}

function mount(respond: Respond) {
  const host = new FakeHost(SNAPSHOT, respond);
  const session = new SessionClass(host);
  const view = render(<Shown session={session} />);
  return { host, session, view };
}

async function mountAnswered(groups: AddonStreams[]) {
  const mounted = mount(() => answer(groups));
  await waitFor(() => expect(mounted.host.asked("find_streams")).toHaveLength(1));
  await flush();
  return mounted;
}

async function flush() {
  await act(async () => {
    await Promise.resolve();
  });
  await act(async () => {
    await Promise.resolve();
  });
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => {
    resolve = r;
  });
  return { promise, resolve };
}

function rowButton(addon: string, index: number): HTMLElement {
  // The row leads; the control that reads its full text follows it.
  return within(screen.getByTestId(`candidate-${addon}-${index}`)).getAllByRole("button")[0]!;
}

function groupOrder(): Array<string | null> {
  return screen
    .getAllByTestId(/^streams-(cinemeta|torrentio)$/)
    .map((element) => element.getAttribute("data-addon"));
}

describe("standard rows", () => {
  const READABLE: Stream = {
    ...DIRECT,
    filename: "One.2020.1080p.WEB-DL.mkv",
    description: "👤 12 💾 2 GB ⚙️ Indexer",
  };

  test("names the row by its facts then the Addon, and a tap reads it in full without playing", async () => {
    const { host } = await mountAnswered([group("torrentio", [READABLE])]);

    expect(
      screen.getByRole("button", { name: "1080p, WEB-DL, Dolby Vision, 2 GB, Torrentio" }),
    ).toBeInTheDocument();
    expect(screen.queryByTestId("stream-full-text")).toBeNull();

    const toggle = screen.getByRole("button", { name: "Full text" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByTestId("stream-full-text")).toHaveTextContent("Indexer");
    expect(host.asked("play_stream")).toHaveLength(0);
  });

  test("names a row's languages in full, the person's own first", async () => {
    const { host } = await mountAnswered([
      group("torrentio", [{ ...READABLE, description: "💬 EN, FR, DE, PT-BR" }]),
    ]);

    await act(async () => {
      host.publish({
        ...SNAPSHOT,
        revision: 2,
        preferences: { ...SNAPSHOT.preferences, subtitleLanguages: ["pt-BR"] },
      });
      await Promise.resolve();
    });

    const row = screen.getByRole("button", {
      name: /Subtitles Portuguese \(Brazil\), English, French, German, Torrentio/,
    });
    expect(row).toHaveTextContent("PT-BR EN FR +1");
  });

  test("draws the Addon's own words where the Host says to", async () => {
    const { host } = await mountAnswered([group("torrentio", [READABLE])]);

    await act(async () => {
      host.publish({
        ...SNAPSHOT,
        revision: 2,
        preferences: { ...SNAPSHOT.preferences, showAddonText: true },
      });
      await Promise.resolve();
    });

    expect(
      screen.getByRole("button", { name: /One\.2020\.1080p\.WEB-DL\.mkv/ }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Full text" })).toBeNull();
  });
});

describe("the Streams level's one question", () => {
  test("asks find_streams once for the Video it carries, and a Snapshot is not a new ask", async () => {
    const { host } = await mountAnswered([group("torrentio", [DIRECT])]);

    expect(host.asked("find_streams")).toEqual([
      { type: "find_streams", video: { type: "movie", id: "tt1" } },
    ]);

    await act(async () => {
      host.publish({ ...SNAPSHOT, revision: 2 });
      await Promise.resolve();
    });
    await flush();
    expect(host.asked("find_streams")).toHaveLength(1);
  });

  test("groups in the Host's order and supports Addon filter chips", async () => {
    await mountAnswered([
      group("torrentio", [DIRECT, { ...DIRECT, filename: "second.mkv" }]),
      group("cinemeta", [OTHER]),
    ]);

    expect(groupOrder()).toEqual(["torrentio", "cinemeta"]);

    fireEvent.click(screen.getByTestId("streams-filter-cinemeta"));
    expect(screen.queryByTestId("streams-torrentio")).not.toBeInTheDocument();
    expect(screen.getByTestId("streams-cinemeta")).toBeInTheDocument();
  });

  test("no group at all draws the empty state", async () => {
    await mountAnswered([]);
    const empty = streamsEmptyState([]);

    const none = screen.getByTestId("streams-none");
    expect(none).toHaveTextContent(empty!.title);
    expect(none).toHaveTextContent(empty!.body);
  });
});

describe("choosing a candidate", () => {
  test("one press sends one play_stream with the Addon, the Stream and the Title stub", async () => {
    const held = deferred<Response>();
    const { host } = mount((action) =>
      action.type === "find_streams" ? answer([group("torrentio", [DIRECT])]) : held.promise,
    );
    await screen.findByTestId("candidate-torrentio-0");

    fireEvent.click(rowButton("torrentio", 0));

    await waitFor(() => expect(host.asked("play_stream")).toHaveLength(1));
    expect(host.asked("play_stream")).toEqual([
      playStreamAction(TITLE, VIDEO, "torrentio", DIRECT),
    ]);
  });

  test("the Stream the Host takes opens the player, and a refused one does not", async () => {
    let refused = false;
    const onOpened = vi.fn();
    const host = new FakeHost(SNAPSHOT, (action) =>
      action.type === "find_streams"
        ? answer([group("torrentio", [DIRECT])])
        : refused
          ? Promise.reject({ kind: "unreachable", detail: "the Host is not connected" })
          : { snapshots: [], answer: null },
    );
    const session = new SessionClass(host);
    render(<Shown session={session} onOpened={onOpened} />);
    await screen.findByTestId("candidate-torrentio-0");

    fireEvent.click(rowButton("torrentio", 0));
    await waitFor(() => expect(onOpened).toHaveBeenCalledOnce());

    refused = true;
    fireEvent.click(rowButton("torrentio", 0));
    await waitFor(() => expect(rowButton("torrentio", 0)).not.toBeDisabled());
    expect(onOpened).toHaveBeenCalledOnce();
  });

  test("every row is disabled while one is on its way, so a second press sends nothing", async () => {
    const held = deferred<Response>();
    const { host } = mount((action) =>
      action.type === "find_streams"
        ? answer([group("torrentio", [DIRECT, OTHER])])
        : held.promise,
    );
    await screen.findByTestId("candidate-torrentio-1");

    fireEvent.click(rowButton("torrentio", 0));
    await waitFor(() => expect(host.asked("play_stream")).toHaveLength(1));

    expect(rowButton("torrentio", 0)).toBeDisabled();
    expect(rowButton("torrentio", 1)).toBeDisabled();
    fireEvent.click(rowButton("torrentio", 1));
    await flush();
    expect(host.asked("play_stream")).toHaveLength(1);

    await act(async () => {
      held.resolve({ snapshots: [], answer: null });
      await Promise.resolve();
    });
    await waitFor(() => expect(rowButton("torrentio", 1)).not.toBeDisabled());

    fireEvent.click(rowButton("torrentio", 1));
    await waitFor(() => expect(host.asked("play_stream")).toHaveLength(2));
  });

  test("a candidate the Host will refuse is sent like any other, and stays pressable", async () => {
    const { host } = await mountAnswered([group("torrentio", [HASH])]);

    const btn = rowButton("torrentio", 0);
    expect(btn).toBeEnabled();
    fireEvent.click(btn);

    await waitFor(() => expect(host.asked("play_stream")).toHaveLength(1));
    expect(host.asked("play_stream")).toEqual([
      playStreamAction(TITLE, VIDEO, "torrentio", HASH),
    ]);
    await waitFor(() => expect(rowButton("torrentio", 0)).toBeEnabled());
    expect(screen.queryByText(/unplayable/i)).toBeNull();
  });
});

describe("a torrent candidate", () => {
  test("one press sends the whole shape, with no mark or warning drawn", async () => {
    const { host } = await mountAnswered([group("torrentio", [TORRENT])]);

    fireEvent.click(rowButton("torrentio", 0));

    await waitFor(() => expect(host.asked("play_stream")).toHaveLength(1));
    expect(host.asked("play_stream")).toEqual([
      playStreamAction(TITLE, VIDEO, "torrentio", TORRENT),
    ]);
    expect(host.asked("play_stream")[0]).toMatchObject({ stream: TORRENT });
    expect(screen.queryByText(/unplayable|peer-to-peer/i)).toBeNull();
  });
});

describe("a failed Addon", () => {
  test("offers Try again, and the retry's candidates replace its group", async () => {
    const failure = { kind: "fetch", detail: "timeout" } as const;
    let attempt = 0;
    const host = new FakeHost(SNAPSHOT, () => {
      attempt += 1;
      return attempt === 1
        ? answer([group("cinemeta", [], failure), group("torrentio")])
        : answer([group("cinemeta", [OTHER]), group("torrentio")]);
    });
    const session = new SessionClass(host);
    render(<Shown session={session} />);

    const cinemetaGroup = await screen.findByTestId("streams-cinemeta");
    expect(within(cinemetaGroup).getByRole("status")).toHaveTextContent(
      explain(failure),
    );

    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("candidate-cinemeta-0")).toBeInTheDocument();
  });
});

describe("a long list (#436)", () => {
  test("draws a batch, and the next as the scroll reaches its end", async () => {
    // jsdom lays nothing out: the last row is put below the fold, then in view.
    let bottom = 100_000;
    const rect = vi
      .spyOn(HTMLElement.prototype, "getBoundingClientRect")
      .mockImplementation(() => ({ bottom }) as DOMRect);
    const streams = Array.from({ length: 200 }, (_, index) => ({
      ...DIRECT,
      filename: `${index}.mkv`,
    }));
    await mountAnswered([group("torrentio", streams)]);

    expect(screen.getAllByTestId(/^candidate-/)).toHaveLength(ROW_BATCH);

    bottom = 0;
    act(() => {
      fireEvent.scroll(window);
    });
    bottom = 100_000;

    expect(screen.getAllByTestId(/^candidate-/).length).toBeGreaterThan(ROW_BATCH);
    rect.mockRestore();
  });
});

describe("Streams while Addons are still answering (#437)", () => {
  function answering() {
    let finish!: (groups: AddonStreams[]) => void;
    const mounted = mount(
      () =>
        new Promise<Response>((resolve) => {
          finish = (groups) => resolve(answer(groups));
        }),
    );
    return {
      tell: (groups: AddonStreams[], waiting: string[]) =>
        act(async () =>
          mounted.host.tellStreams({ video: { type: "movie", id: "tt1" }, groups, waiting }),
        ),
      finish: (groups: AddonStreams[]) => act(async () => finish(groups)),
    };
  }

  const shown = () =>
    screen.queryAllByTestId(/^streams-(cinemeta|torrentio)$/).map((node) => node.dataset.testid);

  test("names who is waited for, and says no Streams only once all have answered", async () => {
    const { tell, finish } = answering();

    await tell([], ["cinemeta", "torrentio"]);
    await tell([group("cinemeta")], ["torrentio"]);

    expect(screen.getByTestId("streams-waiting")).toHaveTextContent("Waiting for Torrentio");
    expect(screen.queryByTestId("streams-none")).not.toBeInTheDocument();

    await finish([group("cinemeta"), group("torrentio")]);

    expect(screen.getByTestId("streams-none")).toBeInTheDocument();
    expect(screen.getByTestId("streams-waiting")).toHaveTextContent("");
  });

  test("shows the first group at once, and puts a later one below it", async () => {
    const { tell, finish } = answering();

    await tell([group("torrentio", [DIRECT])], ["cinemeta"]);
    const first = screen.getByTestId("candidate-torrentio-0");

    await finish([group("cinemeta", [OTHER]), group("torrentio", [DIRECT])]);

    expect(screen.getByTestId("candidate-torrentio-0")).toBe(first);
    expect(shown()).toEqual(["streams-torrentio", "streams-cinemeta"]);
  });
});
