import { act, fireEvent, render, screen } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, beforeAll, describe, expect, test, vi } from "vitest";

import { markPointer } from "../../core/inputModality";
import type { HostLink } from "../../core/link";
import { NOTHING } from "../../core/testing/snapshot";
import { DATA_GATE_IMPORT } from "../../core/dataFile";
import { TMDB_KEY_FIELD_LABEL } from "../../core/tmdbGate";
import type { Action, Snapshot } from "../../core/wire";
import { DeviceContext, type Device } from "../device";
import { MarqueeEntry } from "./MarqueeEntry";

/** A Host that answers one Snapshot and keeps the Actions it is sent. */
function host(snapshot: Snapshot) {
  const dispatched: Action[] = [];
  const link: HostLink = {
    snapshot: () => Promise.resolve(snapshot),
    dispatch: (action) => {
      dispatched.push(action);
      return Promise.resolve({ snapshots: [], answer: null });
    },
    onSnapshot: () => () => {},
    onRevision: () => () => {},
    onStreams: () => () => {},
    state: () => ({ kind: "ready", device: null }),
    onState: () => () => {},
    close: () => {},
  };
  return { link, dispatched };
}

const NO_KEY: Snapshot = {
  ...NOTHING,
  protection: { ...NOTHING.protection, tmdbHeld: false },
};

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});

async function room(snapshot: Snapshot, device: Device) {
  const held = host(snapshot);
  markPointer();
  render(
    <DeviceContext value={device}>
      <MarqueeEntry client={held.link} dataFiles={null} />
    </DeviceContext>,
  );
  await act(async () => {});
  return held;
}

describe("the window on a TV", () => {
  test("Back at Home's root leaves the app", async () => {
    const leave = vi.fn();
    await room(NOTHING, { windowed: false, leave });
    await screen.findByTestId("shell-frame");

    fireEvent.keyDown(document, { key: "Escape" });

    expect(leave).toHaveBeenCalledTimes(1);
  });

  test("Back at the key's gate leaves the app, and no Data file is offered", async () => {
    const leave = vi.fn();
    await room(NO_KEY, { windowed: false, leave });
    await screen.findByLabelText(TMDB_KEY_FIELD_LABEL);

    expect(screen.queryByRole("button", { name: DATA_GATE_IMPORT })).toBeNull();
    fireEvent.keyDown(document, { key: "Escape" });

    expect(leave).toHaveBeenCalledTimes(1);
  });
});
