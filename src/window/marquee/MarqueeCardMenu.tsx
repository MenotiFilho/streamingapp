import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from "react";
import { flushSync } from "react-dom";

import { CARD_MENU, cardKey, cardMenuAction, type CardMenuChoice } from "../../core/cardMenu";
import { planCardLanding } from "../../core/react/cardLanding";
import type { ContinueEntry } from "../../core/wire";
import { DropdownMenu } from "../../kit/DropdownMenu";
import { useShell } from "../context";
import { focusAndReveal, scriptFocusOptions } from "../reveal";
import { useContinueOpener } from "./MarqueeRowGrid";
import "./cardMenu.css";

const CARD_MENU_LEVEL = "card-menu";

/**
 * What a Continue watching card takes beside its press (#457): the right click,
 * which the pad's Start and the keyboard's menu keys also arrive as.
 */
export function useCardMenu() {
  const { push } = useShell();
  return useCallback(
    (entry: ContinueEntry) => ({
      "data-card-key": cardKey(entry.title),
      onContextMenu: (event: MouseEvent<HTMLElement>) => {
        event.preventDefault();
        const card = event.currentTarget;
        // Back from the menu returns to the card it was opened on.
        card.focus(scriptFocusOptions());
        push({
          id: CARD_MENU_LEVEL,
          name: `Menu of ${entry.title.name}`,
          kind: "popover",
          payload: {
            render: () => <MarqueeCardMenu entry={entry} card={card} />,
            // The screen beneath has no say in the menu's arrows.
            onIntent: () => false,
          },
        });
      },
    }),
    [push],
  );
}

/** The menu itself, over the card it was opened on. */
function MarqueeCardMenu({ entry, card }: { entry: ContinueEntry; card: HTMLElement }) {
  const { pop, take } = useShell();
  const openEntry = useContinueOpener();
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

  const choose = async (choice: CardMenuChoice) => {
    if (choice === "details") {
      flushSync(pop);
      openEntry(entry);
      return;
    }
    if (busy.current) {
      return;
    }
    busy.current = true;
    const landing = planCardLanding(card);
    const response = await take(cardMenuAction(choice, entry.title));
    if (!open.current) {
      return;
    }
    // The screen beneath is inert until the menu is gone.
    flushSync(pop);
    if (response) {
      focusAndReveal(landing());
    }
  };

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
          label={entry.title.name}
          options={CARD_MENU}
          onSelect={(id) => void choose(id as CardMenuChoice)}
        />
      </div>
    </div>
  );
}
