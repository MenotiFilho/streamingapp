import type { MoreCard as MoreCardView } from "../core/rowMore";
import { Icon } from "../kit/icons";

export type MoreCardProps = {
  /** The row it adds to, as the accessible name says it: *Popular (Cinemeta)*. */
  row: string;
  card: MoreCardView;
  testId: string;
  onPress: () => void;
};

/**
 * The *More* card that ends a Remote row's track (#413), matching the phone
 * poster size: adds twenty cards in place, or *Try again* after a failed page.
 */
export function MoreCard({ row, card, testId, onPress }: MoreCardProps) {
  return (
    <button
      type="button"
      className="mq-ph mq-remote-more-card"
      data-testid={testId}
      data-busy={card.busy || undefined}
      aria-label={`${card.label}: ${row}`}
      aria-disabled={card.busy || undefined}
      aria-busy={card.busy || undefined}
      onClick={() => {
        if (!card.busy) {
          onPress();
        }
      }}
    >
      <Icon
        name={card.label === "More" ? "plus" : "rotate-ccw"}
        className="mq-remote-more-card-icon"
      />
      <span>{card.busy ? "Reading…" : card.label}</span>
    </button>
  );
}
