/**
 * The decisions the hero is drawn from (sheet C4, `docs/design-system.md` §6,
 * §8): what each mode shows, and what moves or fades between two states.
 */

/** The two modes of the one hero. */
export type HeroMode = "rotating" | "following";

/** Following focus drops the actions and the ticks: the rows hold focus. */
export function heroShows(mode: HeroMode): { actions: boolean; ticks: boolean } {
  const rotating = mode === "rotating";
  return { actions: rotating, ticks: rotating };
}

/** How far the backdrop has moved to the right: 0 rotating, 1 following. */
export function heroShift(mode: HeroMode): 0 | 1 {
  return mode === "following" ? 1 : 0;
}

/**
 * What cross-fades. The title, facts and logo are replaced on every new title
 * and mode. The backdrop is replaced on a new title, inside a frame that stays
 * and slides between modes, even when the title changes with the mode. With
 * movement left out the frame cannot slide, so a new mode replaces it and the
 * switch is a fade.
 */
export function heroLayerKeys(
  mode: HeroMode,
  titleKey: string,
  calm: boolean,
): { frame: string; art: string; copy: string } {
  return {
    frame: calm ? mode : "art",
    art: titleKey,
    copy: `${mode}:${titleKey}`,
  };
}

/** The art of an ordinary backdrop, and what is assumed before one has loaded. */
export const BACKDROP_RATIO = 16 / 9;

type Rect = { left: number; top: number; width: number; height: number };

/**
 * Where `cover` at 50% 10% draws art of `ratio` in the art frame at `shift`,
 * from the frame's own corner. The frame's sizes are the sheet's
 * (`controls-nav-cards.css`), in units of the 1920×1080 frame.
 */
function drawnAt(shift: number, width: number, unit: number, ratio: number): Rect {
  const boxWidth = width - 480 * unit * shift;
  const boxHeight = (880 - 70 * shift) * unit;
  const drawn = Math.max(boxWidth, boxHeight * ratio);
  return {
    left: (boxWidth - drawn) * 0.5,
    top: (boxHeight - drawn / ratio) * 0.1,
    width: drawn,
    height: drawn / ratio,
  };
}

const round = (value: number, places = 2) => Number(value.toFixed(places));

const placed = (x: number, y: number, scale: number) =>
  `translate(${round(x)}px, ${round(y)}px) scale(${round(scale, 5)})`;

/**
 * The slide from one mode to the other as transforms and an opacity, which move
 * no layout. The sheet lays the frame out as the mode it goes to; `frame` brings
 * its left edge from where it was, `plane` holds the whole picture as that mode
 * draws it, and `planeTransform` starts it as it was drawn. `from` is between 0
 * and 1 where a slide is interrupted.
 */
export function heroSlide(
  from: number,
  to: 0 | 1,
  { width, unit }: { width: number; unit: number },
  ratio: number,
) {
  const start = drawnAt(0, width, unit, ratio);
  const end = drawnAt(1, width, unit, ratio);
  const rest = to === 0 ? start : end;
  const at = (side: keyof Rect) => start[side] + (end[side] - start[side]) * from;
  return {
    frame: [`translateX(${round(480 * unit * (from - to))}px)`, "translateX(0px)"],
    plane: {
      left: round(rest.left),
      top: round(rest.top),
      width: round(rest.width),
      height: round(rest.height),
    },
    planeTransform: [
      placed(at("left") - rest.left, at("top") - rest.top, at("width") / rest.width),
      placed(0, 0, 1),
    ],
    scrim: [from, to],
  };
}
