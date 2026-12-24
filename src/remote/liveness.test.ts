import { describe, expect, test } from "vitest";

import { LIVENESS, onTick, onWake, type TickFacts, type WakeFacts } from "./liveness";

/** A paired, open, idle link: what most cases change one fact of. */
const AWAKE: WakeFacts = { socket: "open", ready: true, asking: 0 };

const QUIET: TickFacts = {
  hidden: false,
  socket: "open",
  ready: true,
  asking: 0,
  quietFor: 0,
  sinceGreeting: 0,
};

describe("a page looked at again", () => {
  test("asks the Host at once whether its socket is still there, however long it was away", () => {
    // Replacing a socket the page had been away from for long made every
    // unlock a reconnect, though the socket was usually still good: the Host
    // keeps a sleeping phone's connection, and asking costs one round trip.
    expect(onWake(AWAKE)).toBe("probe");
  });

  test("does not ask while a command is on its way", () => {
    // A Change in flight on the connection thread can exceed `probeWait`, so a
    // greeting while asking uses `onTick`'s longer deadline instead.
    expect(onWake({ ...AWAKE, asking: 1 })).toBe("none");
  });

  test("does not greet a connection that has not paired", () => {
    // A greeting there would race a pairing and could undo it.
    expect(onWake({ ...AWAKE, ready: false })).toBe("none");
  });

  test("connects at once when it holds no socket, and leaves an opening one alone", () => {
    expect(onWake({ ...AWAKE, socket: "none" })).toBe("connect");
    expect(onWake({ ...AWAKE, socket: "opening" })).toBe("none");
  });

  test("gives a waking phone time to answer", () => {
    // A phone's radio takes a moment to come back from sleep, and the Host may
    // be finishing a write; a second and a half called live sockets dead.
    expect(LIVENESS.probeWait).toBeGreaterThanOrEqual(3_000);
  });
});

describe("the link's own clock", () => {
  test("greets a quiet Host so there is something to hear", () => {
    expect(onTick({ ...QUIET, quietFor: LIVENESS.greetAfter - 1 })).toBe("none");
    expect(
      onTick({
        ...QUIET,
        quietFor: LIVENESS.greetAfter,
        sinceGreeting: LIVENESS.greetAfter,
      }),
    ).toBe("greet");
    expect(
      onTick({ ...QUIET, quietFor: LIVENESS.greetAfter + 5_000, sinceGreeting: 5_000 }),
      "one greeting per quiet spell, not one per tick",
    ).toBe("none");
  });

  test("replaces a socket that stays silent after it was greeted", () => {
    expect(
      onTick({ ...QUIET, quietFor: LIVENESS.deadAfter, sinceGreeting: 15_000 }),
    ).toBe("replace");
  });

  test("a silent socket outlasts a play waiting on a slow Addon and the engine", () => {
    // 30 s is one Addon's fetch timeout, 5 s the Torrent engine's answer bound.
    const asked = { ...QUIET, asking: 1 };
    expect(onTick({ ...asked, quietFor: 35_000 })).not.toBe("replace");
    expect(onTick({ ...asked, quietFor: 40_000 })).toBe("replace");
  });

  test("greets while a command is on its way, and waits longer before replacing", () => {
    // Questions run off the connection thread so a greeting is answered promptly
    // while slow Addon fetches are in flight; `deadWhileAskingAfter` stays
    // above `deadAfter` (and below the old 90 s workaround) for a slow Change.
    expect(LIVENESS.deadWhileAskingAfter).toBeGreaterThan(LIVENESS.deadAfter);
    expect(LIVENESS.deadWhileAskingAfter).toBeLessThan(90_000);
    expect(
      onTick({
        ...QUIET,
        asking: 2,
        quietFor: LIVENESS.greetAfter,
        sinceGreeting: LIVENESS.greetAfter,
      }),
    ).toBe("greet");
    expect(
      onTick({
        ...QUIET,
        asking: 2,
        quietFor: LIVENESS.deadAfter,
        sinceGreeting: 5_000,
      }),
    ).toBe("none");
    expect(
      onTick({
        ...QUIET,
        asking: 2,
        quietFor: LIVENESS.deadWhileAskingAfter,
        sinceGreeting: 5_000,
      }),
    ).toBe("replace");
  });

  test("leaves a hidden page, an opening socket and an unpaired idle one alone", () => {
    const silent = { ...QUIET, quietFor: 10 * 60_000, sinceGreeting: 10 * 60_000 };
    expect(onTick({ ...silent, hidden: true }), "a hidden page waits to be looked at").toBe(
      "none",
    );
    expect(onTick({ ...silent, socket: "opening" })).toBe("none");
    expect(onTick({ ...silent, socket: "none" })).toBe("none");
    expect(
      onTick({ ...silent, ready: false }),
      "the Host pushes nothing to the gate, so its silence says nothing",
    ).toBe("none");
    expect(
      onTick({ ...silent, ready: false, asking: 1 }),
      "a pairing that never comes back is a dead socket all the same",
    ).toBe("replace");
  });
});
