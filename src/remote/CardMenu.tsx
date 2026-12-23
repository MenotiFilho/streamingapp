import { useRef } from "react";
import { flushSync } from "react-dom";

import { CARD_MENU, cardMenuAction, type CardMenuChoice } from "../core/cardMenu";
import { cardName } from "../core/library";
import { planCardLanding } from "../core/react/cardLanding";
import type { Session } from "../core/session";
import type { ContinueEntry } from "../core/wire";
import { BottomSheet } from "../kit/phone/BottomSheet";
import { PhoneListRow } from "../kit/phone/PhoneListRow";
import type { IconName } from "../kit/icons";

const ICONS: Record<CardMenuChoice, IconName> = {
  remove: "trash",
  watched: "check",
  details: "info",
};

/** The sheet a long press on a Continue watching card opens (#457). */
export function CardMenu({
  entry,
  card,
  session,
  pop,
  openDetails,
}: {
  entry: ContinueEntry;
  /** The card it was opened on, which focus is placed beside. */
  card: HTMLElement;
  session: Session;
  pop: () => void;
  openDetails: () => void;
}) {
  const busy = useRef(false);

  const choose = async (choice: CardMenuChoice) => {
    if (choice === "details") {
      pop();
      openDetails();
      return;
    }
    if (busy.current) {
      return;
    }
    busy.current = true;
    const landing = planCardLanding(card);
    const response = await session.take(cardMenuAction(choice, entry.title));
    // Put away meanwhile: the sheet is no longer this person's place.
    if (!card.ownerDocument.querySelector('[data-testid="card-menu"]')) {
      return;
    }
    // The screen beneath is inert until the sheet is gone.
    flushSync(pop);
    if (response) {
      landing()?.focus();
    }
  };

  return (
    <BottomSheet open title={cardName(entry)} onClose={pop} testId="card-menu">
      <div className="mq-remote-sheet">
        {CARD_MENU.map((item) => (
          <PhoneListRow
            key={item.id}
            kind="action"
            icon={ICONS[item.id]}
            label={item.label}
            onPress={() => void choose(item.id)}
          />
        ))}
      </div>
    </BottomSheet>
  );
}
