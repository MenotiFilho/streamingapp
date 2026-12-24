import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test } from "vitest";

import type { Action, LibraryEntry, Snapshot, Title } from "../core/wire";
import { FakeHost, type HostAnswer } from "./fakeHost.testing";
import { NOTHING } from "./fakeSocket.testing";
import { RemoteApp } from "./RemoteApp";

/** Saving and removing on the Remote (#553). */

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});
afterEach(cleanup);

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

function mount({ held = true, rows = [] as LibraryEntry[], refusal = null as HostAnswer | null } = {}) {
  let entries = rows;
  let current: Snapshot = {
    ...NOTHING,
    protection: { ...NOTHING.protection, tmdbHeld: true, stremioHeld: held },
    continueWatching: [
      {
        video: { id: "tt1", name: null, season: null, episode: null, thumbnail: null, airDate: null },
        title: { addon: "cinemeta", id: "tt1", type: "movie", name: "The Paper Lantern", poster: null, background: null },
        position: 100,
        duration: 600,
        watched: false,
        upNext: false,
      },
    ],
    addons: [
      {
        id: "cinemeta",
        name: "Cinemeta",
        version: "3.0.14",
        resources: [{ name: "meta", types: ["movie"], idPrefixes: ["tt"] }],
        types: ["movie"],
        catalogs: [],
        idPrefixes: ["tt"],
        behaviorHints: { configurable: false, configurationRequired: false },
        enabled: true,
      },
    ],
  };
  const host: FakeHost = new FakeHost(current, (action: Action) => {
    if (action.type === "library") {
      return { snapshots: [], answer: { library: { entries, failure: null } } };
    }
    if (action.type === "open_title") {
      return { snapshots: [], answer: { title: FILM } };
    }
    if (action.type === "save_to_library" || action.type === "remove_from_library") {
      if (refusal) {
        return refusal;
      }
      const { id } = action.title;
      entries =
        action.type === "save_to_library"
          ? [...entries, row(id, "The Paper Lantern")]
          : entries.filter((each) => each.id !== id);
      current = {
        ...current,
        revision: current.revision + 1,
        libraryRevision: (current.libraryRevision ?? 0) + 1,
      };
      host.publish(current);
      return { snapshots: [current], answer: null };
    }
    return { snapshots: [], answer: null };
  });
  render(<RemoteApp link={host} />);
  return host;
}

async function openTitle() {
  fireEvent.contextMenu(await screen.findByTestId("resume-tt1"));
  fireEvent.click(await screen.findByRole("button", { name: "Details" }));
  return screen.findByTestId("title-library");
}

describe("the Remote's Title page", () => {
  test("saves, and then offers to remove", async () => {
    const host = mount();
    const control = await openTitle();
    await waitFor(() => expect(control).toHaveAccessibleDescription("Not in your Library"));

    fireEvent.click(control);

    await waitFor(() => expect(control).toHaveAccessibleName("Remove from Library"));
    expect(host.asked("save_to_library")).toHaveLength(1);
  });

  test("says why a save failed", async () => {
    mount({ refusal: { kind: "unsaveable_title" } });
    const control = await openTitle();

    fireEvent.click(control);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "This Title has no id the Stremio account can save it under.",
    );
    expect(control).toHaveAccessibleName("Save to Library");
  });

  test("with no account it offers the sign-in, and Back returns to the Title", async () => {
    const host = mount({ held: false });
    fireEvent.click(await openTitle());

    await screen.findByTestId("remote-stremio-sign-in");
    expect(host.asked("save_to_library")).toEqual([]);
    expect(host.asked("library")).toEqual([]);

    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(await screen.findByTestId("title-library")).toBeInTheDocument();
  });
});

describe("a Library card's sheet on the Remote", () => {
  async function openRoom(rows: LibraryEntry[]) {
    const host = mount({ rows });
    await screen.findByTestId("resume-tt1");
    fireEvent.click(screen.getByRole("button", { name: "Library" }));
    await screen.findByTestId("library-grid");
    return host;
  }

  async function removeCard(id: string) {
    fireEvent.contextMenu(screen.getByTestId(`library-card-${id}`));
    await act(async () => {
      fireEvent.click(await screen.findByRole("button", { name: "Remove from Library" }));
    });
  }

  test("removes the card and lands on its neighbour", async () => {
    await openRoom([row("tt7", "Seven"), row("tt8", "Eight")]);

    await removeCard("tt8");

    await waitFor(() => expect(screen.getByTestId("library-card-tt7")).toHaveFocus());
    expect(screen.queryByTestId("library-card-tt8")).toBeNull();
    expect(screen.queryByTestId("card-menu")).toBeNull();
  });

  test("the last card hands focus to the chosen filter", async () => {
    await openRoom([row("tt7", "Seven")]);

    await removeCard("tt7");

    await waitFor(() => expect(screen.getByTestId("library-filter-all")).toHaveFocus());
  });
});
