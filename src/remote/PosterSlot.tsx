import { PhoneCardCaption } from "../kit/phone/PhoneCardCaption";
import { PhonePoster } from "../kit/phone/PhonePoster";

export type PosterSlotProps = {
  name: string;
  poster?: string | null;
  testId: string;
  /** Draw the name and year under the poster, as Search does. */
  caption?: { year: string | null };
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
  caption,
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
      {caption ? <PhoneCardCaption title={name} note={caption.year} /> : null}
      {watched ? (
        <span className="mq-remote-poster-badge" data-tone="accent" aria-hidden="true">
          Watched
        </span>
      ) : null}
    </div>
  );
}
