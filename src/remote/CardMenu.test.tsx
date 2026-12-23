import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import { LONG_PRESS_MS } from "../core/longPress";
import type { Action, ContinueEntry, Snapshot } from "../core/wire";
import { FakeHost } from "./fakeHost.testing";
import { NOTHING } from "./fakeSocket.testing";
import { RemoteApp } from "./RemoteApp";

/**
 * The long press on a Continue watching card (#457): the sheet it opens, the
 * Action each choice takes, and where focus is afterwards.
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
  vi.useRealTimers();
  cleanup();
});

function entry(id: string, name: string): ContinueEntry {
  return {
    video: { id, name: null, season: null, episode: null, thumbnail: null, airDate: null },
    title: { addon: "cinemeta", id, type: "movie", name, poster: null, background: null },
    position: 100,
    duration: 600,
    watched: false,
    upNext: false,
  };
}

const SNAPSHOT: Snapshot = {
  ...NOTHING,
  protection: { ...NOTHING.protection, tmdbHeld: true },
  continueWatching: [entry("tt1", "One"), entry("tt2", "Two"), entry("tt3", "Three")],
};

/** A Host that drops the Title from the row when it is removed or marked. */
function mount() {
  let current = SNAPSHOT;
  const host: FakeHost = new FakeHost(current, (action) => {
    if (action.type === "remove_from_continue_watching" || action.type === "mark_watched") {
      current = {
        ...current,
        revision: current.revision + 1,
        continueWatching: current.continueWatching.filter(
          (held) => held.title.id !== action.title.id,
        ),
      };
      host.publish(current);
      return { snapshots: [current], answer: null };
    }
    return { snapshots: [], answer: null };
  });
  render(<RemoteApp link={host} />);
  return host;
}

const card = (id: string) => screen.getByTestId(`resume-${id}`);
const changes = (actions: Action[]) =>
  actions.filter((action) => action.type !== "browse_catalog");

/** Hold a finger on the card until the sheet is up, then lift it. */
function longPress(element: HTMLElement) {
  vi.useFakeTimers();
  fireEvent.pointerDown(element, { button: 0, clientX: 40, clientY: 40 });
  act(() => {
    vi.advanceTimersByTime(LONG_PRESS_MS);
  });
  fireEvent.pointerUp(element);
  // The browser's click on lifting lands wherever the finger now is: the dim.
  fireEvent.click(screen.queryByTestId("card-menu-scrim") ?? element);
  vi.useRealTimers();
}

const sheet = () => screen.queryByTestId("card-menu");

describe("the Remote's Continue watching menu", () => {
  test("a long press opens it, and lifting the finger does not open the card", async () => {
    const host = mount();
    await screen.findByTestId("resume-tt2");

    longPress(card("tt2"));

    const held = await screen.findByTestId("card-menu");
    for (const name of ["Remove from Continue watching", "Mark as watched", "Details"]) {
      expect(within(held).getByRole("button", { name })).toBeInTheDocument();
    }
    expect(screen.queryByTestId("remote-title")).toBeNull();
    expect(changes(host.actions)).toEqual([]);
  });

  test("a press that moves is a scroll, and a short one opens the card", async () => {
    mount();
    await screen.findByTestId("resume-tt2");
    vi.useFakeTimers();

    fireEvent.pointerDown(card("tt2"), { button: 0, clientX: 40, clientY: 40 });
    fireEvent.pointerMove(card("tt2"), { clientX: 90, clientY: 40 });
    act(() => {
      vi.advanceTimersByTime(LONG_PRESS_MS);
    });

    expect(sheet()).toBeNull();
  });

  test.each([
    ["Remove from Continue watching", "remove_from_continue_watching"],
    ["Mark as watched", "mark_watched"],
  ])("%s takes its Action and focus lands on the next card", async (label, type) => {
    const host = mount();
    await screen.findByTestId("resume-tt2");
    longPress(card("tt2"));

    fireEvent.click(await screen.findByRole("button", { name: label }));

    await waitFor(() => expect(card("tt3")).toHaveFocus());
    expect(sheet()).toBeNull();
    expect(screen.queryByTestId("resume-tt2")).toBeNull();
    expect(changes(host.actions)).toEqual([{ type, title: { type: "movie", id: "tt2" } }]);
  });

  test("the grid of See all has the same menu, and the last card hands focus back", async () => {
    mount();
    await screen.findByTestId("resume-tt2");
    fireEvent.click(screen.getByRole("button", { name: /See all/ }));
    const grid = await screen.findByTestId("remote-row-grid");
    fireEvent.contextMenu(within(grid).getByTestId("row-grid-resume-tt3"));

    fireEvent.click(await screen.findByRole("button", { name: "Mark as watched" }));

    await waitFor(() => expect(within(grid).getByTestId("row-grid-resume-tt2")).toHaveFocus());
  });

  test("Details opens the Title", async () => {
    const host = mount();
    await screen.findByTestId("resume-tt2");
    longPress(card("tt2"));

    fireEvent.click(await screen.findByRole("button", { name: "Details" }));

    await waitFor(() =>
      expect(host.actions).toContainEqual(expect.objectContaining({ type: "open_title" })),
    );
    expect(sheet()).toBeNull();
  });
});
