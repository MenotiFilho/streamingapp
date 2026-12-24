import { useEffect, useRef, useState } from "react";

import { moreLikeThisQuestion } from "../moreLikeThis";
import type { Session } from "../session";
import type { MetaPreview, Snapshot, Title } from "../wire";

/**
 * A Title page's *More like this*: the cards and the Addon that opens them, or
 * `null` while there is no row. It asks after the page is drawn, and again only
 * when the question changes, so a revision of the Title does not.
 */
export function useMoreLikeThis(
  title: Title,
  snapshot: Snapshot | null,
  session: Pick<Session, "moreLikeThis">,
): { addon: string; cards: MetaPreview[] } | null {
  const store = session.moreLikeThis;
  const question = moreLikeThisQuestion(title, snapshot);
  const key = question?.key ?? null;
  const asked = useRef(question);
  asked.current = question;
  // The page holds its own answer, so the Session forgetting one under it
  // takes no row away.
  const [answer, setAnswer] = useState<{ key: string; cards: MetaPreview[] } | null>(null);

  useEffect(() => {
    const current = asked.current;
    if (!current) {
      return;
    }
    let left = false;
    void store.read(current).then((cards) => {
      if (!left) {
        setAnswer({ key: current.key, cards });
      }
    });
    return () => {
      left = true;
    };
  }, [key, store]);

  if (!question) {
    return null;
  }
  const cards = answer?.key === question.key ? answer.cards : store.held(question);
  return cards?.length ? { addon: question.addon, cards } : null;
}
