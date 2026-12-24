import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import { SNAPSHOT_EVENT, type Action, type ContinueEntry, type Snapshot } from "../../core/wire";
import { NOTHING } from "../../remote/fakeSocket.testing";
import { TauriLink, type Transport } from "../tauriLink";
import { MarqueeEntry } from "./MarqueeEntry";

/**
 * The Continue watching card's menu (#457), over the whole shell: how it opens,
 * the Action each choice takes, and where focus is afterwards.
 */

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});
afterEach(cleanup);

function entry(id: string, name: string): ContinueEntry {
  return {
    video: { id, name: null, season: null, episode: null, thumbnail: null, airDate: null },
    title: {
      addon: "cinemeta",
      id,
      type: "movie",
      name,
      poster: null,
      background: null,
    },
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

const SERIES = entry("tt4", "Four");
const WITH_SERIES: Snapshot = {
  ...SNAPSHOT,
  continueWatching: [
    ...SNAPSHOT.continueWatching,
    { ...SERIES, title: { ...SERIES.title, type: "series" } },
  ],
};

/** The same Title's card once its episode is watched: its next one, first in the row. */
function movedOn(held: ContinueEntry): ContinueEntry {
  return { ...held, video: { ...held.video, id: `${held.title.id}:1:2` }, position: null, upNext: true };
}

/**
 * A Host that drops the Title from the row when it is removed or marked, except
 * a series marked watched, whose card moves on.
 */
function fakeHost(snapshot = SNAPSHOT) {
  const sent: Action[] = [];
  let current = snapshot;
  let publish: (event: { payload: Snapshot }) => void = () => {};
  const transport: Transport = {
    invoke: async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
      if (command === "snapshot") {
        return current as T;
      }
      const action = (args?.envelope as { action: Action }).action;
      sent.push(action);
      if (action.type === "remove_from_continue_watching" || action.type === "mark_watched") {
        const marked = current.continueWatching.find((held) => held.title.id === action.title.id);
        const rest = current.continueWatching.filter((held) => held !== marked);
        const stays = action.type === "mark_watched" && marked?.title.type === "series";
        current = {
          ...current,
          revision: current.revision + 1,
          continueWatching: marked && stays ? [movedOn(marked), ...rest] : rest,
        };
        publish({ payload: current });
        return { snapshots: [current], answer: null } as T;
      }
      return { snapshots: [], answer: null } as T;
    },
    listen: async <T,>(event: string, handler: (e: { payload: T }) => void) => {
      if (event === SNAPSHOT_EVENT) {
        publish = handler as unknown as typeof publish;
      }
      return () => {};
    },
  };
  return { client: new TauriLink(transport), sent };
}

const card = (id: string) => screen.getByTestId(`resume-${id}`);
const menu = () => screen.queryByRole("menu");
const item = (name: string) => screen.getByRole("menuitem", { name });

async function openOn(id: string) {
  const held = await screen.findByTestId(`resume-${id}`);
  const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
  act(() => {
    held.dispatchEvent(event);
  });
  return event;
}

async function show(snapshot = SNAPSHOT) {
  const host = fakeHost(snapshot);
  render(<MarqueeEntry client={host.client} />);
  await screen.findByTestId("resume-tt1");
  return host;
}

/** A click as the mouse makes it: a layer that lets the pointer through gets none. */
function clickThrough(target: HTMLElement) {
  if (getComputedStyle(target).pointerEvents !== "none") {
    fireEvent.click(target);
  }
}

const changes = (sent: Action[]) =>
  sent.filter((action) => !["browse_catalog", "look_hint"].includes(action.type));

describe("the Continue watching card's menu", () => {
  test("a right click opens it, without the browser's menu and without opening the card", async () => {
    const host = await show();

    const event = await openOn("tt2");

    expect(event.defaultPrevented).toBe(true);
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    expect(within(menu()!).getAllByRole("menuitem").map((held) => held.textContent)).toEqual([
      "Remove from Continue watching",
      "Mark as watched",
      "Save to Library",
      "Details",
    ]);
    expect(item("Remove from Continue watching")).toHaveFocus();
    expect(changes(host.sent)).toEqual([]);
  });

  test("the mouse chooses from it, and a click beside it closes it", async () => {
    const host = await show();
    await openOn("tt2");
    await screen.findByRole("menu");

    clickThrough(item("Mark as watched"));

    await waitFor(() => expect(changes(host.sent)).toHaveLength(1));
    await waitFor(() => expect(menu()).toBeNull());

    await openOn("tt1");
    clickThrough((await screen.findByRole("menu")).closest<HTMLElement>(".mq-card-menu")!);
    await waitFor(() => expect(menu()).toBeNull());
    expect(changes(host.sent)).toHaveLength(1);
  });

  test("the Menu key and Shift+F10 open it, and Escape closes it onto the card", async () => {
    await show();

    for (const press of [{ key: "ContextMenu" }, { key: "F10", shiftKey: true }]) {
      act(() => card("tt2").focus());
      fireEvent.keyDown(document, press);
      await screen.findByRole("menu");

      fireEvent.keyDown(document, { key: "Escape" });

      await waitFor(() => expect(menu()).toBeNull());
      expect(card("tt2")).toHaveFocus();
    }
  });

  test("the window's own strip is out of the D-pad's reach while it is open", async () => {
    const page = document.documentElement;
    Object.defineProperty(document, "fullscreenEnabled", { value: true, configurable: true });
    Object.defineProperty(page, "requestFullscreen", { value: vi.fn(), configurable: true });
    try {
      await show();
      expect(screen.getByTestId("window-chrome")).toBeInTheDocument();

      await openOn("tt1");
      await screen.findByRole("menu");

      expect(screen.queryByTestId("window-chrome")).toBeNull();
    } finally {
      Reflect.deleteProperty(document, "fullscreenEnabled");
      Reflect.deleteProperty(page, "requestFullscreen");
    }
  });

  test("the D-pad walks it", async () => {
    await show();
    await openOn("tt1");
    await screen.findByRole("menu");

    fireEvent.keyDown(document, { key: "ArrowDown" });

    // jsdom lays nothing out, so which item is next is the focus model's own
    // test; here the press stays inside the menu.
    expect(menu()).toContainElement(document.activeElement as HTMLElement);
  });

  test.each([
    ["Remove from Continue watching", "remove_from_continue_watching"],
    ["Mark as watched", "mark_watched"],
  ])("%s takes its Action and focus lands on the next card", async (label, type) => {
    const host = await show();
    await openOn("tt2");

    fireEvent.click(await screen.findByRole("menuitem", { name: label }));

    await waitFor(() => expect(card("tt3")).toHaveFocus());
    expect(menu()).toBeNull();
    expect(screen.queryByTestId("resume-tt2")).toBeNull();
    expect(changes(host.sent)).toEqual([{ type, title: { type: "movie", id: "tt2" } }]);
  });

  test("the last card hands focus to the previous one", async () => {
    await show();
    await openOn("tt3");

    fireEvent.click(await screen.findByRole("menuitem", { name: "Mark as watched" }));

    await waitFor(() => expect(card("tt2")).toHaveFocus());
  });

  test("a series marked watched keeps the focus on its card, now the next episode", async () => {
    await show(WITH_SERIES);
    await openOn("tt4");

    fireEvent.click(await screen.findByRole("menuitem", { name: "Mark as watched" }));

    await waitFor(() => expect(card("tt4:1:2")).toHaveFocus());
  });

  test("Details opens the Title", async () => {
    const host = await show();
    await openOn("tt2");

    fireEvent.click(await screen.findByRole("menuitem", { name: "Details" }));

    await waitFor(() =>
      expect(host.sent).toContainEqual(
        expect.objectContaining({ type: "open_title", addon: "cinemeta" }),
      ),
    );
    expect(menu()).toBeNull();
  });

  test("the grid of See all has the same menu", async () => {
    const host = await show();
    fireEvent.click(screen.getByTestId("see-all-link-continue"));
    const grid = await screen.findByTestId("row-grid");
    act(() => {
      fireEvent.contextMenu(within(grid).getByTestId("row-grid-resume-tt1"));
    });

    fireEvent.click(await screen.findByRole("menuitem", { name: "Remove from Continue watching" }));

    await waitFor(() => expect(within(grid).getByTestId("row-grid-resume-tt2")).toHaveFocus());
    expect(changes(host.sent)).toEqual([
      { type: "remove_from_continue_watching", title: { type: "movie", id: "tt1" } },
    ]);
  });
});
