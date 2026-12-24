import { act, fireEvent, render, screen } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, beforeAll, describe, expect, test, vi } from "vitest";

import type { HostLink } from "../../core/link";
import { NOTHING } from "../../core/testing/snapshot";
import type { Action, Response, Snapshot } from "../../core/wire";
import { MarqueeEntry } from "./MarqueeEntry";

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations ?? false;
});

const HELD: Snapshot = {
  ...NOTHING,
  revision: NOTHING.revision + 1,
  protection: { ...NOTHING.protection, stremioHeld: true },
};

const ENTRY = {
  id: "tt1",
  name: "A Title",
  type: "movie",
  poster: null,
  posterShape: "poster" as const,
  mtime: 0,
  videoId: null,
  position: null,
  duration: null,
  continueWatching: false,
};

async function library(snapshot: Snapshot, expired: { now: boolean }) {
  let publish: (next: Snapshot) => void = () => {};
  const link: HostLink = {
    snapshot: () => Promise.resolve(snapshot),
    dispatch: async (action: Action): Promise<Response> => ({
      snapshots: [],
      answer:
        action.type === "library"
          ? {
              library: expired.now
                ? { entries: [], failure: { kind: "library", detail: "Session does not exist" } }
                : { entries: [ENTRY], failure: null },
            }
          : action.type === "start_stremio_code"
            ? { stremio_code: { code: "AB12", link: "https://example.org/c", waitSeconds: 300 } }
            : null,
    }),
    onSnapshot: (handler) => {
      publish = handler;
      return () => {};
    },
    onRevision: () => () => {},
    onStreams: () => () => {},
    state: () => ({ kind: "ready", device: null }),
    onState: () => () => {},
    close: () => {},
  };
  render(<MarqueeEntry client={link} />);
  const item = await vi.waitFor(() => {
    const found = document.querySelector<HTMLElement>('[data-destination="library"]');
    expect(found).not.toBeNull();
    return found!;
  });
  await act(async () => {
    fireEvent.click(item);
  });
  const start = await screen.findByRole("button", { name: "Sign in with a code" });
  act(() => start.focus());
  await act(async () => {
    fireEvent.click(start);
  });
  return (next: Snapshot) => act(async () => publish(next));
}

describe("where focus lands in the Library once signed in (#548)", () => {
  const allChip = () => screen.getByTestId("library-filter-all");

  test("a first sign-in enters the Library as arriving does, not the rail", async () => {
    const publish = await library(NOTHING, { now: false });

    await publish(HELD);

    await screen.findByTestId("library-card-tt1");
    await vi.waitFor(() => expect(document.activeElement).toBe(allChip()));
  });

  test("so does an expired session signed in again", async () => {
    const expired = { now: true };
    const publish = await library(HELD, expired);

    expired.now = false;
    await publish({ ...HELD, revision: HELD.revision + 1 });

    await screen.findByTestId("library-card-tt1");
    await vi.waitFor(() => expect(document.activeElement).toBe(allChip()));
  });
});
