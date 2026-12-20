import { PhonePoster } from "../kit/phone/PhonePoster";

export type PosterSlotProps = {
  name: string;
  poster?: string | null;
  testId: string;
  /** The Title is a film this device has finished. */
  watched: boolean;
  /** The Title is one the Host learned it cannot play (ADR-0020). */
  unplayable: boolean;
  /** A card the grid's paging reads the end from (`useGridEnd`). */
  gridCard?: boolean;
  onPress: () => void;
};

/** A poster with the mark ADR-0020 gives it: Unplayable over Watched. */
export function PosterSlot({
  name,
  poster,
  testId,
  watched,
  unplayable,
  gridCard = false,
  onPress,
}: PosterSlotProps) {
  return (
    <div
      className="mq-remote-poster-slot"
      data-grid-card={gridCard ? "true" : undefined}
      data-watched={watched || undefined}
      data-unplayable={unplayable || undefined}
    >
      <PhonePoster name={name} poster={poster} testId={testId} onPress={onPress} />
      {unplayable ? (
        <span className="mq-remote-poster-badge" aria-hidden="true">
          Unplayable
        </span>
      ) : watched ? (
        <span className="mq-remote-poster-badge" data-tone="accent" aria-hidden="true">
          Watched
        </span>
      ) : null}
    </div>
  );
}
