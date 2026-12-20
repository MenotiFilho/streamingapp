import { useEffect, useRef, useState, type FormEvent } from "react";

import tmdbLogo from "../../assets/tmdb-logo.svg";
import { explain, type ActionError } from "../../core/errors";
import { TMDB_NOTICE } from "../../core/settingsRegister";
import {
  TMDB_GATE_EMPTY,
  TMDB_GATE_SAVE,
  TMDB_GATE_SAVING,
  TMDB_GATE_TITLE,
  TMDB_GATE_WHERE,
  TMDB_GATE_WHY,
  TMDB_KEY_FIELD_LABEL,
  TMDB_KEY_FIELD_PLACEHOLDER,
  TMDB_KEY_SETTINGS_URL,
  tmdbKeyRequest,
} from "../../core/tmdbGate";
import { BrandMark } from "../../kit/BrandMark";
import { Button } from "../../kit/Button";
import { TextField } from "../../kit/TextField";
import { useShell } from "../context";
import { focusAndReveal } from "../reveal";
import { toggleFullscreen, useFullscreen } from "../useFullscreen";
import { useSpatialFocus } from "../useSpatialFocus";
import { WindowChrome } from "../WindowChrome";

/**
 * The start-up TMDB key gate for the window (ADR-0020's amendment, 2026-12-20).
 *
 * Shown ahead of the destinations once the first Snapshot reports no held key.
 * Focus lands on the input, Back / Escape / gamepad B do nothing, and the
 * window chrome stays live for fullscreen and close.
 */
export function MarqueeKeyGate() {
  const { ask } = useShell();
  const rootRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<ActionError | null>(null);
  const [emptyError, setEmptyError] = useState<string | null>(null);
  const { supported: fullscreenSupported } = useFullscreen();

  useEffect(() => {
    if (!fullscreenSupported) {
      return;
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "F11" || event.repeat) {
        return;
      }
      event.preventDefault();
      void toggleFullscreen();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [fullscreenSupported]);

  useSpatialFocus({
    root: () => rootRef.current,
    levelKey: "tmdb-key-gate",
    onBack: () => {},
  });

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (saving) {
      return;
    }
    const action = tmdbKeyRequest(draft);
    if (!action) {
      setError(null);
      setEmptyError(TMDB_GATE_EMPTY);
      focusAndReveal(inputRef.current);
      return;
    }
    setEmptyError(null);
    setError(null);
    setSaving(true);
    const outcome = await ask(action);
    setSaving(false);
    if (outcome.error) {
      setError(outcome.error);
      focusAndReveal(inputRef.current);
      return;
    }
    setDraft("");
  };

  const fieldError = emptyError ?? (error ? explain(error) : null);

  return (
    <div
      ref={rootRef}
      className="mq-frame mq-key-gate-frame"
      data-testid="tmdb-key-gate"
      data-region="tmdb-gate"
      data-kind="branch"
      data-label="TMDB key"
    >
      <main className="mq-key-gate">
        <div
          className="mq-key-gate-panel"
          data-region="tmdb-gate-panel"
          data-kind="branch"
          data-label="TMDB key"
        >
          <div className="mq-key-gate-head">
            <BrandMark />
            <h1 className="mq-key-gate-title">{TMDB_GATE_TITLE}</h1>
            <p className="mq-key-gate-why">{TMDB_GATE_WHY}</p>
          </div>

          <form
            className="mq-key-gate-form"
            onSubmit={(event) => void submit(event)}
            noValidate
          >
            <TextField
              ref={inputRef}
              id="gate-tmdb-key"
              label={TMDB_KEY_FIELD_LABEL}
              placeholder={TMDB_KEY_FIELD_PLACEHOLDER}
              masked
              autoFocus
              readOnly={saving}
              value={draft}
              onChange={(next) => {
                setDraft(next);
                if (emptyError) {
                  setEmptyError(null);
                }
              }}
              error={fieldError}
            />

            <Button
              type="submit"
              kind="primary"
              size="lg"
              disabled={saving}
              aria-busy={saving || undefined}
              className="mq-key-gate-submit"
            >
              {saving ? TMDB_GATE_SAVING : TMDB_GATE_SAVE}
            </Button>
          </form>

          <p className="mq-key-gate-where">
            {TMDB_GATE_WHERE}{" "}
            <span className="mq-key-gate-url">{TMDB_KEY_SETTINGS_URL}</span>
          </p>

          <footer className="mq-key-gate-attribution">
            <img
              src={tmdbLogo}
              alt="The Movie Database (TMDB)"
              className="mq-key-gate-tmdb-logo"
            />
            <p className="mq-key-gate-notice">{TMDB_NOTICE}</p>
          </footer>
        </div>
      </main>

      <WindowChrome />
    </div>
  );
}
