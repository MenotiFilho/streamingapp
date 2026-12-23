import { useId, useState } from "react";

import { releaseName, type StreamFactsRow } from "../../core/streamFacts";
import { StreamLanguageMarks } from "../StreamLanguageMarks";
import { Icon } from "../icons";
import { PhoneBadge } from "./controls";

export type PhoneStreamRowProps = {
  /** The tier box's colour: lavender for 4K, surface for anything under it. */
  tier: "4k" | "hd";
  /** The tier box's words, such as `4K` or `1080p`. */
  quality: string;
  /** The Stream's name, verbatim as the Addon gave it. */
  name: string;
  /** What was read from the Stream, where the row is a standard one (#438). */
  facts?: StreamFactsRow | null;
  /** The Addon's whole text, read under the row by a tap on its own control. */
  fullText?: string;
  /** Peers, size and source. */
  details?: string | null;
  /** The marks the name declares, verbatim. */
  marks?: readonly string[];
  /** The Stream playing now: a lavender outline, and PLAYING in place of the second mark. */
  playing?: boolean;
  /** Locked while a press is on its way. */
  disabled?: boolean;
  /** A tap plays it on the Host. */
  onPlay: () => void;
};

/**
 * One candidate of the Streams list, 112px (sheet `C8`, "Stream row · phone"). A
 * tap plays it, so its whole text is read through a second control beside it.
 */
export function PhoneStreamRow({
  tier,
  quality,
  name,
  facts,
  fullText,
  details,
  marks = [],
  playing = false,
  disabled = false,
  onPlay,
}: PhoneStreamRowProps) {
  // Every Addon mark stays, verbatim (§9); PLAYING sits after the first one and
  // the one-line row clips at its end if space runs out.
  const badges = marks.map((mark, index) => <PhoneBadge key={index}>{mark}</PhoneBadge>);
  const [reading, setReading] = useState(false);
  const textId = useId();
  const cached = facts?.cached ? (
    <PhoneBadge tone={facts.cached === "Cached" ? "accent" : undefined}>{facts.cached}</PhoneBadge>
  ) : null;

  const row = (
    <button
      type="button"
      className="mq-ph mq-ph-stream mq-focus-row"
      data-focusable
      data-grid-card
      data-playing={playing || undefined}
      // The Addon's words for a pointer and a screen reader.
      title={facts?.fullText}
      data-more={fullText ? "true" : undefined}
      aria-current={playing ? "true" : undefined}
      aria-label={
        facts ? [facts.label, playing ? "PLAYING" : null].filter(Boolean).join(", ") : undefined
      }
      disabled={disabled}
      onClick={onPlay}
    >
      <span className="mq-ph-stream-tier" data-tier={tier}>
        {quality}
      </span>
      <span className="mq-ph-stream-name">{facts ? facts.headline : name}</span>
      {facts ? (
        facts.details || facts.languages.length > 0 ? (
          <span className="mq-ph-stream-details">
            {facts.details ? <span className="mq-stream-facts">{facts.details}</span> : null}
            <StreamLanguageMarks groups={facts.languages} size={12} />
          </span>
        ) : null
      ) : details ? (
        <span className="mq-ph-stream-details">{details}</span>
      ) : null}
      {facts ? (
        <span className="mq-ph-stream-marks">
          {cached}
          {playing ? <PhoneBadge tone="accent">PLAYING</PhoneBadge> : null}
          <span className="mq-ph-stream-release">{releaseName(name)}</span>
        </span>
      ) : (
        <span className="mq-ph-stream-marks">
          {badges.slice(0, 1)}
          {playing ? <PhoneBadge tone="accent">PLAYING</PhoneBadge> : null}
          {badges.slice(1)}
        </span>
      )}
    </button>
  );

  if (!fullText) {
    return row;
  }
  return (
    <div className="mq-ph-stream-group">
      {row}
      <button
        type="button"
        className="mq-ph mq-ph-stream-more mq-focus-row"
        data-focusable
        aria-label="Full text"
        aria-expanded={reading}
        aria-controls={reading ? textId : undefined}
        onClick={() => setReading((held) => !held)}
      >
        <Icon name="info" size={20} />
      </button>
      {reading ? (
        <p id={textId} className="mq-ph-stream-text" data-testid="stream-full-text">
          {fullText}
        </p>
      ) : null}
    </div>
  );
}
