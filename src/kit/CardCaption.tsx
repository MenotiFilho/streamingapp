import { cx } from "./cx";

export type CardCaptionProps = {
  /** Left out where the card itself names the Title, as a wide card does. */
  title?: string;
  /** The line under it, such as the time left. */
  note?: string | null;
  className?: string;
};

/**
 * The lines under a card (sheet C3). Placed straight after a card, it
 * moves down by the card's growth while that card shows focus.
 */
export function CardCaption({ title, note, className }: CardCaptionProps) {
  return (
    <div className={cx("mq-card-caption", !title && "mq-card-caption--note", className)}>
      {title ? <p className="mq-card-caption-title">{title}</p> : null}
      {note ? <p className="mq-card-caption-note">{note}</p> : null}
    </div>
  );
}
