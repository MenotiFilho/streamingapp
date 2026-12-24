import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import type { ActionOutcome } from "../answers";
import type { Action, StremioAccount } from "../wire";
import { useStremioAccount } from "./useStremioAccount";

function answered(name: string): ActionOutcome {
  const account: StremioAccount = { name, email: null, avatar: null, additionalProfile: false };
  return { response: { snapshots: [], answer: { stremio_account: account } }, error: null };
}

function host() {
  const asked: Action[] = [];
  const answers: ((outcome: ActionOutcome) => void)[] = [];
  const ask = (action: Action) => {
    asked.push(action);
    return new Promise<ActionOutcome>((resolve) => answers.push(resolve));
  };
  const answer = async (index: number, outcome: ActionOutcome) => {
    await act(async () => answers[index]!(outcome));
  };
  return { asked, ask, answer };
}

const mount = (ask: ReturnType<typeof host>["ask"], signedIn = true) =>
  renderHook((props) => useStremioAccount({ ask, ...props }), {
    initialProps: { held: signedIn, revision: 1 },
  });

describe("useStremioAccount", () => {
  it("asks once, and not again on a render that moves nothing of the account", async () => {
    const { asked, ask, answer } = host();
    const hook = mount(ask);
    expect(hook.result.current).toEqual({ kind: "reading" });

    await answer(0, answered("Ada"));
    hook.rerender({ held: true, revision: 1 });

    expect(asked).toEqual([{ type: "stremio_account" }]);
    expect(hook.result.current).toMatchObject({ kind: "read", account: { name: "Ada" } });
  });

  it("asks nothing signed out", () => {
    const { asked, ask } = host();
    mount(ask, false);
    expect(asked).toEqual([]);
  });

  it("never shows one account's answer for the next", async () => {
    const { asked, ask, answer } = host();
    const hook = mount(ask);
    await answer(0, answered("Ada"));

    hook.rerender({ held: true, revision: 2 });

    expect(hook.result.current).toEqual({ kind: "reading" });
    expect(asked).toHaveLength(2);
  });

  it("drops an answer that comes after the account changed", async () => {
    const { ask, answer } = host();
    const hook = mount(ask);
    hook.rerender({ held: true, revision: 2 });

    await answer(1, answered("Grace"));
    await answer(0, answered("Ada"));

    expect(hook.result.current).toMatchObject({ account: { name: "Grace" } });
  });

  it("keeps the failure it was refused with", async () => {
    const { ask, answer } = host();
    const hook = mount(ask);

    await answer(0, { response: null, error: { kind: "sync", detail: "no" } });

    expect(hook.result.current).toEqual({ kind: "failed", error: { kind: "sync", detail: "no" } });
  });

  it("takes a dropped connection as not read", async () => {
    const { ask, answer } = host();
    const hook = mount(ask);

    await answer(0, { response: null, error: null, interrupted: true });

    expect(hook.result.current).toEqual({ kind: "failed", error: null });
  });
});
