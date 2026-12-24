import { useEffect, useRef, useState } from "react";

import { answeredStremioAccount, type ActionOutcome } from "../answers";
import type { AccountRead } from "../stremioAccount";
import type { Action } from "../wire";

export type StremioAccountOptions = {
  ask: (action: Action) => Promise<ActionOutcome>;
  /** The Snapshot's `stremioHeld`. */
  held: boolean;
  /** The Snapshot's `accountRevision`: it moves when the account does. */
  revision: number;
};

const READING: AccountRead = { kind: "reading" };

/**
 * The account of one screen: asked when it opens and again when the account
 * changes. An answer is only ever shown for the account it was asked of.
 */
export function useStremioAccount({ ask, held, revision }: StremioAccountOptions): AccountRead {
  const [answer, setAnswer] = useState<{ revision: number; read: AccountRead } | null>(null);
  const latestAsk = useRef(ask);
  latestAsk.current = ask;

  useEffect(() => {
    if (!held) {
      return;
    }
    let current = true;
    setAnswer(null);
    void latestAsk.current({ type: "stremio_account" }).then((outcome) => {
      if (!current) {
        return;
      }
      const account = answeredStremioAccount(outcome.response);
      setAnswer({
        revision,
        read: account ? { kind: "read", account } : { kind: "failed", error: outcome.error },
      });
    });
    return () => {
      current = false;
    };
  }, [held, revision]);

  return held && answer?.revision === revision ? answer.read : READING;
}
