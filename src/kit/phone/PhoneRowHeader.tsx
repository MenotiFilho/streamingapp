export type PhoneRowHeaderProps = {
  title: string;
  /** The Addon the row comes from, where it has one. */
  source?: string | null;
  /** Open the whole row as a grid; absent draws no *See all*. */
  onSeeAll?: () => void;
};

/** The head over a row (sheet `C8`, "Row header · phone"). */
export function PhoneRowHeader({ title, source, onSeeAll }: PhoneRowHeaderProps) {
  return (
    <div className="mq-ph-row-head">
      <h2 className="mq-ph-row-title">{title}</h2>
      {source ? <span className="mq-ph-row-source">{source}</span> : null}
      {onSeeAll ? (
        <button
          type="button"
          className="mq-ph mq-ph-row-see-all mq-focus-control"
          data-focusable
          aria-label={`See all of ${source ? `${title} (${source})` : title}`}
          onClick={onSeeAll}
        >
          See all
        </button>
      ) : null}
    </div>
  );
}
