import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import type { ActionOutcome } from "../answers";
import type { Action } from "../wire";
import { useStremioCode } from "./useStremioCode";

const CODE: ActionOutcome = {
  response: {
    snapshots: [],
    answer: { stremio_code: { code: "AB12", link: "https://example.org/c", waitSeconds: 10 } },
  },
  error: null,
};
const NOTHING: ActionOutcome = { response: { snapshots: [], answer: null }, error: null };

beforeEach(() => vi.useFakeTimers({ now: 0 }));
afterEach(() => vi.useRealTimers());

function mount({
  start = async () => CODE,
  check,
}: {
  start?: () => Promise<ActionOutcome>;
  check?: () => Promise<boolean>;
} = {}) {
  const sent: Action["type"][] = [];
  const ask = async (action: Action) => {
    sent.push(action.type);
    return action.type === "start_stremio_code" ? start() : NOTHING;
  };
  const view = renderHook(
    ({ revision }) => useStremioCode({ ask, revision, checkSignedIn: check }),
    { initialProps: { revision: 1 } },
  );
  return { sent, ...view };
}

const press = async (action: () => unknown) => {
  await act(async () => {
    action();
  });
};

describe("useStremioCode", () => {
  test("asks for nothing until told to", () => {
    const { sent } = mount();

    expect(sent).toEqual([]);
  });

  test("leaving while a code is shown cancels it", async () => {
    const { sent, result, unmount } = mount();
    await press(() => result.current.start());

    unmount();

    expect(sent).toEqual(["start_stremio_code", "cancel_stremio_code"]);
  });

  test("a code arriving after the screen was left is given up too", async () => {
    let answer: (outcome: ActionOutcome) => void = () => {};
    const { sent, result, unmount } = mount({
      start: () => new Promise((resolve) => (answer = resolve)),
    });
    await press(() => result.current.start());
    unmount();

    await press(() => answer(CODE));

    expect(sent).toEqual(["start_stremio_code", "cancel_stremio_code", "cancel_stremio_code"]);
  });

  test("the countdown ends the code, and leaving then cancels nothing", async () => {
    const { sent, result, unmount } = mount();
    await press(() => result.current.start());

    await act(async () => {
      await vi.advanceTimersByTimeAsync(10_000);
    });

    expect(result.current.state.kind).toBe("ended");
    unmount();
    expect(sent).toEqual(["start_stremio_code"]);
  });

  test("on return to the tab the time is read off the clock at once", async () => {
    const { result } = mount();
    await press(() => result.current.start());
    vi.setSystemTime(60_000);

    await press(() => document.dispatchEvent(new Event("visibilitychange")));

    expect(result.current.state.kind).toBe("ended");
  });

  test("a newer Snapshot has the account asked again, and drops the code once it answers", async () => {
    let signedIn = false;
    const check = vi.fn(async () => signedIn);
    const { result, rerender } = mount({ check });
    await press(() => result.current.start());
    expect(check).not.toHaveBeenCalled();

    await press(() => rerender({ revision: 2 }));
    expect(result.current.state.kind).toBe("waiting");

    signedIn = true;
    await press(() => rerender({ revision: 3 }));
    expect(result.current.state).toEqual({ kind: "signedIn" });
  });

  test("a Snapshot that arrives during a check is checked after it", async () => {
    const answers: Array<(signedIn: boolean) => void> = [];
    const check = vi.fn(() => new Promise<boolean>((resolve) => answers.push(resolve)));
    const { result, rerender } = mount({ check });
    await press(() => result.current.start());
    await press(() => rerender({ revision: 2 }));
    await press(() => rerender({ revision: 3 }));
    expect(check).toHaveBeenCalledTimes(1);

    await press(() => answers[0]!(false));

    expect(check).toHaveBeenCalledTimes(2);
  });
});
