import { afterEach, describe, expect, test } from "vitest";

import { Session } from "../core/session";
import { fakeLink, ISSUED_TOKEN, NOTHING, PHONE, type FakeHostOptions } from "./fakeSocket.testing";

/**
 * A connection lost between a command and its Reply (#464). The Host may have
 * applied a Change, so the Snapshot after the next greeting is what says.
 */

let release: () => void = () => undefined;
afterEach(() => release());

async function paired(options: FakeHostOptions = {}) {
  const held = fakeLink(
    { known: { device: PHONE, token: ISSUED_TOKEN }, ...options },
    ISSUED_TOKEN,
  );
  release = held.release;
  const session = new Session(held.link);
  session.start();
  await held.host.connect();
  return { ...held, session };
}

/** Let the link's turns run: a dispatch waits one before it writes. */
const settle = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

async function reconnect(host: Awaited<ReturnType<typeof paired>>["host"]): Promise<void> {
  host.holdReplies(false);
  host.flush();
  await host.connect();
  await settle();
}

const RESUME = { type: "resume", video: { type: "movie", id: "tt1" } } as const;

describe("a Change cut off by a dropped connection", () => {
  test("raises no error, and the Snapshot after the greeting shows what it did", async () => {
    const { host, session } = await paired();
    host.holdReplies();

    const taken = session.take(RESUME);
    await settle();
    expect(host.received()).toEqual([RESUME]);

    host.apply({ playback: { ...NOTHING.playback, state: "playing" } });
    host.drop();
    await reconnect(host);

    await expect(taken).resolves.toBeNull();
    expect(session.getState().error).toBeNull();
    expect(session.getState().pending.size).toBe(0);
    expect(session.getState().snapshot?.playback.state).toBe("playing");
    // Nothing is sent twice.
    expect(host.received()).toEqual([RESUME]);
  });

  test("tells a caller that asked that it was interrupted, not refused or done", async () => {
    const { host, session } = await paired();
    host.holdReplies();

    const asked = session.ask(RESUME);
    await settle();
    host.drop();

    await expect(asked).resolves.toEqual({ response: null, error: null, interrupted: true });
  });

  test("raises no error where the link gave up on a silent socket", async () => {
    const { host, session, page, clock } = await paired();
    host.holdReplies();
    const taken = session.take(RESUME);
    await settle();

    host.stall();
    page.hide();
    clock.advance(10 * 60_000);
    page.show();
    host.flush();

    await expect(taken).resolves.toBeNull();
    expect(session.getState().error).toBeNull();
  });

  test("still says so where this device has no Snapshot coming: a pairing", async () => {
    const held = fakeLink();
    release = held.release;
    const session = new Session(held.link);
    session.start();
    await held.host.connect();
    held.host.holdReplies();

    const taken = session.take({ type: "pair_device", code: "ABCDEF", name: "Phone" });
    await settle();
    held.host.drop();
    await taken;

    expect(session.getState().error?.kind).toBe("unreachable");
  });

  test("a Change made while already disconnected still says so", async () => {
    const { host, session, clock } = await paired();
    host.holdOpens();
    host.drop();

    const taken = session.take(RESUME);
    await settle();
    clock.advance(10 * 60_000);
    host.flush();
    await taken;

    expect(session.getState().error?.kind).toBe("unreachable");
  });

  test("a refusal the Host answered is still shown", async () => {
    const { session } = await paired({
      refuses: { action: RESUME, error: { kind: "no_progress" } },
    });

    await session.take(RESUME);

    expect(session.getState().error).toEqual({ kind: "no_progress" });
  });
});

describe("a question cut off the same way", () => {
  test("fails, and its retry asks again and is answered", async () => {
    const { host, session } = await paired();
    host.holdReplies();

    session.searchCatalogs.search("a film");
    await settle();
    host.drop();
    await settle();
    expect(session.searchCatalogs.answer("a film").failure?.kind).toBe("unreachable");

    await reconnect(host);
    session.searchCatalogs.retry("a film");
    await settle();

    expect(session.searchCatalogs.answer("a film")).toEqual({ rows: [], failure: null });
    expect(host.received()).toHaveLength(2);
  });
});
