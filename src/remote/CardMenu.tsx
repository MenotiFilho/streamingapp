import { useRef } from "react";
import { flushSync } from "react-dom";

import {
  cardMenuAction,
  cardMenuOptions,
  type CardMenuChoice,
  type CardSubject,
} from "../core/cardMenu";
import { cardName } from "../core/library";
import { planCardLanding } from "../core/react/cardLanding";
import { useLibraryControl } from "../core/react/useLibrary";
import type { Session, SessionState } from "../core/session";
import { BottomSheet } from "../kit/phone/BottomSheet";
import { PhoneListRow } from "../kit/phone/PhoneListRow";
import type { IconName } from "../kit/icons";

const ICONS: Record<CardMenuChoice, IconName> = {
  remove: "trash",
  watched: "check",
  library: "bookmark",
  details: "info",
};

/** The sheet a long press on a card opens (#457, #553). */
export function CardMenu({
  subject,
  card,
  session,
  state,
  pop,
  openDetails,
  signIn,
}: {
  subject: CardSubject;
  /** The card it was opened on, which focus is placed beside. */
  card: HTMLElement;
  session: Session;
  state: SessionState;
  pop: () => void;
  openDetails: (() => void) | null;
  signIn: () => void;
}) {
  const busy = useRef(false);
  const { control, press } = useLibraryControl(session, state.snapshot, subject.title);

  // Put away meanwhile: the sheet is no longer this person's place.
  const open = () => card.ownerDocument.querySelector('[data-testid="card-menu"]') !== null;

  const choose = async (choice: CardMenuChoice) => {
    if (choice === "details") {
      pop();
      openDetails?.();
      return;
    }
    if (busy.current) {
      return;
    }
    busy.current = true;
    const landing = planCardLanding(card);
    if (choice === "library") {
      const done = await press(subject.stub, () => {
        flushSync(pop);
        signIn();
      });
      // A refusal leaves the sheet up, saying why.
      busy.current = false;
      if (done && !done.failure && open()) {
        flushSync(pop);
        landing()?.focus();
      }
      return;
    }
    const response = await session.take(cardMenuAction(choice, subject.title));
    if (!open()) {
      return;
    }
    // The screen beneath is inert until the sheet is gone.
    flushSync(pop);
    if (response) {
      landing()?.focus();
    }
  };

  const name = subject.kind === "continue" ? cardName(subject.entry) : subject.name;
  const options = cardMenuOptions(subject.kind, control.label).filter(
    (option) => option.id !== "details" || openDetails !== null,
  );

  return (
    <BottomSheet open title={name} onClose={pop} testId="card-menu">
      <div className="mq-remote-sheet">
        {options.map((item) => (
          <PhoneListRow
            key={item.id}
            kind="action"
            icon={ICONS[item.id]}
            label={item.label}
            pending={item.id === "library" && control.pending}
            onPress={() => void choose(item.id)}
          />
        ))}
        {control.line ? (
          <p role="alert" className="mq-remote-inline-error">
            {control.line}
          </p>
        ) : null}
      </div>
    </BottomSheet>
  );
}
