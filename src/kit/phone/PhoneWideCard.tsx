import { useLongPress } from "../../core/react/useLongPress";
import { useLogoArt } from "../logoArt";
import { PhoneArt, PhoneBadge, PhoneProgress } from "./controls";

export type PhoneWideCardProps = {
  /** The Title's name: the accessible name, and the logo's fallback. */
  name: string;
  /** The backdrop, or the episode's still. */
  art?: string | null;
  /** The Title's wordmark; without one the name is set over the art. */
  logo?: string | null;
  /** Tried where that one is missing, does not load or is blank. */
  logoReserve?: string | null;
  /** The accent mark of a Video that is Up next. */
  upNext?: boolean;
  /** Watch progress from 0 to 1; absent draws no track. */
  progress?: number | null;
  /** Draw the pressed state without a finger on it, for a still of the sheet. */
  pressed?: boolean;
  testId?: string;
  onPress: () => void;
  /** A long press on the card, where it has a menu. */
  onMenu?: (card: HTMLElement) => void;
  /** What the row knows this card as, to focus the one beside it. */
  cardKey?: string;
};

/** Continue watching at hand scale: 264×149 (sheet `C8`, "Wide card · phone"). */
export function PhoneWideCard({
  name,
  art,
  logo,
  logoReserve,
  upNext = false,
  progress,
  pressed = false,
  testId,
  onPress,
  onMenu,
  cardKey,
}: PhoneWideCardProps) {
  const longPress = useLongPress(onMenu);
  const [wordmark, failLogo] = useLogoArt([logo, logoReserve]);
  return (
    <button
      type="button"
      {...longPress}
      className="mq-ph mq-ph-wide mq-focus-art"
      data-card-key={cardKey}
      data-focusable
      data-pressed={pressed || undefined}
      data-testid={testId}
      aria-label={upNext ? `${name}, Up next` : name}
      onClick={onPress}
    >
      <span className="mq-ph-card-frame mq-art-frame">
        <PhoneArt
          src={art}
          className="mq-ph-cover"
          fallback={<span className="mq-ph-plate" />}
        />
        <span className="mq-ph-wide-scrim" aria-hidden="true" />
        {wordmark ? (
          <img
            className="mq-ph-wide-logo"
            {...wordmark}
            alt=""
            draggable={false}
            onError={() => failLogo(wordmark.src)}
          />
        ) : (
          <span className="mq-ph-wide-name">{name}</span>
        )}
        {upNext ? (
          <span className="mq-ph-wide-badge">
            <PhoneBadge tone="accent">UP NEXT</PhoneBadge>
          </span>
        ) : null}
        {typeof progress === "number" ? (
          <PhoneProgress ratio={progress} className="mq-ph-wide-progress" />
        ) : null}
      </span>
    </button>
  );
}
