import { motion } from "motion/react";
import {
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";

import {
  isTypingTarget,
  keyIntent,
  REPEAT_AFTER_MS,
  REPEAT_EVERY_MS,
  REPEATABLE,
  type Intent,
} from "../../core/input";
import { markNavigation } from "../../core/inputModality";
import { marqueeUnitPx } from "../../core/marqueeLayout";
import {
  editField,
  FIRST_KEY,
  fromRemote,
  isConfirm,
  keyboardLift,
  keyboardRows,
  nextShift,
  padKey,
  padRepeats,
  samePlace,
  stepKey,
  type Key,
  type KeyboardPage,
  type Shift,
} from "../../core/onScreenKeyboard";
import { useReducedMotion } from "../../core/react/useReducedMotion";
import { Icon } from "../../kit/icons";
import { panelMotion, panelTransition } from "../../kit/panelMotion";
import { useDevice } from "../device";
import { readField, submitField, textEntry, writeField, type TextEntry } from "./field";
import { ScreenKeyboardContext, type ScreenKeyboard } from "./screenKeyboard";
import "./keyboard.css";

type Open = {
  field: TextEntry;
  page: KeyboardPage;
  shift: Shift;
  /** The key the pad is on. The focus itself stays in the field. */
  cursor: string;
  /** Opened by a TV remote's OK, whose arrows and OK then drive it. */
  byRemote: boolean;
};

/** The room left between the field and the keyboard, in units of the frame. */
const FIELD_GAP = 24;

/** A field that left the page, or was covered, is no longer being typed in. */
const gone = (field: TextEntry) =>
  !field.isConnected || field.disabled || field.closest("[inert]") !== null;

/**
 * The window's one on-screen keyboard (#440), mounted by the shell around every
 * screen. The pad's A on a text field opens it, and so does a TV remote's OK; the
 * field keeps the focus and the caret, so a real keyboard goes on typing into it.
 * A device with a keyboard of its own gets that one instead (#570).
 */
export function OnScreenKeyboard({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState<Open | null>(null);
  // The pad is polled between renders, so the keys are answered from a ref.
  const held = useRef<Open | null>(null);
  /** While Submit sends the field its Enter, which is not a remote's OK. */
  const sending = useRef(false);
  const id = useId();
  const { systemKeyboard } = useDevice();

  const keyboard = useMemo(() => {
    const show = (next: Open | null) => {
      held.current = next;
      setOpen(next);
    };
    const close = () => show(null);

    const begin = (byRemote: boolean): boolean => {
      const field = textEntry(document.activeElement);
      if (field && systemKeyboard) {
        systemKeyboard();
      } else if (field) {
        show({ field, page: "letters", shift: "off", cursor: FIRST_KEY, byRemote });
      }
      return field !== null;
    };

    /** A key pressed under the cursor or by the mouse takes the cursor; a pad's button does not. */
    const press = (key: Key, cursor = key.id) => {
      const now = held.current;
      if (!now) {
        return;
      }
      const at = { ...now, cursor };
      switch (key.press.kind) {
        case "shift":
          show({ ...at, shift: nextShift(at.shift) });
          return;
        case "page":
          show({
            ...at,
            page: key.press.page,
            cursor: samePlace(
              keyboardRows(now.page, now.shift),
              cursor,
              keyboardRows(key.press.page, now.shift),
            ),
          });
          return;
        case "submit":
          close();
          sending.current = true;
          try {
            submitField(at.field);
          } finally {
            sending.current = false;
          }
          return;
        default:
          // A capital spends the shift that was for one letter.
          show(
            at.shift === "once" && key.press.kind === "type" && key.press.text !== key.id && key.id !== "space"
              ? { ...at, shift: "off" }
              : at,
          );
          if (textEntry(at.field)) {
            writeField(at.field, editField(readField(at.field), key.press, at.field.maxLength));
          }
      }
    };

    const controller: ScreenKeyboard = {
      isOpen: () => held.current !== null,
      close,
      repeats: (intent: Intent) => {
        const now = held.current;
        return now ? padRepeats(intent, now.cursor) : REPEATABLE.has(intent);
      },
      take: (intent) => {
        const now = held.current;
        if (!now || gone(now.field)) {
          close();
          return intent === "activate" && begin(false);
        }
        const rows = keyboardRows(now.page, now.shift);
        if (intent === "up" || intent === "down" || intent === "left" || intent === "right") {
          show({ ...now, cursor: stepKey(rows, now.cursor, intent) });
        } else if (intent === "activate") {
          const key = rows.flat().find((each) => each.id === now.cursor);
          if (key) {
            press(key);
          }
        } else if (intent === "back") {
          close();
        } else {
          const key = padKey(rows, intent);
          if (key) {
            press(key, now.cursor);
          }
        }
        return true;
      },
    };
    return { ...controller, press, begin, byRemote: () => held.current?.byRemote ?? false };
  }, [systemKeyboard]);

  // A TV remote is a keyboard to the page: its OK is Enter. It opens the
  // keyboard on a field the arrows reached, and is taken before the field and
  // the focus engine hear it.
  useEffect(() => {
    // There the remote's OK never gets here, and an Enter is the keyboard's own.
    if (systemKeyboard) {
      return;
    }
    let remote = false;
    let first = 0;
    let last = 0;
    const onKeyDown = (event: KeyboardEvent) => {
      if (sending.current || event.isComposing) {
        return;
      }
      remote = fromRemote(remote, event.key, isTypingTarget(document.activeElement));
      const claim = () => {
        event.preventDefault();
        event.stopPropagation();
      };
      const now = performance.now();
      if (!keyboard.isOpen()) {
        if (remote && !event.repeat && isConfirm(event.key) && keyboard.begin(true)) {
          claim();
        }
        return;
      }
      if (!keyboard.byRemote()) {
        return;
      }
      if (!remote) {
        // It was a real keyboard after all: the key types as ever.
        keyboard.close();
        return;
      }
      const intent = isConfirm(event.key) ? "activate" : keyIntent(event.key, false);
      if (!intent) {
        return;
      }
      claim();
      if (!event.repeat) {
        first = now;
      } else if (
        !keyboard.repeats(intent) ||
        now - first < REPEAT_AFTER_MS ||
        now - last < REPEAT_EVERY_MS
      ) {
        return;
      }
      last = now;
      markNavigation();
      keyboard.take(intent);
    };
    const onPointer = () => {
      remote = false;
    };
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("pointerdown", onPointer, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("pointerdown", onPointer, true);
    };
  }, [keyboard, systemKeyboard]);

  const field = open?.field ?? null;
  const cursor = open?.cursor;

  useEffect(() => {
    if (!field) {
      return;
    }
    // The person moved on: by Tab, or by pressing something that is neither.
    const onFocusIn = (event: FocusEvent) => {
      if (event.target !== field) {
        keyboard.close();
      }
    };
    const onPointerDown = (event: Event) => {
      const target = event.target as Node;
      if (target !== field && !document.getElementById(id)?.contains(target)) {
        keyboard.close();
      }
    };
    const observer = new MutationObserver(() => {
      if (gone(field)) {
        keyboard.close();
      }
    });
    observer.observe(document.body, {
      subtree: true,
      childList: true,
      attributeFilter: ["inert", "disabled"],
    });
    document.addEventListener("focusin", onFocusIn);
    document.addEventListener("pointerdown", onPointerDown, true);
    field.setAttribute("aria-controls", id);
    return () => {
      observer.disconnect();
      document.removeEventListener("focusin", onFocusIn);
      document.removeEventListener("pointerdown", onPointerDown, true);
      field.removeAttribute("aria-controls");
      field.removeAttribute("aria-activedescendant");
    };
  }, [field, id, keyboard]);

  useEffect(() => {
    field?.setAttribute("aria-activedescendant", `${id}-${cursor}`);
  }, [field, cursor, id]);

  // The keyboard sits at the bottom: the screen rises as far as the field needs.
  useLayoutEffect(() => {
    const frame = field?.closest<HTMLElement>(".mq-frame");
    const board = document.getElementById(id);
    if (!field || !frame || !board) {
      return;
    }
    let lifted = 0;
    const lift = () => {
      const gap = FIELD_GAP * marqueeUnitPx(window.innerWidth, window.innerHeight);
      lifted = keyboardLift(
        field.getBoundingClientRect().bottom + lifted,
        window.innerHeight - board.offsetHeight,
        gap,
      );
      frame.style.translate = lifted > 0 ? `0 ${-lifted}px` : "";
    };
    lift();
    window.addEventListener("resize", lift);
    return () => {
      window.removeEventListener("resize", lift);
      frame.style.translate = "";
    };
  }, [field, id]);

  return (
    <ScreenKeyboardContext.Provider value={keyboard}>
      {children}
      {open ? <Board id={id} open={open} onPress={keyboard.press} /> : null}
    </ScreenKeyboardContext.Provider>
  );
}

/** The drawing. It never reads the field's text, so a password cannot show here. */
function Board({ id, open, onPress }: { id: string; open: Open; onPress: (key: Key) => void }) {
  const reducedMotion = useReducedMotion();
  const away = panelMotion("floating", reducedMotion);
  const rows = keyboardRows(open.page, open.shift);
  return (
    <motion.div
      id={id}
      className="mq-keyboard"
      role="group"
      aria-label="On-screen keyboard"
      initial={away.initial}
      animate={away.animate}
      transition={panelTransition(reducedMotion)}
      // A click on a key must leave the focus, and the caret, in the field.
      onMouseDown={(event) => event.preventDefault()}
    >
      {rows.map((row, index) => (
        <div key={index} className="mq-keyboard-row" data-key-row>
          {row.map((key) => (
            <button
              key={key.id}
              id={`${id}-${key.id}`}
              type="button"
              tabIndex={-1}
              className="mq-keyboard-key"
              style={{ "--key-units": key.width } as CSSProperties}
              aria-label={key.name}
              aria-pressed={key.press.kind === "shift" ? open.shift !== "off" : undefined}
              data-key={key.id}
              data-focused={key.id === open.cursor || undefined}
              onClick={() => onPress(key)}
            >
              {key.press.kind === "left" || key.press.kind === "right" ? (
                <Icon name="arrow-left" size="calc(var(--mq-u) * 26)" />
              ) : key.press.kind === "delete" ? (
                <Icon name="backspace" size="calc(var(--mq-u) * 28)" />
              ) : (
                key.label
              )}
              {key.button && !open.byRemote ? (
                <span className="mq-keyboard-button" aria-hidden="true">
                  {key.button}
                </span>
              ) : null}
            </button>
          ))}
        </div>
      ))}
    </motion.div>
  );
}
