import { useCallback, useEffect, useRef } from "react";

import { answeredAccount } from "../../core/accountLibrary";
import { useLibrary } from "../../core/react/useLibrary";
import { IconButton } from "../../kit/IconButton";
import { useShell } from "../context";
import { focusAndReveal } from "../reveal";
import { MarqueeSignInChoice } from "./MarqueeSignInChoice";
import { MarqueeStremioSignIn } from "./MarqueeStremioSignIn";
import "./marqueeSignIn.css";

/** Offer the sign-in over the page that needs it, so that Back returns there. */
export function useSignInLevel() {
  const { push } = useShell();
  return useCallback(() => {
    push({
      name: "Sign in to Stremio",
      kind: "overlay",
      payload: { render: () => <MarqueeSignInLevel /> },
    });
  }, [push]);
}

/** It leaves by itself once the account answers, signed out or expired before. */
function MarqueeSignInLevel() {
  const { snapshot, session, pop } = useShell();
  const { store } = useLibrary(session, snapshot);
  const held = snapshot?.protection.stremioHeld ?? false;
  const expired = useRef(held).current;
  const left = useRef(false);

  const leave = useCallback(() => {
    if (left.current) {
      return;
    }
    left.current = true;
    pop();
  }, [pop]);

  // Arriving lands on the way in, not on Back.
  const root = useRef<HTMLElement>(null);
  useEffect(() => {
    focusAndReveal(
      root.current?.querySelector<HTMLElement>('[data-region="stremio-sign-in-choices"] button'),
    );
  }, []);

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
      ref={root}
      className="mq-signin-level"
      data-testid="stremio-sign-in-level"
      data-region="stremio-sign-in-level"
      data-kind="branch"
      data-label="Sign in to Stremio"
      aria-label="Sign in to Stremio"
    >
      <IconButton icon="arrow-left" label="Back" kind="glass" size="sm" onClick={leave} />
      <h1 className="mq-signin-level-title">Sign in to Stremio</h1>
      <MarqueeSignInChoice
        onGone={() => {}}
        checkSignedIn={expired ? checkSignedIn : undefined}
      >
        <MarqueeStremioSignIn onSignedIn={signedIn} />
      </MarqueeSignInChoice>
    </section>
  );
}
