import { useState, type ReactNode } from "react";

import type { AccountView } from "../core/stremioAccount";

/**
 * Who the Stremio account is (ADR-0059 §4). Every line is one the block holds
 * from the start, so an answer arriving moves nothing.
 */
export function AccountIdentity({ view, children }: { view: AccountView; children?: ReactNode }) {
  return (
    <div className="mq-c7-account">
      {/* Keyed, so that a picture that failed is not held against the next. */}
      <Avatar key={view.avatar} src={view.avatar} initials={view.initials} />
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

/** The initials stand until the picture has loaded, and stay where it does not. */
function Avatar({ src, initials }: { src: string | null; initials: string }) {
  const [load, setLoad] = useState<"loading" | "loaded" | "failed">("loading");
  return (
    <span className="mq-c7-account-avatar" aria-hidden="true">
      {load === "loaded" ? null : <span>{initials}</span>}
      {src === null || load === "failed" ? null : (
        <img
          src={src}
          alt=""
          draggable={false}
          onLoad={() => setLoad("loaded")}
          onError={() => setLoad("failed")}
        />
      )}
    </span>
  );
}
