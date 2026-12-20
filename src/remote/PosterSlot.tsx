import { PhonePoster } from "../kit/phone/PhonePoster";

export type PosterSlotProps = {
  name: string;
  poster?: string | null;
  testId: string;
  /** The Title is a film this device has finished. */
  watched: boolean;
  /** A card the grid's paging reads the end from (`useGridEnd`). */
  gridCard?: boolean;
  onPress: () => void;
};

/** A poster, with the Watched mark of a film this device has finished. */
export function PosterSlot({
  name,
  poster,
  testId,
  watched,
  gridCard = false,
  onPress,
}: PosterSlotProps) {
  return (
    <div
      className="mq-remote-poster-slot"
      data-grid-card={gridCard ? "true" : undefined}
      data-watched={watched || undefined}
    >
      <PhonePoster name={name} poster={poster} testId={testId} onPress={onPress} />
      {watched ? (
        <span className="mq-remote-poster-badge" data-tone="accent" aria-hidden="true">
          Watched
        </span>
      ) : null}
    </div>
  );
}
