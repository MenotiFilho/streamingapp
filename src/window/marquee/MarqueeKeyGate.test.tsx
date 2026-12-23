import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, beforeAll, describe, expect, test } from "vitest";

import { explain } from "../../core/errors";
import type { HostLink } from "../../core/link";
import { TMDB_NOTICE } from "../../core/settingsRegister";
import {
  TMDB_GATE_EMPTY,
  TMDB_GATE_TITLE,
  TMDB_KEY_FIELD_LABEL,
  TMDB_KEY_SETTINGS_URL,
} from "../../core/tmdbGate";
import type { Action, Response, Snapshot } from "../../core/wire";
import { NOTHING } from "../../core/testing/snapshot";
import { MarqueeEntry } from "./MarqueeEntry";

function fakeWindowLink(initial: Snapshot | null) {
  let held = initial;
  let resolveSnapshot: ((snapshot: Snapshot) => void) | null = null;
  const listeners = new Set<(snapshot: Snapshot) => void>();
  const dispatched: Action[] = [];
  let onDispatch: ((action: Action) => Promise<Response>) | null = null;

  const publish = (next: Snapshot) => {
    held = next;
    for (const listener of [...listeners]) {
      listener(next);
    }
    if (resolveSnapshot) {
      const done = resolveSnapshot;
      resolveSnapshot = null;
      done(next);
    }
  };

  const link: HostLink = {
    snapshot: () =>
      held !== null
        ? Promise.resolve(held)
        : new Promise<Snapshot>((resolve) => {
            resolveSnapshot = resolve;
          }),
    dispatch: (action) => {
      dispatched.push(action);
      if (onDispatch) {
        return onDispatch(action);
      }
      return Promise.resolve({ snapshots: [], answer: null });
    },
    onSnapshot: (handler) => {
      listeners.add(handler);
      return () => {
        listeners.delete(handler);
      };
    },
    onRevision: () => () => {},
    onStreams: () => () => {},
    state: () => ({
      kind: "ready",
      device: { id: "win", name: "This window", pairedAt: 0, lastConnectedAt: null },
    }),
    onState: () => () => {},
    close: () => {},
  };

  return {
    link,
    dispatched,
    publish,
    setHandler: (handler: (action: Action) => Promise<Response>) => {
      onDispatch = handler;
    },
  };
}

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});

describe("MarqueeKeyGate in the window shell", () => {
  test("never flashes the gate while the first Snapshot is still pending", async () => {
    const host = fakeWindowLink(null);
    render(<MarqueeEntry client={host.link} />);

    await Promise.resolve();
    expect(screen.queryByTestId("tmdb-key-gate")).not.toBeInTheDocument();
    expect(screen.getByTestId("shell-frame")).toBeInTheDocument();

    await act(async () => {
      host.publish({
        ...NOTHING,
        protection: { ...NOTHING.protection, tmdbHeld: false },
      });
    });
    expect(await screen.findByTestId("tmdb-key-gate")).toBeInTheDocument();
  });

  test("focuses the key field, ignores Escape/Back, and shows URL and TMDB attribution", async () => {
    const host = fakeWindowLink({
      ...NOTHING,
      protection: { ...NOTHING.protection, tmdbHeld: false },
    });
    render(<MarqueeEntry client={host.link} />);

    const input = await screen.findByLabelText(TMDB_KEY_FIELD_LABEL);
    expect(input).toHaveFocus();
    expect(screen.getByRole("heading", { name: TMDB_GATE_TITLE })).toBeInTheDocument();
    expect(screen.getByText(TMDB_KEY_SETTINGS_URL)).toBeInTheDocument();
    expect(screen.getByText(TMDB_NOTICE)).toBeInTheDocument();

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "GoBack" });
    expect(screen.getByTestId("tmdb-key-gate")).toBeInTheDocument();
    expect(input).toHaveFocus();

    // Gamepad B (button 1) does not leave the gate either.
    const previousGetGamepads = Object.getOwnPropertyDescriptor(navigator, "getGamepads");
    Object.defineProperty(navigator, "getGamepads", {
      configurable: true,
      value: () => [
        {
          mapping: "standard",
          connected: true,
          buttons: [{ pressed: false }, { pressed: true }],
          axes: [],
        } as unknown as Gamepad,
      ],
    });
    try {
      const saveButton = screen.getByRole("button", { name: "Save key" });
      saveButton.focus();
      fireEvent.keyDown(document, { key: "Backspace" });
      await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
      expect(screen.getByTestId("tmdb-key-gate")).toBeInTheDocument();
    } finally {
      if (previousGetGamepads) {
        Object.defineProperty(navigator, "getGamepads", previousGetGamepads);
      } else {
        delete (navigator as { getGamepads?: unknown }).getGamepads;
      }
    }
  });

  test("refuses an empty submit locally without dispatching", async () => {
    const host = fakeWindowLink({
      ...NOTHING,
      protection: { ...NOTHING.protection, tmdbHeld: false },
    });
    render(<MarqueeEntry client={host.link} />);

    const input = await screen.findByLabelText(TMDB_KEY_FIELD_LABEL);
    fireEvent.click(screen.getByRole("button", { name: "Save key" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(TMDB_GATE_EMPTY);
    expect(host.dispatched).toEqual([]);
    expect(input).toHaveFocus();
  });

  test("keeps the draft and shows the refusal on 401, then enters the shell once accepted", async () => {
    const host = fakeWindowLink({
      ...NOTHING,
      protection: { ...NOTHING.protection, tmdbHeld: false },
    });
    host.setHandler(async (action) => {
      if (action.type === "set_tmdb_key" && action.key === "bad-key") {
        throw { kind: "tmdb_key_refused" };
      }
      const next: Snapshot = {
        ...NOTHING,
        revision: 2,
        protection: { ...NOTHING.protection, tmdbHeld: true },
      };
      host.publish(next);
      return { snapshots: [next], answer: null };
    });

    render(<MarqueeEntry client={host.link} />);

    const input = await screen.findByLabelText(TMDB_KEY_FIELD_LABEL);
    fireEvent.change(input, { target: { value: "  bad-key  " } });
    fireEvent.click(screen.getByRole("button", { name: "Save key" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      explain({ kind: "tmdb_key_refused" }),
    );
    expect(input).toHaveValue("  bad-key  ");
    expect(input).toHaveFocus();
    expect(screen.getByTestId("tmdb-key-gate")).toBeInTheDocument();

    fireEvent.change(input, { target: { value: "0123456789abcdef0123456789abcdef" } });
    fireEvent.click(screen.getByRole("button", { name: "Save key" }));

    await waitFor(() =>
      expect(host.dispatched).toEqual([
        { type: "set_tmdb_key", key: "bad-key" },
        { type: "set_tmdb_key", key: "0123456789abcdef0123456789abcdef" },
      ]),
    );
    expect(await screen.findByTestId("shell-frame")).toBeInTheDocument();
    expect(screen.queryByTestId("tmdb-key-gate")).not.toBeInTheDocument();
  });
});
