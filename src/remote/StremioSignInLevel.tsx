import { useCallback, useEffect, useRef } from "react";

import { answeredAccount } from "../core/accountLibrary";
import { useLibrary } from "../core/react/useLibrary";
import type { Session, SessionState } from "../core/session";
import { PhoneHeader } from "../kit/phone/PhoneHeader";
import { StremioSignIn } from "./StremioSignIn";
import { StremioSignInForm } from "./StremioSignInForm";

/** The sign-in over the page that needs it; it leaves once the account answers. */
export function StremioSignInLevel({
  session,
  state,
  pop,
}: {
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  const { store } = useLibrary(session, state.snapshot);
  const held = state.snapshot?.protection.stremioHeld ?? false;
  const expired = useRef(held).current;
  const left = useRef(false);

  const leave = useCallback(() => {
    if (left.current) {
      return;
    }
    left.current = true;
    pop();
  }, [pop]);

  useEffect(() => {
    if (held && !expired) {
      leave();
    }
  }, [held, expired, leave]);

  const signedIn = () => {
    void store.read();
    leave();
  };

  const checkSignedIn = async () => {
    const answered = answeredAccount(await store.read(true)) !== null;
    if (answered) {
      leave();
    }
    return answered;
  };

  return (
    <section
      className="mq-remote-screen"
      aria-label="Sign in to Stremio"
      data-testid="remote-stremio-sign-in"
    >
      <PhoneHeader title="Sign in to Stremio" onBack={leave} />
      <div className="mq-remote-gate">
        <StremioSignIn
          session={session}
          state={state}
          checkSignedIn={expired ? checkSignedIn : undefined}
        >
          <StremioSignInForm session={session} onSignedIn={signedIn} />
        </StremioSignIn>
      </div>
    </section>
  );
}
