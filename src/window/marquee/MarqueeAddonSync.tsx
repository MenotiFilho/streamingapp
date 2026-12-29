import { useEffect, useLayoutEffect, useRef } from "react";

import {
  ADDON_SYNC_EMPTY_HOST,
  ADDON_SYNC_LABELS,
  ADDON_SYNC_TITLE,
  NOTICES_HEADING,
  addonSyncText,
  choiceAnswers,
  choiceLists,
  noticeName,
  noticeText,
  offeredAfterSignIn,
} from "../../core/addonSync";
import { useAddonSync } from "../../core/react/useAddonSync";
import { mayManageAddons } from "../../core/profileGate";
import { Button } from "../../kit/Button";
import { GroupLabel } from "../../kit/GroupLabel";
import { ListRow } from "../../kit/ListRow";
import { useBackCloses } from "../backTrap";
import { useShell } from "../context";
import { focusAndReveal } from "../reveal";
import { useSignInLanding } from "../useSignInLanding";
import { MarqueeStremioSignIn } from "./MarqueeStremioSignIn";
import { MarqueeSignInChoice } from "./MarqueeSignInChoice";
import "./marqueeSettingsAddons.css";

/** The control a state takes focus to as it arrives, where it has one of its own. */
const ARRIVES_ON: Partial<Record<string, string>> = {
  confirming: "cancel",
  owed: "look",
  // Never the destructive answer.
  choosing: "join",
};

/**
 * Keeping the Addons in step with the Stremio account (ADR-0060): the
 * permission, the first-sync choice and where the sync stands. A profile that
 * may not manage its Addons is offered none of it (ADR-0063 §4).
 */
export function MarqueeAddonSync({ visit = false }: { visit?: boolean }) {
  const { snapshot } = useShell();
  return mayManageAddons(snapshot) ? <AddonSyncSection visit={visit} /> : null;
}

function AddonSyncSection({ visit }: { visit: boolean }) {
  const { snapshot, ask } = useShell();
  const sync = useAddonSync({ ask, snapshot, visit });
  const { view } = sync;
  const busy = view.kind === "turningOn" || view.kind === "syncing";
  const section = useRef<HTMLDivElement | null>(null);
  const step = view.kind === "off" && view.confirming ? "confirming" : view.kind;

  const find = (selector: string) => section.current?.querySelector<HTMLElement>(selector) ?? null;

  const onGone = useSignInLanding(snapshot?.protection.stremioHeld ?? false, () =>
    focusAndReveal(find('[role="switch"]')),
  );

  // A control that goes with its state must not leave focus to fall to the rail.
  const inside = useRef(false);
  useEffect(() => {
    const follow = (event: FocusEvent) => {
      inside.current = Boolean(section.current?.contains(event.target as Node));
    };
    // Arrival may have focused the section before this listens.
    if (section.current?.contains(document.activeElement)) {
      inside.current = true;
    }
    document.addEventListener("focusin", follow);
    return () => document.removeEventListener("focusin", follow);
  }, []);

  const drawn = useRef(step);
  useLayoutEffect(() => {
    const arrived = drawn.current !== step;
    drawn.current = step;
    // Signed out, the sign-in panel places its own focus.
    if (!inside.current || (step === "signedOut" && !arrived)) {
      return;
    }
    const own = arrived ? ARRIVES_ON[step] : undefined;
    const target =
      (own ? find(`[data-sync-focus="${own}"]`) : null) ??
      (document.activeElement === document.body
        ? (find('[role="switch"]') ?? find("button[data-focusable]"))
        : null);
    if (target) {
      focusAndReveal(target);
    }
  });

  useBackCloses(step === "confirming" || step === "choosing", section, () => {
    if (step === "confirming") {
      sync.cancel();
    } else {
      sync.dismiss();
    }
  });

  const lines = addonSyncText(view, Date.now());
  const emptyHost = view.kind === "off" && snapshot?.addons.length === 0;

  return (
    <div
      ref={section}
      className="mq-addon-sync"
      data-testid="addon-sync"
      data-region="addon-sync"
      data-kind="branch"
      data-label={ADDON_SYNC_TITLE}
    >
      {view.kind === "waiting" || view.kind === "signedOut" ? (
        <h3 className="mq-settings-section-title">{ADDON_SYNC_TITLE}</h3>
      ) : (
        <ListRow
          icon="puzzle"
          label={ADDON_SYNC_TITLE}
          checked={sync.on}
          onToggle={sync.toggle}
        />
      )}

      {/* A live region only while the Host works, beside the screen's own. */}
      <div className="mq-addon-sync-lines" role={busy ? "status" : undefined}>
        {emptyHost ? <p className="mq-settings-note">{ADDON_SYNC_EMPTY_HOST}</p> : null}
        {lines.map((line) => (
          <p key={line} className="mq-settings-note">
            {line}
          </p>
        ))}
      </div>

      {view.kind === "signedOut" ? (
        <MarqueeSignInChoice onGone={onGone}>
          <MarqueeStremioSignIn />
        </MarqueeSignInChoice>
      ) : null}

      <div
        className="mq-addon-sync-actions"
        data-region="addon-sync-actions"
        data-kind="row"
        data-label="Addon sync actions"
      >
        {step === "confirming" ? (
          <>
            <Button kind="secondary" size="md" data-sync-focus="cancel" onClick={sync.cancel}>
              {ADDON_SYNC_LABELS.cancel}
            </Button>
            <Button kind="primary" size="md" onClick={() => void sync.turnOn()}>
              {ADDON_SYNC_LABELS.confirm}
            </Button>
          </>
        ) : null}
        {view.kind === "owed" ? (
          <Button
            kind="primary"
            size="md"
            data-sync-focus="look"
            onClick={() => void sync.look()}
          >
            {ADDON_SYNC_LABELS.look}
          </Button>
        ) : null}
        {view.kind === "choosing" ? (
          <>
            <Button
              kind="primary"
              size="md"
              data-sync-focus="join"
              onClick={() => void sync.choose("join")}
            >
              {choiceAnswers(view.preview).join}
            </Button>
            <Button kind="danger" size="md" onClick={() => void sync.choose("use_account")}>
              {choiceAnswers(view.preview).useAccount}
            </Button>
            <Button kind="secondary" size="md" onClick={sync.dismiss}>
              {ADDON_SYNC_LABELS.later}
            </Button>
          </>
        ) : null}
        {view.kind === "owed" || view.kind === "choosing" ? (
          <Button kind="secondary" size="md" onClick={sync.toggle}>
            {ADDON_SYNC_LABELS.turnOff}
          </Button>
        ) : null}
        {view.kind === "syncing" || view.kind === "inStep" || view.kind === "failed" ? (
          <Button kind="secondary" size="md" onClick={sync.syncNow}>
            {ADDON_SYNC_LABELS.syncNow}
          </Button>
        ) : null}
      </div>

      {sync.error ? (
        <p role="alert" className="mq-inline-refusal">
          {sync.error}
        </p>
      ) : null}

      {view.kind === "choosing"
        ? choiceLists(view.preview).map((list) => (
            <div
              key={list.id}
              className="mq-addon-sync-list"
              data-testid={`addon-sync-${list.id}`}
              data-region={`addon-sync-${list.id}`}
              data-kind="branch"
              data-label={list.title}
            >
              <GroupLabel>{list.title}</GroupLabel>
              {list.names.length === 0 ? (
                <p className="mq-settings-note">Nothing</p>
              ) : (
                <ul>
                  {list.names.map((name, index) => (
                    // Focusable so a D-pad can read a long list to its end.
                    <li key={index} tabIndex={0} data-focusable>
                      {name}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          ))
        : null}

      {sync.notices.length > 0 ? (
        <div
          className="mq-addon-sync-list"
          data-testid="addon-sync-notices"
          data-region="addon-sync-notices"
          data-kind="branch"
          data-label={NOTICES_HEADING}
        >
          <GroupLabel>{NOTICES_HEADING}</GroupLabel>
          <ul>
            {sync.notices.map((notice, index) => (
              <li key={index} tabIndex={0} data-focusable>
                <strong>{noticeName(notice.name)}</strong>
                <span>{noticeText(notice.reason)}</span>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  );
}

/**
 * The offer where a sign-in happened, on a Host with no Addons. It stays once
 * made, so turning it on does not take it away mid-press.
 */
export function MarqueeAddonSyncOffer() {
  const { snapshot } = useShell();
  const offered = useRef(false);
  offered.current ||= offeredAfterSignIn(snapshot);
  return offered.current && snapshot?.protection.stremioHeld ? <MarqueeAddonSync /> : null;
}
