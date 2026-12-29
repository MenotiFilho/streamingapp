import type { ReactNode } from "react";

import type { AccountView } from "../core/stremioAccount";
import { Avatar } from "./Avatar";

/**
 * Who the Stremio account is (ADR-0059 §4). Every line is one the block holds
 * from the start, so an answer arriving moves nothing.
 */
export function AccountIdentity({ view, children }: { view: AccountView; children?: ReactNode }) {
  return (
    <div className="mq-c7-account">
      <Avatar className="mq-c7-account-avatar" src={view.avatar} initials={view.initials} />
      <div className="mq-c7-account-copy">
        <span className="mq-c7-account-name" title={view.title}>
          <bdi>{view.title}</bdi>
        </span>
        <span className="mq-c7-account-note" role="status">
          {view.note}
        </span>
        {children}
      </div>
    </div>
  );
}
