import { useRef } from "react";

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
} from "../core/addonSync";
import { useAddonSync } from "../core/react/useAddonSync";
import type { Session, SessionState } from "../core/session";
import { GroupLabel } from "../kit/GroupLabel";
import { PhoneSwitchRow } from "../kit/phone/PhoneSwitchRow";
import { PhoneButton } from "../kit/phone/controls";
import { StremioSignInForm } from "./StremioSignInForm";
import { StremioSignIn } from "./StremioSignIn";

/**
 * Keeping the Addons in step with the Stremio account (ADR-0060): the
 * permission, the first-sync choice and where the sync stands.
 */
export function AddonSync({
  session,
  state,
  visit = false,
}: {
  session: Session;
  state: SessionState;
  visit?: boolean;
}) {
  const sync = useAddonSync({ ask: session.ask, snapshot: state.snapshot, visit });
  const { view } = sync;
  const busy = view.kind === "turningOn" || view.kind === "syncing";
  const confirming = view.kind === "off" && view.confirming;
  const emptyHost = view.kind === "off" && state.snapshot?.addons.length === 0;

  return (
    <div className="mq-remote-sync" data-testid="remote-addon-sync">
      {view.kind === "waiting" || view.kind === "signedOut" ? (
        <GroupLabel>{ADDON_SYNC_TITLE}</GroupLabel>
      ) : (
        <PhoneSwitchRow label={ADDON_SYNC_TITLE} checked={sync.on} onChange={sync.toggle} />
      )}

      {/* A live region only while the Host works, beside the screen's own. */}
      <div role={busy ? "status" : undefined} className="mq-remote-sync-lines">
        {emptyHost ? <p className="mq-remote-gate-body">{ADDON_SYNC_EMPTY_HOST}</p> : null}
        {addonSyncText(view, Date.now()).map((line) => (
          <p key={line} className="mq-remote-gate-body">
            {line}
          </p>
        ))}
      </div>

      {view.kind === "signedOut" ? (
        <StremioSignIn session={session} state={state}>
          <StremioSignInForm session={session} />
        </StremioSignIn>
      ) : null}

      {confirming ? (
        <>
          <PhoneButton kind="primary" onClick={() => void sync.turnOn()}>
            {ADDON_SYNC_LABELS.confirm}
          </PhoneButton>
          <PhoneButton kind="secondary" onClick={sync.cancel}>
            {ADDON_SYNC_LABELS.cancel}
          </PhoneButton>
        </>
      ) : null}
      {view.kind === "owed" ? (
        <PhoneButton kind="primary" onClick={() => void sync.look()}>
          {ADDON_SYNC_LABELS.look}
        </PhoneButton>
      ) : null}
      {view.kind === "choosing" ? (
        <>
          <PhoneButton kind="primary" onClick={() => void sync.choose("join")}>
            {choiceAnswers(view.preview).join}
          </PhoneButton>
          <PhoneButton kind="danger" onClick={() => void sync.choose("use_account")}>
            {choiceAnswers(view.preview).useAccount}
          </PhoneButton>
          <PhoneButton kind="secondary" onClick={sync.dismiss}>
            {ADDON_SYNC_LABELS.later}
          </PhoneButton>
        </>
      ) : null}
      {view.kind === "owed" || view.kind === "choosing" ? (
        <PhoneButton kind="secondary" onClick={sync.toggle}>
          {ADDON_SYNC_LABELS.turnOff}
        </PhoneButton>
      ) : null}
      {view.kind === "syncing" || view.kind === "inStep" || view.kind === "failed" ? (
        <PhoneButton kind="secondary" onClick={sync.syncNow}>
          {ADDON_SYNC_LABELS.syncNow}
        </PhoneButton>
      ) : null}

      {sync.error ? (
        <p role="alert" className="mq-remote-inline-error">
          {sync.error}
        </p>
      ) : null}

      {view.kind === "choosing"
        ? choiceLists(view.preview).map((list) => (
            <div key={list.id} data-testid={`addon-sync-${list.id}`}>
              <GroupLabel>{list.title}</GroupLabel>
              <ul className="mq-remote-sync-list">
                {list.names.length === 0 ? <li>Nothing</li> : null}
                {list.names.map((name, index) => (
                  <li key={index}>{name}</li>
                ))}
              </ul>
            </div>
          ))
        : null}

      {sync.notices.length > 0 ? (
        <div data-testid="addon-sync-notices">
          <GroupLabel>{NOTICES_HEADING}</GroupLabel>
          <ul className="mq-remote-sync-list">
            {sync.notices.map((notice, index) => (
              <li key={index}>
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
export function AddonSyncOffer({ session, state }: { session: Session; state: SessionState }) {
  const offered = useRef(false);
  offered.current ||= offeredAfterSignIn(state.snapshot);
  return offered.current && state.snapshot?.protection.stremioHeld ? (
    <AddonSync session={session} state={state} />
  ) : null;
}
