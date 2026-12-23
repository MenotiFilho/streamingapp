/**
 * One Stream (sheet `C5`, 848×128). A standard row (`facts`, #438) leads with
 * resolution, source, HDR, audio and size, then the debrid mark and the release
 * name; otherwise it is drawn with the Addon's own words, verbatim: name,
 * details and marks (`docs/design-system.md` §9). The Stream playing now takes a
 * lavender outline and the PLAYING badge. The whole row is the control.
 */

import type { ReactNode } from "react";

import { releaseName, type StreamFactsRow } from "../core/streamFacts";
import { Icon, type IconName } from "./icons";
import { forcedFocus, PpBadge, u } from "./ppParts";
import { StreamLanguageMarks } from "./StreamLanguageMarks";
import { tierTone } from "./streamTier";

export type StreamRowProps = {
  /** The Stream's name. */
  name: string;
  /** What was read from the Stream, where the row is a standard one. */
  facts?: StreamFactsRow | null;
  /** The Addon's whole text, for `StreamTextStrip` to show while this row has focus. */
  fullText?: string;
  /** The resolution class, `4K` or `1080p`; none draws a film mark. */
  tier?: string | null;
  peers?: string | null;
  size?: string | null;
  source?: string | null;
  /** HDR, audio and codec tags, in the name's order. */
  marks?: ReadonlyArray<string>;
  /** Whether this is the Stream playing now. */
  playing?: boolean;
  focused?: boolean;
  disabled?: boolean;
  /** Whether this is the pressed Stream still on its way; the client adds the badge. */
  opening?: boolean;
  onPlay?: () => void;
  /** Anything the client adds after the marks, such as a warning of its own. */
  children?: ReactNode;
};

export function StreamRow({
  name,
  facts,
  fullText,
  tier: namedTier,
  peers,
  size,
  source,
  marks = [],
  playing = false,
  focused,
  disabled,
  opening = false,
  onPlay,
  children,
}: StreamRowProps) {
  const details: Array<{ icon: IconName; label: string; value: string | null | undefined }> = [
    { icon: "users", label: "Peers", value: peers },
    { icon: "disk", label: "Size", value: size },
    { icon: "globe", label: "Source", value: source },
  ];

  const tier = facts ? facts.tier : namedTier;

  return (
    <button
      type="button"
      className="mq-pp mq-pp-stream"
      data-focusable
      // What a long list counts to draw its next rows (`useDrawnStreams`).
      data-grid-card
      data-focused={forcedFocus({ focused, disabled })}
      data-playing={playing ? "true" : undefined}
      data-opening={opening ? "true" : undefined}
      aria-current={playing ? "true" : undefined}
      aria-label={
        facts
          ? [facts.label, opening ? "Opening…" : null, playing ? "PLAYING" : null]
              .filter(Boolean)
              .join(", ")
          : undefined
      }
      // The Addon's words for a pointer and a screen reader.
      title={facts?.fullText}
      data-stream-text={fullText}
      disabled={disabled}
      onClick={onPlay}
    >
      <span className="mq-pp-stream-tier" data-tone={tier ? tierTone(tier) : "hd"}>
        {tier ? tier : <Icon name="film" size={u(32)} />}
      </span>
      <span className="mq-pp-stream-name">{facts ? facts.headline : name}</span>
      <span className="mq-pp-stream-details">
        {facts ? (
          <>
            {facts.details ? <span className="mq-stream-facts">{facts.details}</span> : null}
            <StreamLanguageMarks groups={facts.languages} size={u(18)} />
          </>
        ) : (
          details.map(({ icon, label, value }) =>
            value ? (
              <span key={label} className="mq-pp-stream-detail">
                <Icon name={icon} label={label} size={u(18)} />
                <span>{value}</span>
              </span>
            ) : null,
          )
        )}
      </span>
      <span className="mq-pp-stream-marks">
        {facts ? (
          <>
            {facts.cached ? (
              <PpBadge tone={facts.cached === "Cached" ? "accent" : "neutral"}>
                {facts.cached}
              </PpBadge>
            ) : null}
            {children}
            <span className="mq-pp-stream-release">{releaseName(name)}</span>
          </>
        ) : (
          <>
            {marks.map((mark, index) => (
              <PpBadge key={`${index}:${mark}`}>{mark}</PpBadge>
            ))}
            {children}
          </>
        )}
      </span>
      {playing ? (
        <PpBadge tone="accent" className="mq-pp-stream-playing">
          PLAYING
        </PpBadge>
      ) : null}
      <span className="mq-pp-stream-disc" aria-hidden="true">
        <Icon name="play" weight="fill" size={u(24)} />
      </span>
    </button>
  );
}
