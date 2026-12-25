import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, beforeAll, describe, expect, test, vi } from "vitest";

import { explain } from "../core/errors";
import type { HostLink } from "../core/link";
import type { AddonManifest, CatalogRow, MetaPreview, Snapshot } from "../core/wire";
import { RemoteApp } from "./RemoteApp";
import {
  ISSUED_TOKEN,
  NOTHING,
  PAIRING_CODE,
  PHONE,
  fakeLink,
} from "./fakeSocket.testing";
import { NO_TITLE_FACTS } from "../core/testing/titleFacts";

/**
 * The link, with the one call the first-mount rule is about counted.
 *
 * A test cannot see a Snapshot read in the drawing, and should not: the
 * decision is that a paired client is owed exactly one on arrival, so the link
 * is wrapped rather than the page being read for text.
 */
function counting(link: HostLink): { link: HostLink; reads: () => number } {
  let reads = 0;
  const counted: HostLink = {
    snapshot: () => {
      reads += 1;
      return link.snapshot();
    },
    dispatch: (action) => link.dispatch(action),
    onSnapshot: (handler) => link.onSnapshot(handler),
    onRevision: (handler) => link.onRevision(handler),
    onStreams: (handler) => link.onStreams(handler),
    state: () => link.state(),
    onState: (handler) => link.onState(handler),
    close: () => link.close(),
  };
  return { link: counted, reads: () => reads };
}

/** A link over the fake Host: paired, or waiting at the gate. */
function openLink(paired: boolean) {
  return fakeLink(
    paired ? { known: { device: PHONE, token: ISSUED_TOKEN } } : {},
    paired ? ISSUED_TOKEN : null,
  );
}

/**
 * Whether a destination's own control is the one showing.
 *
 * The destination is the navigation's decision, and the control announces it
 * through the same `aria-pressed` the kit gives every toggle: a test reads that
 * rather than the copy of the screen the destination happens to be drawn with.
 */
let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});

/** The Pairing attempts the Host was sent. */
function sentPairings(host: ReturnType<typeof openLink>["host"]) {
  return host.received().flatMap((action) => (action.type === "pair_device" ? [action] : []));
}

function pressed(label: string): boolean {
  return screen.getByRole("button", { name: label }).getAttribute("aria-current") === "page";
}

describe("the Remote's app", () => {
  test("a scanned code is filled in, and one press pairs with it", async () => {
    const { host, tokens, link, release } = openLink(false);
    const view = render(<RemoteApp link={link} scannedCode={PAIRING_CODE} />);
    try {
      expect(await screen.findByLabelText("Pairing code")).toHaveValue(PAIRING_CODE);
      // The owner still presses Pair for a scanned code (ADR-0017 §3).
      expect(sentPairings(host)).toEqual([]);
      fireEvent.click(screen.getByRole("button", { name: "Pair" }));

      await waitFor(() => expect(tokens.held()).toBe(ISSUED_TOKEN));
    } finally {
      view.unmount();
      release();
    }
  });

  test("a complete code is sent once by itself, and the token it answers with is stored", async () => {
    const { host, tokens, link, release } = openLink(false);
    const view = render(<RemoteApp link={link} />);
    try {
      const code = await screen.findByRole("textbox", { name: "Pairing code" });
      expect(screen.getByTestId("pairing-host")).toBeInTheDocument();
      fireEvent.change(code, { target: { value: PAIRING_CODE.slice(0, 5) } });
      expect(sentPairings(host)).toEqual([]);
      fireEvent.change(code, { target: { value: PAIRING_CODE } });

      await waitFor(() =>
        expect(host.received()).toContainEqual({
          type: "pair_device",
          code: PAIRING_CODE,
          name: "Phone",
        }),
      );
      expect(tokens.held()).toBe(ISSUED_TOKEN);
      await waitFor(() =>
        expect(link.state()).toEqual({ kind: "ready", device: PHONE }),
      );
      expect(sentPairings(host)).toHaveLength(1);
    } finally {
      view.unmount();
      release();
    }
  });

  test("a phone names itself by its browser and system when it pairs", async () => {
    const agent = vi
      .spyOn(navigator, "userAgent", "get")
      .mockReturnValue(
        "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36",
      );
    const { host, link, release } = openLink(false);
    const view = render(<RemoteApp link={link} />);
    try {
      const code = await screen.findByLabelText("Pairing code");
      fireEvent.change(code, { target: { value: PAIRING_CODE } });

      await waitFor(() =>
        expect(sentPairings(host)).toEqual([
          { type: "pair_device", code: PAIRING_CODE, name: "Chrome on Android" },
        ]),
      );
    } finally {
      view.unmount();
      release();
      agent.mockRestore();
    }
  });

  test("a revoked phone's gate says the Host disconnected it, and a first visit does not", async () => {
    const disconnected = /disconnected by the Host/;
    const first = openLink(false);
    const firstView = render(<RemoteApp link={first.link} />);
    try {
      await screen.findByLabelText("Pairing code");
      expect(screen.queryByText(disconnected)).not.toBeInTheDocument();
    } finally {
      firstView.unmount();
      first.release();
    }

    const { host, link, release } = openLink(true);
    await host.connect();
    const view = render(<RemoteApp link={link} />);
    try {
      await act(() => host.revoke());

      expect(screen.getByText(disconnected)).toBeInTheDocument();
    } finally {
      view.unmount();
      release();
    }
  });

  test("a paired link is read for its Snapshot once on the first mount", async () => {
    const { host, link, release } = openLink(true);
    await host.connect();
    const { link: counted, reads } = counting(link);
    const view = render(<RemoteApp link={counted} />);
    try {
      await waitFor(() => expect(reads()).toBe(1));
      // A second render is not a second arrival: the state is held, not asked
      // for again.
      await Promise.resolve();
      expect(reads()).toBe(1);
    } finally {
      view.unmount();
      release();
    }
  });

  test("an unpaired link is never read for a Snapshot", async () => {
    const { host, link, release } = openLink(false);
    await host.connect();
    const { link: counted, reads } = counting(link);
    const view = render(<RemoteApp link={counted} />);
    try {
      await screen.findByLabelText("Pairing code");
      expect(reads()).toBe(0);
    } finally {
      view.unmount();
      release();
    }
  });

  test("a dropped socket keeps the destination the person was reading", async () => {
    const { host, link, release } = openLink(true);
    await host.connect();
    const view = render(<RemoteApp link={link} />);
    try {
      fireEvent.click(await screen.findByRole("button", { name: "Library" }));
      expect(pressed("Library")).toBe(true);

      // A phone that locked is still in the room it was in, and still on the
      // destination it was reading: the socket is the connection's business,
      // the visit is the client's.
      host.drop();
      expect(pressed("Library")).toBe(true);
      await waitFor(() => expect(link.state().kind).toBe("reconnecting"));

      host.flush();
      await host.connect();
      await waitFor(() => expect(link.state().kind).toBe("ready"));
      expect(pressed("Library")).toBe(true);
    } finally {
      view.unmount();
      release();
    }
  });

  test("a refused pairing is explained in the Host's words", async () => {
    const { link, release } = openLink(false);
    const view = render(<RemoteApp link={link} />);
    try {
      const code = await screen.findByLabelText("Pairing code");
      fireEvent.change(code, { target: { value: "AAAAAA" } });

      const alert = await screen.findByRole("alert");
      expect(alert.textContent).toBe(explain({ kind: "pairing" }));
      expect(link.state().kind).toBe("unpaired");
    } finally {
      view.unmount();
      release();
    }
  });

  test("a refused code is not sent again by itself", async () => {
    const { host, link, release } = openLink(false);
    const view = render(<RemoteApp link={link} />);
    const codes = () => sentPairings(host).map((action) => action.code);
    const refused = async () => {
      await screen.findByRole("alert");
      await waitFor(() => expect(screen.getByLabelText("Pairing code")).toBeEnabled());
    };
    try {
      const code = await screen.findByLabelText("Pairing code");
      fireEvent.change(code, { target: { value: "AAAAAA" } });
      await refused();

      // The same code typed again is not a new code.
      fireEvent.change(code, { target: { value: "AAAAA" } });
      fireEvent.change(code, { target: { value: "AAAAAA" } });
      expect(codes()).toEqual(["AAAAAA"]);

      // Pair is the deliberate retry.
      fireEvent.click(screen.getByRole("button", { name: "Pair" }));
      await refused();
      expect(codes()).toEqual(["AAAAAA", "AAAAAA"]);

      // Another complete code goes out once, Enter right behind it or not.
      fireEvent.change(code, { target: { value: "AAAAAB" } });
      fireEvent.submit(code.closest("form")!);
      await refused();
      expect(codes()).toEqual(["AAAAAA", "AAAAAA", "AAAAAB"]);
    } finally {
      view.unmount();
      release();
    }
  });

  test("TabBar stays visible on pushed browse and settings Levels, and hides on player Levels and sheets", async () => {
    const addon: AddonManifest = {
      id: "cinemeta",
      name: "Cinemeta",
      version: "3.0.14",
      resources: [{ name: "catalog", types: ["movie"], idPrefixes: ["tt"] }],
      types: ["movie"],
      catalogs: [{ type: "movie", id: "top", name: "Popular", extra: [] }],
      idPrefixes: ["tt"],
      behaviorHints: { configurable: false, configurationRequired: false },
      enabled: true,
    };
    const preview: MetaPreview = {
      id: "tt1",
      type: "movie",
      name: "One",
      poster: null,
      posterShape: "poster",
      releaseInfo: "2024",
      imdbRating: null,
      genres: [],
      description: null,
    };
    const row: CatalogRow = {
      addon: "cinemeta",
      type: "movie",
      id: "top",
      name: "Popular",
      sent: 1,
      metas: [preview],
      failure: null,
    };
    const playing: Snapshot = {
      ...NOTHING,
      revision: 2,
      addons: [addon],
      playback: {
        ...NOTHING.playback,
        state: "playing",
        nowPlaying: {
          video: { type: "movie", id: "tt1" },
          addon: "cinemeta",
          name: "One",
          description: null,
          filename: null,
          bingeGroup: null,
        },
        position: 10,
        duration: 100,
      },
    };
    const { host, link, release } = fakeLink(
      {
        snapshot: playing,
        known: { device: PHONE, token: ISSUED_TOKEN },
      },
      ISSUED_TOKEN,
    );
    const appLink: HostLink = {
      snapshot: () => link.snapshot(),
      dispatch: (action) => {
        if (action.type === "browse_catalog") {
          return Promise.resolve({ snapshots: [], answer: { catalogs: [row] } });
        }
        if (action.type === "open_title") {
          return Promise.resolve({
            snapshots: [],
            answer: {
              title: {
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
                releaseInfo: "2024",
                runtime: null,
                imdbRating: null,
                genres: [],
                videos: [],
              },
            },
          });
        }
        return link.dispatch(action);
      },
      onSnapshot: (handler) => link.onSnapshot(handler),
      onRevision: (handler) => link.onRevision(handler),
      onStreams: (handler) => link.onStreams(handler),
      state: () => link.state(),
      onState: (handler) => link.onState(handler),
      close: () => link.close(),
    };
    await host.connect();
    const view = render(<RemoteApp link={appLink} />);
    try {
      // Pushed browse Level (Title) keeps the TabBar visible.
      fireEvent.click(await screen.findByTestId("card-cinemeta-tt1"));
      await screen.findByTestId("remote-title-screen");
      expect(screen.getByRole("navigation", { name: "Destinations" })).toBeInTheDocument();

      // Pushed Settings leaf and sub-level keep the TabBar visible.
      fireEvent.click(screen.getByRole("button", { name: "Settings" }));
      const prefsCat = await screen.findByTestId("settings-category-preferences");
      fireEvent.click(within(prefsCat).getByRole("button"));
      await screen.findByTestId("settings-preferences");
      expect(screen.getByRole("navigation", { name: "Destinations" })).toBeInTheDocument();

      fireEvent.click(within(screen.getByTestId("pref-row-subtitle-languages")).getByRole("button"));
      await screen.findByTestId("settings-sublevel-subtitle-languages");
      expect(screen.getByRole("navigation", { name: "Destinations" })).toBeInTheDocument();

      // Player Level hides the TabBar.
      fireEvent.click(screen.getByRole("button", { name: /Open the remote/ }));
      await screen.findByTestId("remote-player-card");
      expect(screen.queryByRole("navigation", { name: "Destinations" })).not.toBeInTheDocument();

      // Player sheet over player Level also hides the TabBar.
      fireEvent.click(screen.getByRole("button", { name: "Speed" }));
      await screen.findByTestId("player-sheet-speed");
      expect(screen.queryByRole("navigation", { name: "Destinations" })).not.toBeInTheDocument();
    } finally {
      view.unmount();
      release();
    }
  });

  test("shows pairing first, then the TMDB key gate until a key is accepted, with no flash while waiting", async () => {
    const { link, release } = openLink(false);
    const seen: string[] = [];
    const snapshotListeners = new Set<(snapshot: Snapshot) => void>();
    let currentSnapshot: Snapshot = {
      ...NOTHING,
      protection: { ...NOTHING.protection, tmdbHeld: false },
    };
    const gatedLink: HostLink = {
      snapshot: () => Promise.resolve(currentSnapshot),
      dispatch: async (action) => {
        if (action.type === "set_tmdb_key") {
          seen.push(action.key);
          if (action.key === "bad-key") {
            throw { kind: "tmdb_key_refused" };
          }
          currentSnapshot = {
            ...NOTHING,
            revision: 2,
            protection: { ...NOTHING.protection, tmdbHeld: true },
          };
          for (const listener of [...snapshotListeners]) {
            listener(currentSnapshot);
          }
          return { snapshots: [currentSnapshot], answer: null };
        }
        return link.dispatch(action);
      },
      onSnapshot: (handler) => {
        snapshotListeners.add(handler);
        const stop = link.onSnapshot((snap) => handler({ ...snap, ...currentSnapshot }));
        return () => {
          snapshotListeners.delete(handler);
          stop();
        };
      },
      onRevision: (handler) => link.onRevision(handler),
      onStreams: (handler) => link.onStreams(handler),
      state: () => link.state(),
      onState: (handler) => link.onState(handler),
      close: () => link.close(),
    };

    const view = render(<RemoteApp link={gatedLink} />);
    try {
      // Pairing comes before the TMDB key gate.
      const code = await screen.findByLabelText("Pairing code");
      expect(screen.queryByTestId("remote-tmdb-gate")).not.toBeInTheDocument();
      fireEvent.change(code, { target: { value: PAIRING_CODE } });

      // Once paired and the Snapshot says tmdbHeld: false, the gate takes over.
      const gate = await screen.findByTestId("remote-tmdb-gate");
      expect(screen.queryByRole("navigation", { name: "Destinations" })).not.toBeInTheDocument();

      const keyField = within(gate).getByLabelText("TMDB API key or read-access token");
      fireEvent.change(keyField, { target: { value: "  bad-key  " } });
      fireEvent.click(within(gate).getByRole("button", { name: "Save key" }));

      expect(await within(gate).findByRole("alert")).toHaveTextContent(
        explain({ kind: "tmdb_key_refused" }),
      );
      expect(keyField).toHaveValue("  bad-key  ");

      fireEvent.change(keyField, { target: { value: "0123456789abcdef0123456789abcdef" } });
      fireEvent.click(within(gate).getByRole("button", { name: "Save key" }));

      await waitFor(() =>
        expect(seen).toEqual(["bad-key", "0123456789abcdef0123456789abcdef"]),
      );
      expect(await screen.findByRole("navigation", { name: "Destinations" })).toBeInTheDocument();
      expect(screen.queryByTestId("remote-tmdb-gate")).not.toBeInTheDocument();

      // Set-up goes on to the account, and can be left for later.
      expect(await screen.findByTestId("remote-stremio-sign-in")).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Back" }));
      await waitFor(() =>
        expect(screen.queryByTestId("remote-stremio-sign-in")).not.toBeInTheDocument(),
      );
    } finally {
      view.unmount();
      release();
    }
  });
});
