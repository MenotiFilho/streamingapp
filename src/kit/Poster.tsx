import type { ComponentPropsWithRef } from "react";

import { sizedArt } from "../core/artwork";
import { marqueeUnitPx, POSTER_WIDTH_U } from "../core/marqueeLayout";

import { CardFrame } from "./CardFrame";
import { CardProgress, WatchedMark } from "./CardMarks";
import { cardLabel, useArtChain } from "./cards";
import { useShownFocus } from "./controlsFocus";
import { cx } from "./cx";
import { warmLogo } from "./logoArt";

export type PosterProps = Omit<
  ComponentPropsWithRef<"button">,
  "children" | "name" | "aria-label"
> & {
  /** The Title's name: the accessible name, and what is drawn without art. */
  name: string;
  poster?: string | null;
  /** The Title's logo, not drawn here: fetched with the poster, for what opens. */
  logo?: string | null;
  watched?: boolean;
  /** How far through the Title the owner is, from 0 to 1; absent draws no bar. */
  progress?: number | null;
  /** Draw the focus treatment whatever the input modality says. */
  focused?: boolean;
};

/** The 208×312 poster card of a Catalog row (sheet C3). */
export function Poster({
  name,
  poster,
  logo,
  watched = false,
  progress,
  focused,
  className,
  type = "button",
  disabled,
  onFocus,
  onBlur,
  ...button
}: PosterProps) {
  const focus = useShownFocus<HTMLButtonElement>({
    focused: focused && !disabled,
    onFocus,
    onBlur,
  });
  const [art, fail] = useArtChain([
    sizedArt(
      poster,
      "poster",
      POSTER_WIDTH_U * marqueeUnitPx(window.innerWidth, window.innerHeight),
      window.devicePixelRatio,
    ),
  ]);

  return (
    <button
      {...button}
      {...focus.focusProps}
      type={type}
      disabled={disabled}
      className={cx("mq-card", "mq-poster", className)}
      aria-label={cardLabel(name, watched && "Watched")}
      data-focusable
    >
      <CardFrame kind="poster" shown={focus.shown && !disabled}>
        {art ? (
          <img
            className="mq-card-art"
            src={art}
            alt=""
            loading="lazy"
            draggable={false}
            onLoad={() => warmLogo(logo)}
            onError={() => fail(art)}
          />
        ) : (
          <span className="mq-card-plate">{name}</span>
        )}
        {watched ? <WatchedMark /> : null}
        <CardProgress name={name} progress={progress} />
      </CardFrame>
    </button>
  );
}
