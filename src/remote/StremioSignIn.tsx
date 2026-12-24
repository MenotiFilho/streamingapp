import { useState, type ReactNode } from "react";

import { useStremioCode } from "../core/react/useStremioCode";
import type { Session, SessionState } from "../core/session";
import { CODE_INTRO, OPEN_STREMIO, USE_PASSWORD, codeControl, codeHint } from "../core/stremioCode";
import { SignInCode } from "../kit/SignInCode";
import { PhoneButton } from "../kit/phone/controls";

/**
 * The ways into the Stremio account (ADR-0059): the code first, the e-mail and
 * password form behind a second choice.
 */
export function StremioSignIn({
  session,
  state,
  checkSignedIn,
  children,
}: {
  session: Session;
  state: SessionState;
  checkSignedIn?: () => Promise<boolean>;
  /** The e-mail and password form. */
  children: ReactNode;
}) {
  const code = useStremioCode({
    ask: session.ask,
    revision: state.snapshot?.revision ?? 0,
    checkSignedIn,
  });
  const [password, setPassword] = useState(false);
  const control = codeControl(code.state);
  const link = code.state.kind === "waiting" ? code.state.link : null;

  return (
    <div className="mq-remote-signin">
      {code.state.kind === "idle" && !password ? (
        <p className="mq-remote-gate-body">{CODE_INTRO}</p>
      ) : null}
      <SignInCode
        state={code.state}
        secondsLeft={code.secondsLeft}
        hint={codeHint("remote")}
      />
      {link === null ? null : (
        // The phone is where the code is approved.
        <a
          className="mq-ph mq-ph-button mq-focus-control"
          data-focusable
          data-kind="primary"
          href={link}
          target="_blank"
          rel="noopener noreferrer"
        >
          <span>{OPEN_STREMIO}</span>
        </a>
      )}
      <PhoneButton
        kind={password || link !== null ? "secondary" : "primary"}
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
      </PhoneButton>
      {password ? (
        children
      ) : (
        <PhoneButton
          kind="secondary"
          onClick={() => {
            code.cancel();
            setPassword(true);
          }}
        >
          {USE_PASSWORD}
        </PhoneButton>
      )}
    </div>
  );
}
