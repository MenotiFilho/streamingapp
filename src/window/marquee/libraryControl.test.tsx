import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test } from "vitest";

import {
  SNAPSHOT_EVENT,
  type Action,
  type ContinueEntry,
  type LibraryEntry,
  type Snapshot,
  type Title,
} from "../../core/wire";
import { NOTHING } from "../../remote/fakeSocket.testing";
import { TauriLink, type Transport } from "../tauriLink";
import { MarqueeEntry } from "./MarqueeEntry";

/**
 * Saving and removing (#553), over the whole shell: the Actions, the wait, the
 * sign-in it leads to, and where focus is.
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

const CONTINUE: ContinueEntry = {
  video: { id: "tt1", name: null, season: null, episode: null, thumbnail: null, airDate: null },
  title: {
    addon: "cinemeta",
    id: "tt1",
    type: "movie",
    name: "The Paper Lantern",
    poster: null,
    background: null,
  },
  position: 100,
  duration: 600,
  watched: false,
  upNext: false,
};

const FILM: Title = {
  addon: "cinemeta",
  id: "tt1",
  key: { kind: "addon", addon: "cinemeta", id: "tt1" },
  type: "movie",
  name: "The Paper Lantern",
  poster: null,
  background: null,
  logo: null,
  description: null,
  releaseInfo: null,
  runtime: null,
  imdbRating: null,
  genres: [],
  videos: [],
  ratings: [],
  certification: null,
  tagline: null,
  cast: [],
  directors: [],
  writers: [],
};

const row = (id: string, name: string): LibraryEntry => ({
  id,
  name,
  type: "movie",
  poster: null,
  posterShape: null,
  mtime: 1,
  videoId: null,
  position: null,
  duration: null,
  continueWatching: false,
});

/** A Host with an account, whose writes are answered when the test says. */
function fakeHost({ held = true, rows = [] as LibraryEntry[] } = {}) {
  const sent: Action[] = [];
  let entries = rows;
  let current: Snapshot = {
    ...NOTHING,
    protection: { ...NOTHING.protection, tmdbHeld: true, stremioHeld: held },
    continueWatching: [CONTINUE],
  };
  let publish: (event: { payload: Snapshot }) => void = () => {};
  const next = (patch: Partial<Snapshot>) => {
    current = { ...current, ...patch, revision: current.revision + 1 };
    publish({ payload: current });
    return current;
  };
  let release: (refusal?: object) => void = () => {};
  const transport: Transport = {
    invoke: async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
      if (command === "snapshot") {
        return current as T;
      }
      const action = (args?.envelope as { action: Action }).action;
      sent.push(action);
      if (action.type === "library") {
        return { snapshots: [], answer: { library: { entries, failure: null } } } as T;
      }
      if (action.type === "open_title") {
        return { snapshots: [], answer: { title: FILM } } as T;
      }
      if (action.type === "sign_in_stremio") {
        const after = next({ protection: { ...current.protection, stremioHeld: true } });
        return { snapshots: [after], answer: null } as T;
      }
      if (action.type === "save_to_library" || action.type === "remove_from_library") {
        await new Promise<void>((resolve, reject) => {
          release = (refusal) => (refusal ? reject(refusal) : resolve());
        });
        const { id } = action.title;
        entries =
          action.type === "save_to_library"
            ? [...entries, row(id, "The Paper Lantern")]
            : entries.filter((held) => held.id !== id);
        const after = next({ libraryRevision: (current.libraryRevision ?? 0) + 1 });
        return { snapshots: [after], answer: null } as T;
      }
      return { snapshots: [], answer: null } as T;
    },
    listen: async <T,>(event: string, handler: (event: { payload: T }) => void) => {
      if (event === SNAPSHOT_EVENT) {
        publish = handler as (event: { payload: Snapshot }) => void;
      }
      return () => {};
    },
  };
  return {
    client: new TauriLink(transport),
    sent,
    writes: () => sent.filter((action) => action.type.endsWith("_library")),
    answer: async (refusal?: object) => act(async () => release(refusal)),
  };
}

const press = (key: string) => fireEvent.keyDown(document.activeElement ?? document, { key });
const control = () => screen.getByTestId("title-library");

async function openTitle(host: ReturnType<typeof fakeHost>) {
  render(<MarqueeEntry client={host.client} />);
  const card = await screen.findByTestId("resume-tt1");
  act(() => {
    card.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Details" }));
  await screen.findByTestId("title-library");
}

describe("the Title page's Library control", () => {
  test("waits where it is, takes one press, and then offers to remove", async () => {
    const host = fakeHost();
    await openTitle(host);
    await waitFor(() => expect(control()).toHaveAccessibleDescription("Not in your Library"));

    act(() => control().focus());
    press("Select");
    press("Select");

    expect(control()).toHaveAccessibleName("Saving…");
    expect(control()).toHaveAttribute("aria-busy", "true");
    expect(control()).toHaveFocus();
    expect(host.writes()).toEqual([
      {
        type: "save_to_library",
        title: {
          addon: "cinemeta",
          id: "tt1",
          type: "movie",
          name: "The Paper Lantern",
          poster: null,
        },
      },
    ]);

    await host.answer();
    await waitFor(() => expect(control()).toHaveAccessibleName("Remove from Library"));
    expect(control()).toHaveAccessibleDescription("In your Library");
    expect(control()).toHaveFocus();
  });

  test("returns to what it was on a refusal, and says why", async () => {
    const host = fakeHost();
    await openTitle(host);
    fireEvent.click(control());

    await host.answer({ kind: "library", detail: "no network" });

    await waitFor(() => expect(control()).toHaveAccessibleName("Save to Library"));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "The Host could not save to the Stremio Library: no network.",
    );
  });

  test("with no account it leads to the sign-in, and Back returns to the Title", async () => {
    const host = fakeHost({ held: false });
    await openTitle(host);
    act(() => control().focus());
    press("Select");

    await screen.findByTestId("stremio-sign-in-level");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Sign in with a code" })).toHaveFocus(),
    );
    expect(host.writes()).toEqual([]);
    expect(host.sent.filter((action) => action.type === "library")).toEqual([]);

    press("Escape");
    await waitFor(() => expect(screen.queryByTestId("stremio-sign-in-level")).toBeNull());
    await waitFor(() => expect(control()).toHaveFocus());
  });

  test("comes back by itself once signed in", async () => {
    const host = fakeHost({ held: false });
    await openTitle(host);
    fireEvent.click(control());
    fireEvent.click(await screen.findByRole("button", { name: "Use email and password" }));
    fireEvent.change(screen.getByLabelText("Stremio email"), { target: { value: "a@b.test" } });
    fireEvent.change(screen.getByLabelText("Stremio password"), { target: { value: "x" } });
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));

    await waitFor(() => expect(screen.queryByTestId("stremio-sign-in-level")).toBeNull());
    expect(screen.getByTestId("title-library")).toBeInTheDocument();
    expect(host.writes()).toEqual([]);
  });
});

describe("a Library card's menu", () => {
  async function openRoom(rows: LibraryEntry[]) {
    const host = fakeHost({ rows });
    render(<MarqueeEntry client={host.client} />);
    await screen.findByTestId("resume-tt1");
    fireEvent.click(document.querySelector('[data-destination="library"]')!);
    await screen.findByTestId("library-grid");
    return host;
  }

  async function removeCard(host: ReturnType<typeof fakeHost>, id: string) {
    const card = screen.getByTestId(`library-card-${id}`);
    act(() => {
      card.focus();
      card.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Remove from Library" }));
    await host.answer();
  }

  test("removes the card and lands on its neighbour", async () => {
    const host = await openRoom([row("tt7", "Seven"), row("tt8", "Eight"), row("tt9", "Nine")]);

    await removeCard(host, "tt8");

    expect(host.writes()).toEqual([
      { type: "remove_from_library", title: { type: "movie", id: "tt8" } },
    ]);
    await waitFor(() => expect(screen.queryByTestId("library-card-tt8")).toBeNull());
    await waitFor(() => expect(screen.getByTestId("library-card-tt9")).toHaveFocus());
  });

  test("the last card hands focus to the filter, not to the rail", async () => {
    const host = await openRoom([row("tt7", "Seven")]);

    await removeCard(host, "tt7");

    await waitFor(() => expect(screen.getByTestId("library-filter-all")).toHaveFocus());
  });
});
