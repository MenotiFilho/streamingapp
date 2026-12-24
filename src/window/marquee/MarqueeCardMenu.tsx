import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from "react";
import { flushSync } from "react-dom";

import {
  cardKey,
  cardMenuAction,
  cardMenuOptions,
  continueSubject,
  librarySubject,
  type CardMenuChoice,
  type CardSubject,
} from "../../core/cardMenu";
import { planCardLanding } from "../../core/react/cardLanding";
import { useLibraryControl } from "../../core/react/useLibrary";
import type { ContinueEntry, LibraryEntry } from "../../core/wire";
import { DropdownMenu } from "../../kit/DropdownMenu";
import { useShell } from "../context";
import { focusAndReveal, scriptFocusOptions } from "../reveal";
import { useContinueOpener } from "./MarqueeRowGrid";
import { useSignInLevel } from "./MarqueeSignInLevel";
import "./cardMenu.css";

const CARD_MENU_LEVEL = "card-menu";

/** What a card takes beside its press to open its menu. */
function useMenuCard() {
  const { push } = useShell();
  return useCallback(
    (subject: CardSubject, details: (() => void) | null) => ({
      "data-card-key": cardKey(subject.title),
      onContextMenu: (event: MouseEvent<HTMLElement>) => {
        event.preventDefault();
        const card = event.currentTarget;
        // Back from the menu returns to the card it was opened on.
        card.focus(scriptFocusOptions());
        push({
          id: CARD_MENU_LEVEL,
          name: `Menu of ${subject.name}`,
          kind: "popover",
          payload: {
            render: () => <MarqueeCardMenu subject={subject} card={card} details={details} />,
            // The screen beneath has no say in the menu's arrows.
            onIntent: () => false,
          },
        });
      },
    }),
    [push],
  );
}

/**
 * What a Continue watching card takes beside its press (#457): the right click,
 * which the pad's Start and the keyboard's menu keys also arrive as.
 */
export function useCardMenu() {
  const menu = useMenuCard();
  const openEntry = useContinueOpener();
  return useCallback(
    (entry: ContinueEntry) => menu(continueSubject(entry), () => openEntry(entry)),
    [menu, openEntry],
  );
}

/** The same for a card of the Library room; `details` is null where no Addon opens it. */
export function useLibraryCardMenu() {
  const menu = useMenuCard();
  return useCallback(
    (entry: LibraryEntry, details: (() => void) | null) => menu(librarySubject(entry), details),
    [menu],
  );
}

/** The menu itself, over the card it was opened on. */
function MarqueeCardMenu({
  subject,
  card,
  details,
}: {
  subject: CardSubject;
  card: HTMLElement;
  details: (() => void) | null;
}) {
  const { snapshot, session, pop, take } = useShell();
  const signIn = useSignInLevel();
  const { control, press } = useLibraryControl(session, snapshot, subject.title);
  const open = useRef(true);
  const busy = useRef(false);
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState<{ left: number; top: number }>({ left: 0, top: 0 });

  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);

  useLayoutEffect(() => {
    const on = card.getBoundingClientRect();
    const own = box.current?.getBoundingClientRect();
    const inside = (from: number, size: number, room: number) =>
      Math.max(0, Math.min(from, room - size));
    setAt({
      left: inside(on.left + on.width / 8, own?.width ?? 0, window.innerWidth),
      top: inside(on.top + on.height / 4, own?.height ?? 0, window.innerHeight),
    });
  }, [card]);

  /** Close the menu, and put focus where the card was or its neighbour is. */
  const leave = (landing: () => HTMLElement | null) => {
    if (!open.current) {
      return;
    }
    // The screen beneath is inert until the menu is gone.
    flushSync(pop);
    focusAndReveal(landing());
  };

  const choose = async (choice: CardMenuChoice) => {
    if (choice === "details") {
      flushSync(pop);
      details?.();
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
      // A refusal leaves the menu up, saying why.
      busy.current = false;
      if (done && !done.failure) {
        leave(landing);
      }
      return;
    }
    const response = await take(cardMenuAction(choice, subject.title));
    if (!open.current) {
      return;
    }
    flushSync(pop);
    if (response) {
      focusAndReveal(landing());
    }
  };

  const options = cardMenuOptions(subject.kind, control.label)
    .filter((option) => option.id !== "details" || details !== null)
    .map((option) => (option.id === "library" ? { ...option, pending: control.pending } : option));

  return (
    <div
      className="mq-card-menu"
      onContextMenu={(event) => event.preventDefault()}
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          pop();
        }
      }}
    >
      <div ref={box} className="mq-card-menu-box" style={at}>
        <DropdownMenu
          actions
          autoFocus
          label={subject.name}
          options={options}
          onSelect={(id) => void choose(id as CardMenuChoice)}
        />
        {control.line ? (
          <p className="mq-card-menu-line" role="alert">
            {control.line}
          </p>
        ) : null}
      </div>
    </div>
  );
}
