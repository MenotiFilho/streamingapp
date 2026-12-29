/**
 * Who is watching, at hand scale (ADR-0063 §2). The PIN is pressed on keys of
 * the page's own: with no field there is nothing for a browser to show, keep or
 * fill. A choice that lands moves the open profile, which draws the Remote
 * afresh, so nothing here handles success.
 */

import { useEffect, useRef, useState } from "react";

import { explain, type ActionError } from "../core/errors";
import type { NewLevel } from "../core/navigation";
import { addDigit, eraseDigit } from "../core/pinEntry";
import { choiceRefusal, profileLabel } from "../core/profileGate";
import type { Session, SessionState } from "../core/session";
import { accountInitials } from "../core/stremioAccount";
import type { Profile } from "../core/wire";
import { Avatar } from "../kit/Avatar";
import { ignoreHeldPress } from "../kit/heldPress";
import { Icon } from "../kit/icons";
import { PhoneHeader } from "../kit/phone/PhoneHeader";
import { PhoneButton } from "../kit/phone/controls";
import { StremioSignIn } from "./StremioSignIn";
import { StremioSignInForm } from "./StremioSignInForm";
import { useBackHold } from "./backHold";
import type { RemotePayload } from "./levels";

/** A connection lost mid-check: nothing is known, and nothing is sent again. */
const dropped = (what: string) => `The connection dropped, so ${what}. Try again.`;

const KEYS = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

type Push = (level: NewLevel<RemotePayload>) => string;

export function profilesLevel(): NewLevel<RemotePayload> {
  return { name: "Who's watching?", kind: "overlay", payload: { kind: "profiles" } };
}

function pinLevel(profile: Profile): NewLevel<RemotePayload> {
  return { name: "PIN", kind: "overlay", payload: { kind: "profile-pin", profile: profile.id } };
}

function signInLevel(): NewLevel<RemotePayload> {
  return { name: "Sign in to Stremio", kind: "overlay", payload: { kind: "profile-sign-in" } };
}

/** `onClose` is a switch's way back; ahead of the app there is none. */
export function ProfileChooser({
  session,
  state,
  push,
  onClose,
}: {
  session: Session;
  state: SessionState;
  push: Push;
  onClose?: () => void;
}) {
  const profiles = state.snapshot?.profiles ?? [];
  const open = state.snapshot?.openProfile ?? null;
  const signInAgain = state.snapshot?.signInAgainToSwitch ?? false;
  const [checking, setChecking] = useState<string | null>(null);
  const [refused, setRefused] = useState<ActionError | null>(null);
  const [lost, setLost] = useState(false);
  /** Set before the next render, so two presses in one tick are one. */
  const busy = useRef(false);
  useBackHold(checking !== null);

  useEffect(() => {
    void session.ask({ type: "profiles_opened" });
  }, [session]);

  const choose = async (profile: Profile) => {
    if (busy.current) {
      return;
    }
    busy.current = true;
    setRefused(null);
    setLost(false);
    if (profile.id === open) {
      onClose?.();
      return;
    }
    if (profile.hasPin) {
      push(pinLevel(profile));
      return;
    }
    setChecking(profile.id);
    const outcome = await session.ask({ type: "choose_profile", profile: profile.id });
    const { error } = outcome;
    busy.current = false;
    setChecking(null);
    setLost(outcome.interrupted ?? false);
    if (error?.kind === "pin_needed") {
      push(pinLevel(profile));
    } else {
      setRefused(error);
    }
  };

  const words = lost ? dropped("the profile was not changed") : choiceRefusal(refused);
  const offerSignIn = signInAgain || refused?.kind === "sign_in_again_to_switch";

  return (
    <section className="mq-remote-screen" aria-label="Who's watching?">
      {onClose ? (
        <PhoneHeader title="Who's watching?" onBack={() => checking === null && onClose()} />
      ) : (
        <header className="mq-remote-large-head">
          <div className="mq-remote-large-head-titles">
            <h1 className="mq-remote-large-title">Who's watching?</h1>
          </div>
        </header>
      )}

      <div className="mq-remote-body">
        <div className="mq-remote-profiles" onKeyDown={ignoreHeldPress}>
          {profiles.map((profile) => (
            <button
              key={profile.id}
              type="button"
              className="mq-remote-profile mq-focus-control"
              data-focusable
              aria-current={profile.id === open || undefined}
              aria-busy={checking === profile.id || undefined}
              aria-label={
                profile.hasPin ? `${profileLabel(profile)}, needs a PIN` : profileLabel(profile)
              }
              onClick={() => void choose(profile)}
            >
              <span className="mq-remote-profile-face" aria-hidden="true">
                {checking === profile.id ? (
                  <span className="mq-wait" />
                ) : (
                  <Avatar
                    className="mq-avatar-fill"
                    src={profile.picture ?? null}
                    initials={accountInitials(profileLabel(profile))}
                  />
                )}
                {profile.hasPin ? (
                  <span className="mq-remote-profile-lock">
                    <Icon name="lock" weight="fill" size={16} />
                  </span>
                ) : null}
              </span>
              <span className="mq-remote-profile-name">
                <bdi>{profileLabel(profile)}</bdi>
              </span>
            </button>
          ))}
        </div>

        {checking !== null ? (
          <p className="mq-remote-profiles-note" role="status">
            Checking…
          </p>
        ) : words ? (
          <p className="mq-remote-inline-error" role="alert">
            {words}
          </p>
        ) : signInAgain ? (
          <p className="mq-remote-profiles-note">{explain({ kind: "sign_in_again_to_switch" })}</p>
        ) : null}

        {offerSignIn ? (
          <PhoneButton kind="secondary" onClick={() => push(signInLevel())}>
            Sign in again
          </PhoneButton>
        ) : null}
      </div>
    </section>
  );
}

export function ProfilePin({
  profileId,
  session,
  state,
  push,
  pop,
}: {
  profileId: string;
  session: Session;
  state: SessionState;
  push: Push;
  pop: () => void;
}) {
  const profile = state.snapshot?.profiles?.find((held) => held.id === profileId) ?? null;
  const [digits, setDigits] = useState("");
  const [refused, setRefused] = useState<ActionError | null>(null);
  const [checking, setChecking] = useState(false);
  const [lost, setLost] = useState(false);
  const trying = useRef(false);
  useBackHold(checking);

  const gone = profile === null;
  useEffect(() => {
    if (gone) {
      pop();
    }
  }, [gone, pop]);

  if (!profile) {
    return null;
  }

  const add = (digit: string) => {
    if (!trying.current) {
      setRefused(null);
      setLost(false);
      setDigits((held) => addDigit(held, digit));
    }
  };

  const submit = async () => {
    if (trying.current || digits === "") {
      return;
    }
    trying.current = true;
    setChecking(true);
    const outcome = await session.ask({
      type: "choose_profile",
      profile: profile.id,
      pin: digits,
    });
    trying.current = false;
    setChecking(false);
    setDigits("");
    setRefused(outcome.error);
    setLost(outcome.interrupted ?? false);
  };

  const digit = (value: string) => (
    <button
      key={value}
      type="button"
      className="mq-remote-pin-key mq-focus-control"
      data-focusable
      onClick={() => add(value)}
    >
      {value}
    </button>
  );

  const words = lost ? dropped("the PIN was not checked") : choiceRefusal(refused);

  return (
    <section className="mq-remote-screen" aria-label="PIN" data-testid="pin-entry">
      <PhoneHeader
        title={`PIN for ${profileLabel(profile)}`}
        onBack={() => trying.current || pop()}
      />

      <div className="mq-remote-pin" onKeyDown={ignoreHeldPress}>
        {/* The count is said, never a digit. */}
        <div className="mq-remote-pin-dots" role="status">
          <span className="mq-remote-visually-hidden">
            {`${digits.length} ${digits.length === 1 ? "digit" : "digits"} entered`}
          </span>
          {Array.from({ length: Math.max(4, digits.length) }, (_, index) => (
            <span
              key={index}
              className="mq-remote-pin-dot"
              data-filled={index < digits.length}
              aria-hidden="true"
            />
          ))}
        </div>

        <div className="mq-remote-pin-said">
          {checking ? (
            <p className="mq-remote-profiles-note" role="status">
              Checking…
            </p>
          ) : words ? (
            <p className="mq-remote-inline-error" role="alert">
              {words}
            </p>
          ) : null}
        </div>

        <div className="mq-remote-pin-pad">
          {KEYS.map(digit)}
          <button
            type="button"
            className="mq-remote-pin-key mq-focus-control"
            data-focusable
            data-kind="small"
            aria-label="Erase"
            onClick={() => trying.current || setDigits(eraseDigit)}
          >
            <Icon name="backspace" size={24} />
          </button>
          {digit("0")}
          <button
            type="button"
            className="mq-remote-pin-key mq-focus-control"
            data-focusable
            data-kind="primary"
            aria-busy={checking || undefined}
            onClick={() => void submit()}
          >
            Unlock
          </button>
        </div>

        {refused?.kind === "sign_in_again_to_switch" ? (
          <PhoneButton kind="secondary" onClick={() => push(signInLevel())}>
            Sign in again
          </PhoneButton>
        ) : null}
      </div>
    </section>
  );
}

/** Signing in again for a key to switch with; it leaves once the Host holds one. */
export function ProfileSignIn({
  session,
  state,
  pop,
}: {
  session: Session;
  state: SessionState;
  pop: () => void;
}) {
  // With nobody open the Library is not read, so the Snapshot is what answers.
  const needed = state.snapshot?.signInAgainToSwitch ?? false;
  const stillNeeded = useRef(needed);
  stillNeeded.current = needed;
  const asked = useRef(needed);
  const left = useRef(false);
  const leave = () => {
    if (!left.current) {
      left.current = true;
      pop();
    }
  };

  useEffect(() => {
    if (asked.current && !needed) {
      leave();
    }
    asked.current ||= needed;
  });

  return (
    <section
      className="mq-remote-screen"
      aria-label="Sign in to Stremio"
      data-testid="remote-profile-sign-in"
    >
      <PhoneHeader title="Sign in to Stremio" onBack={leave} />
      <div className="mq-remote-gate">
        <StremioSignIn
          session={session}
          state={state}
          checkSignedIn={async () => !stillNeeded.current}
        >
          <StremioSignInForm session={session} onSignedIn={leave} />
        </StremioSignIn>
      </div>
    </section>
  );
}
