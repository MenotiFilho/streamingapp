import { useCallback, useEffect, useRef, useState } from "react";

import type { ActionOutcome } from "../answers";
import {
  IDLE,
  answeredStart,
  atTime,
  holdsWait,
  mayHaveSignedIn,
  secondsLeft,
  type CodeSignIn,
} from "../stremioCode";
import type { Action } from "../wire";

export type StremioCodeOptions = {
  ask: (action: Action) => Promise<ActionOutcome>;
  /** The Snapshot's, which an approval moves on. */
  revision: number;
  /** For an expired session: ask the account whether it answers now. */
  checkSignedIn?: () => Promise<boolean>;
};

/** The sign-in by code of one screen. The code lives only as long as it does. */
export function useStremioCode({ ask, revision, checkSignedIn }: StremioCodeOptions) {
  const [state, setState] = useState<CodeSignIn>(IDLE);
  const [now, setNow] = useState(() => Date.now());
  const latest = useRef(state);
  /** Which start is current; leaving moves it on. */
  const run = useRef(0);
  const latestAsk = useRef(ask);
  latestAsk.current = ask;
  const latestRevision = useRef(revision);
  latestRevision.current = revision;
  const latestCheck = useRef(checkSignedIn);
  latestCheck.current = checkSignedIn;

  const show = useCallback((next: CodeSignIn) => {
    latest.current = next;
    setState(next);
  }, []);

  const giveUp = useCallback(() => {
    run.current += 1;
    if (holdsWait(latest.current)) {
      void latestAsk.current({ type: "cancel_stremio_code" });
    }
    latest.current = IDLE;
  }, []);

  const cancel = useCallback(() => {
    giveUp();
    setState(IDLE);
  }, [giveUp]);

  const start = useCallback(async () => {
    const mine = ++run.current;
    show({ kind: "asking" });
    const outcome = await latestAsk.current({ type: "start_stremio_code" });
    if (run.current === mine) {
      setNow(Date.now());
      show(answeredStart(outcome, Date.now(), latestRevision.current));
    } else if (latest.current.kind === "idle" && outcome.response?.answer) {
      // Left before it came: the Host must not go on waiting for it.
      void latestAsk.current({ type: "cancel_stremio_code" });
    }
  }, [show]);

  useEffect(() => giveUp, [giveUp]);

  const waiting = state.kind === "waiting";
  useEffect(() => {
    if (!waiting) {
      return;
    }
    const tick = () => {
      setNow(Date.now());
      show(atTime(latest.current, Date.now()));
    };
    const timer = window.setInterval(tick, 1_000);
    document.addEventListener("visibilitychange", tick);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", tick);
    };
  }, [waiting, show]);

  const checking = useRef(false);
  const [checked, setChecked] = useState(0);
  const checkedRevision = useRef<number | null>(null);
  useEffect(() => {
    const check = latestCheck.current;
    if (
      !check ||
      checking.current ||
      checkedRevision.current === revision ||
      !mayHaveSignedIn(latest.current, revision)
    ) {
      return;
    }
    checking.current = true;
    checkedRevision.current = revision;
    const mine = run.current;
    void check().then((signedIn) => {
      checking.current = false;
      if (run.current !== mine) {
        return;
      }
      if (signedIn) {
        run.current += 1;
        show({ kind: "signedIn" });
      } else {
        setChecked((count) => count + 1);
      }
    });
  }, [revision, checked, show]);

  return { state, secondsLeft: secondsLeft(state, now), start, cancel };
}
