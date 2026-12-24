import { useEffect, useState } from "react";

import { bufferAfter, bufferRequest, heldPreferences, type StreamBuffer } from "../controls";
import type { ActionError } from "../errors";
import type { Snapshot } from "../wire";
import type { Ask } from "./useLanguageList";

/**
 * The Stream buffer pair as a screen edits it: the Host's, or the one a press
 * has made and the Host has not yet answered, so a second press composes from
 * the first instead of reverting it (ADR-0026). A refusal or a lost
 * connection puts the Host's pair back.
 */
export function useStreamBuffer(snapshot: Snapshot | null, ask: Ask) {
  const published = heldPreferences(snapshot).streamBuffer;
  const [buffer, setBuffer] = useState(published);
  const [error, setError] = useState<ActionError | null>(null);

  useEffect(() => {
    setBuffer(published);
  }, [published.seconds, published.megabytes]);

  const pick = async (change: Partial<StreamBuffer>) => {
    setError(null);
    const next = bufferAfter(buffer, change);
    setBuffer(next);
    const outcome = await ask(bufferRequest(next));
    if (outcome.error) {
      setError(outcome.error);
    }
    if (outcome.error || outcome.interrupted) {
      setBuffer(published);
    }
  };

  return { buffer, error, pick };
}
