import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import { type Action, type ContinueEntry, type Snapshot, type Title } from "../../core/wire";
import { NOTHING } from "../../remote/fakeSocket.testing";
import { TauriLink, type Transport } from "../tauriLink";
import { MarqueeEntry } from "./MarqueeEntry";
import { NO_TITLE_FACTS } from "../../core/testing/titleFacts";

/**
 * The Title page's synopsis (#450), over the whole shell: a cut one is a stop
 * that opens its whole text.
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

const LONG = "A long synopsis. ".repeat(60).trim();
const SHORT = "A short one.";

const FILM: Title = {
  addon: "cinemeta",
  id: "tt1",
  ...NO_TITLE_FACTS,
  key: { kind: "addon", addon: "cinemeta", id: "tt1" },
  type: "movie",
  name: "One",
  poster: null,
  background: null,
  logo: null,
  description: LONG,
  releaseInfo: null,
  runtime: null,
  imdbRating: null,
  genres: [],
  videos: [],
};

const ENTRY: ContinueEntry = {
  video: { id: "tt1", name: null, season: null, episode: null, thumbnail: null, airDate: null },
  title: { addon: "cinemeta", id: "tt1", type: "movie", name: "One", poster: null },
  position: 100,
  duration: 600,
  watched: false,
  upNext: false,
};

const SNAPSHOT: Snapshot = {
  ...NOTHING,
  protection: { ...NOTHING.protection, tmdbHeld: true },
  continueWatching: [ENTRY],
};

/** jsdom lays nothing out: the long text overflows its box, and the page is a column. */
function layOut() {
  vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(100);
  vi.spyOn(Element.prototype, "scrollHeight", "get").mockImplementation(function (this: Element) {
    return this.textContent === LONG ? 400 : 100;
  });
  const tops: Record<string, number> = {
    "title-synopsis-more": 300,
    "title-main": 500,
    "title-choose-stream": 500,
    "title-library": 500,
  };
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const id = this.getAttribute("data-testid") ?? "";
    const top = tops[id] ?? (this.getAttribute("aria-label") === "Back" ? 40 : 0);
    const left = id === "title-library" ? 700 : id === "title-choose-stream" ? 400 : 72;
    return new DOMRect(left, top, 200, 60);
  });
}

async function open(title: Title) {
  const transport: Transport = {
    invoke: async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
      if (command === "snapshot") {
        return SNAPSHOT as T;
      }
      const action = (args?.envelope as { action: Action }).action;
      const answer = action.type === "open_title" ? { title } : null;
      return { snapshots: [], answer } as T;
    },
    listen: async () => () => {},
  };
  render(<MarqueeEntry client={new TauriLink(transport)} />);
  const card = await screen.findByTestId("resume-tt1");
  act(() => {
    card.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Details" }));
  const main = await screen.findByTestId("title-main");
  await waitFor(() => expect(main).toHaveFocus());
  return main;
}

const press = (key: string) => fireEvent.keyDown(document.activeElement ?? document, { key });
const stop = () => screen.queryByTestId("title-synopsis-more");
const panel = () => screen.queryByRole("dialog");

describe("the Title page's synopsis", () => {
  test("a cut one is read whole with the D-pad, and focus returns to it", async () => {
    layOut();
    const main = await open(FILM);

    press("ArrowUp");
    expect(stop()).toHaveFocus();

    press("Select");
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent(LONG);
    const text = screen.getByTestId("synopsis-text");
    await waitFor(() => expect(text).toHaveFocus());
    let top = 0;
    Object.defineProperty(text, "scrollTop", {
      configurable: true,
      get: () => top,
      set: (next: number) => {
        top = Math.max(0, Math.min(next, 300));
      },
    });

    press("ArrowDown");
    expect(top).toBeGreaterThan(0);
    expect(text).toHaveFocus();
    press("ArrowUp");
    expect(top).toBe(0);

    press("Escape");
    await waitFor(() => expect(panel()).toBeNull());
    expect(stop()).toHaveFocus();

    press("ArrowDown");
    expect(main).toHaveFocus();
  });

  test("a click opens it, and a click beside the panel closes it", async () => {
    layOut();
    await open(FILM);

    fireEvent.click(stop()!);
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(dialog);
    expect(panel()).not.toBeNull();
    fireEvent.click(dialog.parentElement!);

    await waitFor(() => expect(panel()).toBeNull());
    expect(stop()).toHaveFocus();
  });

  test("one that fits is not a stop", async () => {
    layOut();
    await open({ ...FILM, description: SHORT });

    expect(stop()).toBeNull();
    press("ArrowUp");
    expect(screen.getByRole("button", { name: "Back" })).toHaveFocus();
  });

  test("is measured again when the box is resized", async () => {
    const resized: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(callback: () => void) {
          resized.push(callback);
        }
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    layOut();
    await open(FILM);
    expect(stop()).not.toBeNull();

    vi.spyOn(Element.prototype, "scrollHeight", "get").mockReturnValue(100);
    act(() => resized.forEach((callback) => callback()));

    expect(stop()).toBeNull();
    vi.unstubAllGlobals();
  });
});
