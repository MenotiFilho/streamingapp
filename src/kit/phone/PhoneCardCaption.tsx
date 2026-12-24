export type PhoneCardCaptionProps = {
  /** Left out where the card itself names the Title, as a wide card does. */
  title?: string;
  /** The second line: the time left, or Up next. */
  note?: string | null;
};

/** The lines under a card (sheet `C8`, "Card caption · phone"). */
export function PhoneCardCaption({ title, note }: PhoneCardCaptionProps) {
  return (
    <div className="mq-ph-caption" data-note-only={!title || undefined}>
      {title ? <p className="mq-ph-caption-title">{title}</p> : null}
      {note ? <p className="mq-ph-caption-note">{note}</p> : null}
    </div>
  );
}
