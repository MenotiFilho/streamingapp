import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { Button } from "../../kit/Button";
import { ignoreHeldPress } from "../../kit/heldPress";
import { useBackCloses } from "../backTrap";
import { focusAndReveal } from "../reveal";
import "./profiles.css";

/** Stremio's PINs are four digits in its own apps; a longer one still fits. */
const LONGEST = 12;

const KEYS = [
  ["1", "2", "3"],
  ["4", "5", "6"],
  ["7", "8", "9"],
];

export type MarqueePinEntryProps = {
  /** Whose PIN it is. */
  title: string;
  /** Try it once. Answers why it was refused, or null where there is nothing to say. */
  check: (pin: string) => Promise<string | null>;
  onCancel: () => void;
  /** What the PIN is asked for. */
  note?: string;
  /** Go on without it, where that is offered. */
  skip?: { label: string; onSkip: () => void };
};

/**
 * A PIN keypad for a remote, a pad, a keyboard and a mouse. The digits are only
 * ever drawn as dots. It asks its frame for Back, which is held while a try runs.
 */
export function MarqueePinEntry({ title, check, onCancel, note, skip }: MarqueePinEntryProps) {
  const root = useRef<HTMLDivElement | null>(null);
  const first = useRef<HTMLButtonElement | null>(null);
  const unlock = useRef<HTMLButtonElement | null>(null);
  const [digits, setDigits] = useState("");
  const [refusal, setRefusal] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  /** Set before the next render, so two presses in one tick are one try. */
  const trying = useRef(false);

  useLayoutEffect(() => {
    focusAndReveal(first.current);
  }, []);

  useBackCloses(true, root, () => {
    if (!trying.current) {
      onCancel();
    }
  });

  const add = (digit: string) => {
    if (!trying.current) {
      setRefusal(null);
      setDigits((held) => (held.length < LONGEST ? held + digit : held));
    }
  };

  const erase = () => {
    if (!trying.current) {
      setDigits((held) => held.slice(0, -1));
    }
  };

  const submit = async () => {
    if (trying.current || digits === "") {
      return;
    }
    trying.current = true;
    setChecking(true);
    const words = await check(digits);
    trying.current = false;
    setChecking(false);
    setDigits("");
    setRefusal(words);
    focusAndReveal(first.current);
  };

  const typed = useRef({ add, erase, empty: digits === "" });
  typed.current = { add, erase, empty: digits === "" };

  // Ahead of the focus engine, to which Backspace is Back.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const chord = event.ctrlKey || event.altKey || event.metaKey;
      if (chord || root.current?.closest("[inert]")) {
        return;
      }
      if (/^[0-9]$/.test(event.key)) {
        event.preventDefault();
        // A held key types its digit once.
        if (event.repeat) {
          return;
        }
        typed.current.add(event.key);
        // So that OK or Enter sends what was typed rather than another digit.
        focusAndReveal(unlock.current);
      } else if (event.key === "Backspace" && !typed.current.empty) {
        event.preventDefault();
        typed.current.erase();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, []);

  const digit = (value: string) => (
    <button
      key={value}
      ref={value === "1" ? first : undefined}
      type="button"
      className="mq-pin-key"
      data-focusable
      onClick={() => add(value)}
    >
      {value}
    </button>
  );

  return (
    <div
      ref={root}
      className="mq-pin"
      data-testid="pin-entry"
      data-region="pin-entry"
      data-kind="branch"
      data-label="PIN"
      onKeyDown={ignoreHeldPress}
    >
      <h1 className="mq-profiles-title">{title}</h1>
      {note ? <p className="mq-profiles-note">{note}</p> : null}

      <div className="mq-pin-dots" role="status" aria-label={`${digits.length} digits entered`}>
        {Array.from({ length: Math.max(4, digits.length) }, (_, index) => (
          <span key={index} className="mq-pin-dot" data-filled={index < digits.length} />
        ))}
      </div>

      <div className="mq-pin-said">
        {checking ? (
          <p className="mq-profiles-note" role="status">
            Checking…
          </p>
        ) : refusal ? (
          <p className="mq-inline-refusal" role="alert">
            {refusal}
          </p>
        ) : null}
      </div>

      <div className="mq-pin-pad">
        {KEYS.map((row) => (
          <div
            key={row[0]}
            className="mq-pin-row"
            data-region={`pin-row:${row[0]}`}
            data-kind="row"
            data-label="Digits"
          >
            {row.map(digit)}
          </div>
        ))}
        <div className="mq-pin-row" data-region="pin-row:0" data-kind="row" data-label="Digits">
          <button
            type="button"
            className="mq-pin-key mq-pin-key-small"
            data-focusable
            onClick={erase}
          >
            Erase
          </button>
          {digit("0")}
          <button
            ref={unlock}
            type="button"
            className="mq-pin-key mq-pin-key-small mq-pin-key-primary"
            data-focusable
            aria-busy={checking || undefined}
            onClick={() => void submit()}
          >
            Unlock
          </button>
        </div>
      </div>

      <div className="mq-pin-ways" data-region="pin-ways" data-kind="row" data-label="Other ways">
        <Button
          kind="ghost"
          size="md"
          icon="arrow-left"
          onClick={() => trying.current || onCancel()}
        >
          Back
        </Button>
        {skip ? (
          <Button kind="secondary" size="md" onClick={() => trying.current || skip.onSkip()}>
            {skip.label}
          </Button>
        ) : null}
      </div>
    </div>
  );
}
