import type { ComponentPropsWithRef } from "react";

import { marqueeUnitPx, WIDE_CARD_WIDTH_U } from "../core/marqueeLayout";

import { Badge } from "./Badge";
import { CardFrame } from "./CardFrame";
import { CardProgress } from "./CardMarks";
import {
  cardLabel,
  useArtChain,
} from "./cards";
import { useShownFocus } from "./controlsFocus";
import { cx } from "./cx";
import { useLogoArt } from "./logoArt";
import { useSizedArt } from "./sizedArt";

export type WideCardProps = Omit<
  ComponentPropsWithRef<"button">,
  "children" | "name" | "aria-label"
> & {
  /** The Title's name: the accessible name, and the fallback for logo and art. */
  name: string;
  /** The Title's 16:9 backdrop. */
  backdrop?: string | null;
  /** An episode still: the art when no backdrop loads. */
  still?: string | null;
  /** The Title's wordmark; without one the name is set over the art. */
  logo?: string | null;
  /** Tried where that one is missing, does not load or is blank. */
  logoReserve?: string | null;
  progress?: number | null;
  upNext?: boolean;
  /** Draw the focus treatment whatever the input modality says. */
  focused?: boolean;
};

const cardWidth = () =>
  WIDE_CARD_WIDTH_U * marqueeUnitPx(window.innerWidth, window.innerHeight);

/** The 400×225 Continue watching card (sheet C3). */
export function WideCard({
  name,
  backdrop,
  still,
  logo,
  logoReserve,
  progress,
  upNext = false,
  focused,
  className,
  type = "button",
  disabled,
  onFocus,
  onBlur,
  ...button
}: WideCardProps) {
  const focus = useShownFocus<HTMLButtonElement>({
    focused: focused && !disabled,
    onFocus,
    onBlur,
  });
  const [art, failArt] = useArtChain([useSizedArt(backdrop, "backdrop", cardWidth), still]);
  const [wordmark, failLogo] = useLogoArt([logo, logoReserve]);

  return (
    <button
      {...button}
      {...focus.focusProps}
      type={type}
      disabled={disabled}
      className={cx("mq-card", "mq-wide-card", className)}
      aria-label={cardLabel(name, upNext && "Up next")}
      data-focusable
    >
      <CardFrame kind="wide" shown={focus.shown && !disabled}>
        {art ? (
          <>
            <img
              className="mq-card-art"
              src={art}
              alt=""
              loading="lazy"
              draggable={false}
              onError={() => failArt(art)}
            />
            <span className="mq-wide-card-scrim" aria-hidden="true" />
            {wordmark ? (
              <img
                className="mq-wide-card-logo"
                {...wordmark}
                alt=""
                loading="lazy"
                draggable={false}
                onError={() => failLogo(wordmark.src)}
              />
            ) : (
              <span className="mq-wide-card-name">{name}</span>
            )}
          </>
        ) : (
          <span className="mq-card-plate">{name}</span>
        )}
        {upNext ? (
          <Badge tone="accent" className="mq-wide-card-badge">
            UP NEXT
          </Badge>
        ) : null}
        <CardProgress name={name} progress={progress} />
      </CardFrame>
    </button>
  );
}
