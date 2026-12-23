import { act, renderHook } from "@testing-library/react";
import { describe, expect, test, vi } from "vitest";

import type { ActionError } from "../errors";
import { NOTHING } from "../testing/snapshot";
import type { Snapshot } from "../wire";
import type { Ask } from "./useLanguageList";
import { useStreamBuffer } from "./useStreamBuffer";

type Outcome = Awaited<ReturnType<Ask>>;

function snapshotWith(seconds: number, megabytes: number): Snapshot {
  return {
    ...NOTHING,
    preferences: { ...NOTHING.preferences, streamBuffer: { seconds, megabytes } },
  };
}

/** The hook over an `ask` whose every answer waits to be given. */
function mount(snapshot: Snapshot | null = snapshotWith(300, 512)) {
  const answers: Array<(outcome: Outcome) => void> = [];
  const ask = vi.fn<Ask>(
    () => new Promise<Outcome>((resolve) => void answers.push(resolve)),
  );
  const view = renderHook((held: Snapshot | null) => useStreamBuffer(held, ask), {
    initialProps: snapshot,
  });
  return { ...view, ask, answer: (outcome: Outcome) => act(async () => answers.shift()!(outcome)) };
}

const pair = (seconds: number, megabytes: number) => ({
  type: "set_stream_buffer",
  seconds,
  megabytes,
});

describe("useStreamBuffer", () => {
  test("each press sends the pair, composed from the last press before the Host answers", async () => {
    const { result, ask } = mount();

    act(() => void result.current.pick({ seconds: 600 }));
    expect(ask).toHaveBeenLastCalledWith(pair(600, 512));
    expect(result.current.buffer).toEqual({ seconds: 600, megabytes: 512 });

    act(() => void result.current.pick({ megabytes: 1024 }));
    expect(ask).toHaveBeenLastCalledWith(pair(600, 1024));
    expect(result.current.buffer).toEqual({ seconds: 600, megabytes: 1024 });
  });

  test("a refusal puts the Host's pair back and keeps the reason until the next press", async () => {
    const refusal: ActionError = { kind: "store", detail: "read-only" };
    const { result, answer } = mount();

    act(() => void result.current.pick({ seconds: 600 }));
    await answer({ error: refusal });
    expect(result.current.buffer).toEqual({ seconds: 300, megabytes: 512 });
    expect(result.current.error).toEqual(refusal);

    act(() => void result.current.pick({ seconds: 60 }));
    expect(result.current.error).toBeNull();
  });

  test("an interrupted press puts the Host's pair back and says nothing", async () => {
    const { result, answer } = mount();

    act(() => void result.current.pick({ seconds: 600 }));
    await answer({ error: null, interrupted: true });

    expect(result.current.buffer).toEqual({ seconds: 300, megabytes: 512 });
    expect(result.current.error).toBeNull();
  });

  test("a pair the Host publishes replaces the draft", () => {
    const { result, rerender } = mount();

    rerender(snapshotWith(90, 384));

    expect(result.current.buffer).toEqual({ seconds: 90, megabytes: 384 });
  });
});
