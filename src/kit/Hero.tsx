import { AnimatePresence, motion, useIsPresent } from "motion/react";
import type { ReactNode } from "react";

import { useArtChain } from "./cards";
import { useCalmMotion } from "./controlsFocus";
import { cx } from "./cx";
import {
  heroArtTransition,
  heroLayerKeys,
  heroShift,
  heroShows,
  type HeroMode,
} from "./heroLayout";
import { HeroTicks, type HeroTicksProps } from "./HeroTicks";
import { useLogoArt } from "./logoArt";
import type { MetaInput } from "./meta";
import { MetaLine } from "./MetaLine";
import { fade } from "./motion";
import { useSizedArt } from "./sizedArt";

export type HeroProps = {
  mode: HeroMode;
  /** The identity of the title shown; a change cross-fades. */
  titleKey: string;
  name: string;
  logo?: string | null;
  /** Tried where that one is missing, does not load or is blank. */
  logoReserve?: string | null;
  backdrop?: string | null;
  /** The landscape poster, drawn when no backdrop loads. */
  poster?: string | null;
  /** The Host's device is too small for a 4K backdrop on a 1080p screen. */
  smallDevice?: boolean;
  meta?: MetaInput;
  synopsis?: string | null;
  /** Watch now and Details; drawn only while rotating. */
  actions?: ReactNode;
  /** Drawn only while rotating. */
  ticks?: HeroTicksProps;
  className?: string;
};

/**
 * The art runs to the window's right edge, so the window's width is what it is
 * drawn at. The same in both modes: a slide loads nothing.
 */
const wholeWindow = () => window.innerWidth;

/** One title's backdrop. It only fades: the frame around it does the moving. */
function HeroBackdrop({
  backdrop,
  poster,
  smallDevice,
}: Pick<HeroProps, "backdrop" | "poster" | "smallDevice">) {
  const [art, fail] = useArtChain([
    useSizedArt(backdrop, "backdrop", wholeWindow, smallDevice),
    useSizedArt(poster, "backdrop", wholeWindow, smallDevice),
  ]);

  return (
    <motion.div
      className="mq-hero-layer"
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={fade()}
    >
      {art ? (
        <img
          className="mq-hero-backdrop"
          src={art}
          alt=""
          draggable={false}
          onError={() => fail(art)}
        />
      ) : null}
    </motion.div>
  );
}

/** Where the backdrops sit. It owns the shift between the two modes. */
function HeroArt({
  mode,
  artKey,
  backdrop,
  poster,
  smallDevice,
  calm,
}: Pick<HeroProps, "mode" | "backdrop" | "poster" | "smallDevice"> & {
  artKey: string;
  calm: boolean;
}) {
  const shift = heroShift(mode);

  return (
    <motion.div
      className="mq-hero-art"
      aria-hidden="true"
      // Only a calm switch of mode mounts a new frame, and that one fades in.
      initial={calm ? { opacity: 0, "--mq-hero-shift": shift } : false}
      animate={{ opacity: 1, "--mq-hero-shift": shift }}
      exit={{ opacity: 0 }}
      transition={heroArtTransition(calm)}
    >
      <AnimatePresence initial={false}>
        <HeroBackdrop
          key={artKey}
          backdrop={backdrop}
          poster={poster}
          smallDevice={smallDevice}
        />
      </AnimatePresence>
      {/* It rides the backdrop's left edge, so the two never part mid-slide. */}
      <span className="mq-hero-scrim" data-scrim="following-left" />
    </motion.div>
  );
}

function HeroCopy({
  mode,
  name,
  logo,
  logoReserve,
  meta,
  synopsis,
}: Pick<HeroProps, "mode" | "name" | "logo" | "logoReserve" | "meta" | "synopsis">) {
  const present = useIsPresent();
  const [wordmark, fail] = useLogoArt([logo, logoReserve]);

  return (
    <motion.div
      className="mq-hero-copy"
      data-mode={mode}
      // The title on its way out is a picture of the old one, not a second head.
      aria-hidden={present ? undefined : true}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={fade()}
    >
      <h2 className="mq-hero-title">
        {wordmark ? (
          <img
            className="mq-hero-logo"
            {...wordmark}
            alt={name}
            draggable={false}
            onError={() => fail(wordmark.src)}
          />
        ) : (
          <span className="mq-hero-name">{name}</span>
        )}
      </h2>
      {meta ? <MetaLine {...meta} className="mq-hero-meta" /> : null}
      {/* One that arrives after its title fades in; its place is its own, so nothing moves. */}
      <AnimatePresence initial={false}>
        {synopsis ? (
          <motion.p
            className="mq-hero-synopsis"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={fade()}
          >
            {synopsis}
          </motion.p>
        ) : null}
      </AnimatePresence>
    </motion.div>
  );
}

/**
 * The Home hero (sheet C4). **Rotating** is a 1920×880 backdrop with the logo,
 * facts, synopsis, actions and ticks. **Following focus** moves the backdrop
 * right and keeps only the title and its facts.
 *
 * The actions stay mounted from one title to the next, so a rotation does not
 * take focus from **Watch now**.
 */
export function Hero({
  mode,
  titleKey,
  name,
  logo,
  logoReserve,
  backdrop,
  poster,
  smallDevice,
  meta,
  synopsis,
  actions,
  ticks,
  className,
}: HeroProps) {
  const calm = useCalmMotion();
  const keys = heroLayerKeys(mode, titleKey, calm);
  const shows = heroShows(mode);

  return (
    <section
      className={cx("mq-hero", className)}
      aria-label={name}
      data-mode={mode}
    >
      <AnimatePresence initial={false}>
        <HeroArt
          key={keys.frame}
          artKey={keys.art}
          mode={mode}
          backdrop={backdrop}
          poster={poster}
          smallDevice={smallDevice}
          calm={calm}
        />
      </AnimatePresence>
      <span className="mq-hero-scrim" data-scrim="rotating-left" aria-hidden="true" />
      <span className="mq-hero-scrim" data-scrim="rotating-bottom" aria-hidden="true" />
      <span className="mq-hero-scrim" data-scrim="following-bottom" aria-hidden="true" />
      <AnimatePresence initial={false}>
        <HeroCopy
          key={keys.copy}
          mode={mode}
          name={name}
          logo={logo}
          logoReserve={logoReserve}
          meta={meta}
          synopsis={synopsis}
        />
      </AnimatePresence>
      {shows.actions && actions ? <div className="mq-hero-actions">{actions}</div> : null}
      {shows.ticks && ticks ? (
        <div className="mq-hero-ticks-slot">
          <HeroTicks {...ticks} />
        </div>
      ) : null}
    </section>
  );
}
