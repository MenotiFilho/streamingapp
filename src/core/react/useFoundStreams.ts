/**
 * One `find_streams` question, from the ask to its whole answer: the groups to
 * show as the Addons answer, and who is still waited for (ADR-0050). Every
 * Streams list reads it; how the groups are ordered is `core/streamsArriving`.
 */

import { useEffect, useRef, useState } from "react";

import { answeredStreams, type ActionOutcome } from "../answers";
import type { ActionError } from "../errors";
import type { Session } from "../session";
import { arrivedGroups, settledGroups } from "../streamsArriving";
import type { Action, AddonStreams } from "../wire";

type Found = {
  /** Which question this is; another one starts from nothing. */
  key: string;
  groups: AddonStreams[];
  waiting: string[];
  done: boolean;
  failure: ActionError | null;
};

const asking = (key: string): Found => ({
  key,
  groups: [],
  waiting: [],
  done: false,
  failure: null,
});

export function useFoundStreams(
  ask: (action: Action) => Promise<ActionOutcome>,
  onStreams: Session["onStreams"],
  type: string | null,
  id: string | null,
  /** Changed to ask the same Video again from nothing. */
  attempt = 0,
) {
  const key = JSON.stringify([type, id, attempt]);
  const [held, setHeld] = useState(() => asking(key));
  const found = held.key === key ? held : asking(key);
  // Read at the ask: a new function is not a new question.
  const follow = useRef(onStreams);
  follow.current = onStreams;

  useEffect(() => {
    if (!type || !id) {
      setHeld({ ...asking(key), done: true });
      return;
    }
    let live = true;
    setHeld(asking(key));
    // Followed before the ask, so nothing told is missed.
    const stop = follow.current((soFar) => {
      if (soFar.video.type !== type || soFar.video.id !== id) {
        return;
      }
      setHeld((now) =>
        now.key === key && !now.done
          ? { ...now, groups: arrivedGroups(now.groups, soFar.groups), waiting: soFar.waiting }
          : now,
      );
    });
    void ask({ type: "find_streams", video: { type, id } }).then(({ response, error }) => {
      if (!live) {
        return;
      }
      stop();
      setHeld((now) => {
        const done = { ...asking(key), done: true };
        if (!error) {
          return { ...done, groups: settledGroups(now.groups, answeredStreams(response)) };
        }
        if (now.groups.length === 0) {
          return { ...done, failure: error };
        }
        // What already arrived stays; the rest did not answer.
        const missed = now.waiting.map((addon) => ({ addon, streams: [], failure: error }));
        return { ...done, groups: settledGroups(now.groups, missed) };
      });
    });
    return () => {
      live = false;
      stop();
    };
  }, [ask, type, id, key]);

  return {
    /** What to show; null while there is nothing to show yet. */
    groups: found.failure || (!found.done && found.groups.length === 0) ? null : found.groups,
    waiting: found.waiting,
    failure: found.failure,
    /** Change the groups of this question, such as by a retry of one Addon. */
    update: (change: (groups: AddonStreams[]) => AddonStreams[]) =>
      setHeld((now) => (now.key === key ? { ...now, groups: change(now.groups) } : now)),
  };
}
