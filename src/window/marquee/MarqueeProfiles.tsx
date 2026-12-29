import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { explain, type ActionError } from "../../core/errors";
import { choiceRefusal, entryIndex, profileLabel } from "../../core/profileGate";
import { accountInitials } from "../../core/stremioAccount";
import type { Profile } from "../../core/wire";
import { Button } from "../../kit/Button";
import { ignoreHeldPress } from "../../kit/heldPress";
import { IconButton } from "../../kit/IconButton";
import { Avatar } from "../../kit/Avatar";
import { Icon } from "../../kit/icons";
import { BackTrapContext, useBackCloses, type BackTrap } from "../backTrap";
import { useImportNotice } from "../importNotice";
import { useShell } from "../context";
import { useDevice } from "../device";
import { focusAndReveal } from "../reveal";
import { useSpatialFocus } from "../useSpatialFocus";
import { WindowChrome } from "../WindowChrome";
import { MarqueePinEntry } from "./MarqueePinEntry";
import { MarqueeSignInChoice } from "./MarqueeSignInChoice";
import { MarqueeStremioSignIn } from "./MarqueeStremioSignIn";
import "./profiles.css";

type View = { kind: "tiles" } | { kind: "pin"; profile: Profile } | { kind: "signin" };

/**
 * *Who's watching?* (ADR-0063 §2). A choice that lands moves the open profile,
 * which draws the window afresh, so there is nothing to do here on success.
 */
export function MarqueeProfiles({ onClose }: { onClose?: () => void }) {
  const { snapshot, ask } = useShell();
  const profiles = snapshot?.profiles ?? [];
  const open = snapshot?.openProfile ?? null;
  const signInAgain = snapshot?.signInAgainToSwitch ?? false;

  const root = useRef<HTMLDivElement | null>(null);
  const [view, setView] = useState<View>({ kind: "tiles" });
  const [checking, setChecking] = useState<string | null>(null);
  const trying = useRef(false);
  const [refused, setRefused] = useState<ActionError | null>(null);
  const [imported, setImported] = useImportNotice();
  const last = useRef<string | null>(null);

  useEffect(() => {
    void ask({ type: "profiles_opened" });
  }, [ask]);

  useLayoutEffect(() => {
    const panel = root.current;
    if (view.kind === "tiles") {
      const id = last.current ?? profiles[entryIndex(profiles, open)]?.id;
      focusAndReveal(panel?.querySelector<HTMLElement>(`[data-profile="${id}"]`) ?? null);
    } else if (view.kind === "signin") {
      focusAndReveal(
        panel?.querySelector<HTMLElement>('[data-region="stremio-sign-in-choices"] button') ?? null,
      );
    }
    // Only a change of view moves the focus, never a Snapshot.
  }, [view.kind]);

  // While a try runs Back waits for it: leaving would not call it back.
  useBackCloses(checking !== null, root, () => {});
  useBackCloses(view.kind === "signin", root, () => setView({ kind: "tiles" }));

  // The sign-in asked for has happened.
  useEffect(() => {
    if (!signInAgain) {
      setView((held) => (held.kind === "signin" ? { kind: "tiles" } : held));
      setRefused((held) => (held?.kind === "sign_in_again_to_switch" ? null : held));
    }
  }, [signInAgain]);

  const gone = view.kind === "pin" && !profiles.some((held) => held.id === view.profile.id);
  useEffect(() => {
    if (gone) {
      setView({ kind: "tiles" });
    }
  }, [gone]);

  // What the chooser said of an import was on screen when the profile was chosen.
  const seen = () => {
    if (!onClose) {
      setImported(null);
    }
  };

  const choose = async (profile: Profile) => {
    if (trying.current) {
      return;
    }
    last.current = profile.id;
    setRefused(null);
    if (profile.id === open) {
      onClose?.();
    } else if (profile.hasPin) {
      setView({ kind: "pin", profile });
    } else {
      trying.current = true;
      setChecking(profile.id);
      const { error } = await ask({ type: "choose_profile", profile: profile.id });
      trying.current = false;
      setChecking(null);
      if (!error) {
        seen();
      }
      if (error?.kind === "pin_needed") {
        setView({ kind: "pin", profile });
      } else {
        setRefused(error);
      }
    }
  };

  const checkPin = async (profile: Profile, pin: string) => {
    const { error } = await ask({ type: "choose_profile", profile: profile.id, pin });
    if (!error) {
      seen();
    }
    if (error?.kind === "sign_in_again_to_switch") {
      setRefused(error);
      setView({ kind: "tiles" });
    }
    return choiceRefusal(error);
  };

  const words = choiceRefusal(refused);
  const offerSignIn = signInAgain || refused?.kind === "sign_in_again_to_switch";

  return (
    <div
      ref={root}
      className="mq-profiles"
      data-testid="profiles"
      data-region="profiles"
      data-kind="branch"
      data-label="Who's watching?"
    >
      {onClose && view.kind === "tiles" ? (
        <IconButton
          icon="arrow-left"
          label="Back"
          kind="glass"
          size="sm"
          className="mq-profiles-back"
          onClick={() => trying.current || onClose()}
        />
      ) : null}

      {view.kind === "pin" ? (
        <MarqueePinEntry
          key={view.profile.id}
          title={`PIN for ${profileLabel(view.profile)}`}
          check={(pin) => checkPin(view.profile, pin)}
          onCancel={() => setView({ kind: "tiles" })}
        />
      ) : view.kind === "signin" ? (
        <div className="mq-profiles-signin">
          <h1 className="mq-profiles-title">Sign in to Stremio</h1>
          <MarqueeSignInChoice
            onGone={() => {}}
            checkSignedIn={async () => !signInAgain}
          >
            <MarqueeStremioSignIn onSignedIn={() => setView({ kind: "tiles" })} />
          </MarqueeSignInChoice>
          <Button
            kind="ghost"
            size="md"
            icon="arrow-left"
            onClick={() => setView({ kind: "tiles" })}
          >
            Back
          </Button>
        </div>
      ) : (
        <>
          <h1 className="mq-profiles-title">Who's watching?</h1>
          {imported && !onClose ? (
            <>
              <p className="mq-profiles-note" role="status">
                {imported.words}
              </p>
              <Button kind="ghost" size="md" onClick={() => setImported(null)}>
                Dismiss
              </Button>
            </>
          ) : null}
          <div
            className="mq-profiles-row"
            data-region="profiles-row"
            data-kind="row"
            data-label="Profiles"
            onKeyDown={ignoreHeldPress}
          >
            {profiles.map((profile) => (
              <button
                key={profile.id}
                type="button"
                className="mq-profile"
                data-focusable
                data-profile={profile.id}
                data-current={profile.id === open || undefined}
                aria-current={profile.id === open || undefined}
                aria-busy={checking === profile.id || undefined}
                aria-label={
                  profile.hasPin ? `${profileLabel(profile)}, needs a PIN` : profileLabel(profile)
                }
                onClick={() => void choose(profile)}
              >
                <span className="mq-profile-face" aria-hidden="true">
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
                    <span className="mq-profile-lock">
                      <Icon name="lock" size="calc(var(--mq-u) * 36)" />
                    </span>
                  ) : null}
                </span>
                <span className="mq-profile-name">
                  <bdi>{profileLabel(profile)}</bdi>
                </span>
              </button>
            ))}
          </div>

          <div className="mq-profiles-said">
            {checking ? (
              <p className="mq-profiles-note" role="status">
                Checking…
              </p>
            ) : words ? (
              <p className="mq-inline-refusal" role="alert">
                {words}
              </p>
            ) : signInAgain ? (
              <p className="mq-profiles-note">
                {explain({ kind: "sign_in_again_to_switch" })}
              </p>
            ) : null}
          </div>

          {offerSignIn ? (
            <Button
              kind="secondary"
              size="md"
              onClick={() => trying.current || setView({ kind: "signin" })}
            >
              Sign in again
            </Button>
          ) : null}
        </>
      )}
    </div>
  );
}

/**
 * The chooser ahead of the destinations, with nobody open: its own focus and
 * Back, and the window chrome. Back with nothing to close leaves the app.
 */
export function MarqueeProfileGate() {
  const rootRef = useRef<HTMLDivElement | null>(null);
  const traps = useRef<BackTrap[]>([]);
  const hold = useRef((trap: BackTrap) => {
    traps.current.push(trap);
    return () => {
      traps.current = traps.current.filter((held) => held !== trap);
    };
  }).current;
  const { leave } = useDevice();

  useSpatialFocus({
    root: () => rootRef.current,
    levelKey: "profiles-gate",
    onBack: () => {
      if (![...traps.current].reverse().some((trap) => trap())) {
        leave?.();
      }
    },
  });

  return (
    <div
      ref={rootRef}
      className="mq-frame"
      data-region="profile-gate"
      data-kind="branch"
      data-label="Who's watching?"
    >
      <BackTrapContext.Provider value={hold}>
        <MarqueeProfiles />
      </BackTrapContext.Provider>
      <WindowChrome />
    </div>
  );
}

