import { useEffect, useRef, useState, type ReactNode } from "react";

import { CODE_INTRO, USE_PASSWORD, codeControl, codeHint } from "../../core/stremioCode";
import { useStremioCode } from "../../core/react/useStremioCode";
import { Button } from "../../kit/Button";
import { SignInCode } from "../../kit/SignInCode";
import { useBackCloses } from "../backTrap";
import { useShell } from "../context";
import { focusAndReveal, reveal } from "../reveal";
import { useFocusOnLeaving } from "../useSignInLanding";
import "./marqueeSignIn.css";

/**
 * The ways into the Stremio account (ADR-0059): the code first, the e-mail and
 * password form behind a second choice.
 */
export function MarqueeSignInChoice({
  checkSignedIn,
  onGone,
  children,
}: {
  /** Whether focus was here, told as the panel leaves. */
  onGone: (hadFocus: boolean) => void;
  checkSignedIn?: () => Promise<boolean>;
  /** The e-mail and password form. */
  children: ReactNode;
}) {
  const { snapshot, ask } = useShell();
  const code = useStremioCode({ ask, revision: snapshot?.revision ?? 0, checkSignedIn });
  const [password, setPassword] = useState(false);
  const root = useRef<HTMLDivElement | null>(null);
  const primary = useRef<HTMLButtonElement | null>(null);
  const form = useRef<HTMLDivElement | null>(null);
  const control = codeControl(code.state);

  useFocusOnLeaving(root, onGone);

  // The choice that opened the form is gone with it, so the form takes focus.
  useEffect(() => {
    if (password) {
      focusAndReveal(form.current?.querySelector("input"));
    }
  }, [password]);

  // The code is drawn above the button, which may carry it off the screen.
  useEffect(() => {
    if (primary.current && document.activeElement === primary.current) {
      reveal(primary.current);
    }
  }, [code.state.kind]);

  useBackCloses(password || code.state.kind !== "idle", root, () => {
    const inside = root.current?.contains(document.activeElement);
    if (password) {
      setPassword(false);
    } else {
      code.cancel();
    }
    if (inside) {
      focusAndReveal(primary.current);
    }
  });

  return (
    <div
      ref={root}
      className="mq-signin-choice"
      data-region="stremio-sign-in"
      data-kind="branch"
      data-label="Sign in to Stremio"
    >
      {code.state.kind === "idle" && !password ? (
        <p className="mq-signin-intro">{CODE_INTRO}</p>
      ) : null}
      <SignInCode
        state={code.state}
        secondsLeft={code.secondsLeft}
        hint={codeHint("window")}
      />
      <div
        className="mq-signin-choices"
        data-region="stremio-sign-in-choices"
        data-kind="row"
        data-label="Ways to sign in"
      >
        <Button
          ref={primary}
          kind={password ? "secondary" : "primary"}
          size="md"
          onClick={() => {
            setPassword(false);
            if (control.press === "cancel") {
              code.cancel();
            } else {
              void code.start();
            }
          }}
        >
          {control.label}
        </Button>
        {password ? null : (
          <Button
            kind="secondary"
            size="md"
            onClick={() => {
              code.cancel();
              setPassword(true);
            }}
          >
            {USE_PASSWORD}
          </Button>
        )}
      </div>
      {password ? (
        <div ref={form} className="mq-signin-password">
          {children}
        </div>
      ) : null}
    </div>
  );
}
