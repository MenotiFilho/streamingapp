import { animate } from "motion/react";
import {
  createElement,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ElementType,
  type HTMLAttributes,
  type ReactNode,
} from "react";

import { marqueeUnitPx } from "../../core/marqueeLayout";
import { useInputModality } from "../../core/react/useInputModality";
import { useReducedMotion } from "../../core/react/useReducedMotion";
import { cx } from "../../kit/cx";
import { Icon } from "../../kit/icons";
import { panel } from "../../kit/motion";
import {
  IDLE,
  arrowPlacement,
  arrowTarget,
  arrowsOffered,
  dragEnd,
  dragMove,
  dragPress,
  glideFrom,
  glideOwnsTrack,
  maxScroll,
  restStops,
  revealGlides,
  wheelScroll,
  type ArrowEdges,
  type Drag,
  type Stops,
} from "./carousel";
import { registerRow } from "./tracks";
import "./carousel.css";

/** In the 1920×1080 frame's units (`docs/design-system.md` §4). */
const ARROW_SIZE_U = 56;
const ARROW_GAP_U = 16;
const RAIL_STRIP_U = 120;

/** How long the click that ends a drag may still arrive, in ms. */
const CLICK_AFTER_DRAG_MS = 100;

/**
 * A sideways track: drag it, fling it, press its arrows, or wheel it.
 *
 * The track keeps its own `scrollLeft` and every way along drives that, the
 * D-pad's reveal included (`tracks.ts`), so nothing here moves a
 * transform. It is a wrapper that draws the arrows beside the track, which
 * stays the scroller and takes the caller's class and attributes.
 *
 * Whatever the track holds, its children are the cards it can come to rest at:
 * a later card at the end of the row needs nothing from here.
 */
export function Carousel({
  as = "div",
  className,
  children,
  ...attributes
}: {
  as?: ElementType;
  className?: string;
  children?: ReactNode;
} & HTMLAttributes<HTMLElement> &
  Record<`data-${string}`, string | undefined>) {
  const wrapper = useRef<HTMLDivElement>(null);
  const track = useRef<HTMLElement>(null);
  const modality = useInputModality();
  const reducedMotion = useReducedMotion();
  const { edges, press } = useCarousel(wrapper, track, { modality, reducedMotion });

  return (
    <div ref={wrapper} className="mq-carousel">
      {createElement(
        as,
        { ...attributes, ref: track, className: cx("mq-carousel-track", className) },
        children,
      )}
      {edges.start ? <Arrow direction="start" onPress={press} /> : null}
      {edges.end ? <Arrow direction="end" onPress={press} /> : null}
    </div>
  );
}

/**
 * An arrow is a pointer's convenience, not a stop: out of the Tab order, out
 * of the focus engine's reach (no `data-focusable`) and away from a screen
 * reader, which has the cards. A press must not take focus either, or the
 * focus move would stop the glide it starts.
 */
function Arrow({
  direction,
  onPress,
}: {
  direction: "start" | "end";
  onPress: (direction: "start" | "end") => void;
}) {
  return (
    <button
      type="button"
      tabIndex={-1}
      aria-hidden="true"
      className="mq-carousel-arrow"
      data-direction={direction}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => onPress(direction)}
    >
      <Icon name="caret-right" weight="bold" className="mq-carousel-arrow-icon" />
    </button>
  );
}

function useCarousel(
  wrapperRef: { current: HTMLDivElement | null },
  trackRef: { current: HTMLElement | null },
  { modality, reducedMotion }: { modality: "pointer" | "navigation"; reducedMotion: boolean },
) {
  const [edges, setEdges] = useState<ArrowEdges>({ start: false, end: false });
  const modalityRef = useRef(modality);
  const reducedRef = useRef(reducedMotion);
  const measureRef = useRef<() => void>(() => undefined);
  const pressRef = useRef<(direction: "start" | "end") => void>(() => undefined);
  modalityRef.current = modality;
  reducedRef.current = reducedMotion;

  // What the arrows show and where they sit follow the track: its own width,
  // what it holds, the window's size, the input modality.
  useLayoutEffect(() => measureRef.current());

  useEffect(() => {
    const mounted = wrapperRef.current;
    const scroller = trackRef.current;
    if (!mounted || !scroller) {
      return;
    }
    const wrapper: HTMLDivElement = mounted;
    const track: HTMLElement = scroller;

    const measure = () => {
      const next = arrowsOffered(track, modalityRef.current);
      setEdges((held) =>
        held.start === next.start && held.end === next.end ? held : next,
      );
      // No arrow to place: a row gliding under the D-pad is measured by nobody.
      if (!next.start && !next.end) {
        return;
      }

      const unit = marqueeUnitPx(
        document.documentElement.clientWidth,
        document.documentElement.clientHeight,
      );
      const card = firstCard(track)?.getBoundingClientRect() ?? null;
      const placed = arrowPlacement({
        carousel: wrapper.getBoundingClientRect(),
        track: track.getBoundingClientRect(),
        card,
        viewportWidth: document.documentElement.clientWidth,
        strip: RAIL_STRIP_U * unit,
        gap: ARROW_GAP_U * unit,
        size: ARROW_SIZE_U * unit,
      });
      wrapper.style.setProperty("--carousel-arrow-size", `${ARROW_SIZE_U * unit}px`);
      wrapper.style.setProperty("--carousel-arrow-left", `${placed.left}px`);
      wrapper.style.setProperty("--carousel-arrow-right", `${placed.right}px`);
      wrapper.style.setProperty("--carousel-arrow-top", `${placed.top}px`);
    };
    measureRef.current = measure;

    // --- The glide: one at a time, and only while nothing else moves the track.
    let glide: { stop: () => void; goal: number; reveal: boolean } | null = null;

    const stopGlide = () => {
      glide?.stop();
      glide = null;
    };

    // A reveal's glide follows focus, so the keys and focus moves that cause the
    // next one leave it running; a drag's or an arrow's gives way to them.
    const glideTo = (target: number, reveal = false) => {
      stopGlide();
      const from = track.scrollLeft;
      if (reducedRef.current || Math.abs(target - from) < 1) {
        track.scrollLeft = target;
        return;
      }

      let written = from;
      const guards: (keyof WindowEventMap)[] = reveal
        ? ["keydown", "wheel", "pointerdown"]
        : ["keydown", "wheel", "pointerdown", "focusin"];
      // An arrow's own press is not somebody else taking the track: its click
      // goes on from where this glide is going.
      const onTakenOver = (event: Event) => {
        // `Tab` is the one key that moves focus without a reveal behind it.
        if (reveal && event instanceof KeyboardEvent && event.key !== "Tab") {
          return;
        }
        if (!(event.target instanceof Element && event.target.closest(".mq-carousel-arrow"))) {
          stopGlide();
        }
      };
      for (const type of guards) {
        window.addEventListener(type, onTakenOver, { capture: true, passive: true });
      }
      const controls = animate(from, target, {
        ...panel(),
        onUpdate: (value) => {
          // A reveal, the D-pad or the browser wrote the track since: it is
          // theirs now, and a glide that went on would drag it back.
          if (!glideOwnsTrack(written, track.scrollLeft)) {
            stopGlide();
            return;
          }
          track.scrollLeft = value;
          written = track.scrollLeft;
        },
        onComplete: () => {
          if (glide?.goal === target) {
            glide = null;
          }
          release();
        },
      });
      const release = () => {
        for (const type of guards) {
          window.removeEventListener(type, onTakenOver, true);
        }
      };
      glide = {
        goal: target,
        reveal,
        stop: () => {
          controls.stop();
          release();
        },
      };
    };

    const stops = (): Stops => {
      const pad = Number.parseFloat(getComputedStyle(track).paddingLeft) || 0;
      const origin = track.getBoundingClientRect().left + track.clientLeft - track.scrollLeft;
      const offsets = [...track.children]
        .map((child) => child.getBoundingClientRect())
        .filter((box) => box.width > 0)
        .map((box) => box.left - origin - pad);
      return restStops(offsets, maxScroll(track));
    };

    pressRef.current = (direction) => {
      const pad = Number.parseFloat(getComputedStyle(track).paddingLeft) || 0;
      // Chained presses go on from where the glide is going, not from where
      // it happens to be.
      const from = glide?.goal ?? track.scrollLeft;
      glideTo(arrowTarget(from, direction, track.clientWidth - pad, stops()));
    };

    // --- The reveal (#487).
    let shown = false;
    const unregister = registerRow(track, {
      goal: () => (glide?.reveal ? glide.goal : null),
      move: (left, walked, reach) => {
        const animated = revealGlides(walked, shown);
        shown = true;
        if (left === 0) {
          return;
        }
        const running = glide?.reveal ? glide.goal : null;
        const target = Math.min(
          Math.max((running ?? track.scrollLeft) + left, 0),
          maxScroll(track),
        );
        if (!animated) {
          stopGlide();
          track.scrollLeft = target;
          return;
        }
        if (running !== null) {
          stopGlide();
          track.scrollLeft = glideFrom(track.scrollLeft, target, reach);
        }
        glideTo(target, true);
      },
    });

    // --- The drag.
    let drag: Drag = IDLE;
    let pointer = -1;
    let swallowing: { clear: () => void } | null = null;

    // The click that follows a drag is the drag's own, even when it ends over
    // the card it began on, so it never reaches a card or the cut-off press.
    const swallowNextClick = () => {
      swallowing?.clear();
      const swallow = (event: Event) => {
        event.stopPropagation();
        event.preventDefault();
        clear();
      };
      const timer = window.setTimeout(() => clear(), CLICK_AFTER_DRAG_MS);
      const clear = () => {
        window.clearTimeout(timer);
        window.removeEventListener("click", swallow, true);
        swallowing = null;
      };
      window.addEventListener("click", swallow, true);
      swallowing = { clear };
    };

    const finish = (event: PointerEvent) => {
      if (event.pointerId !== pointer) {
        return;
      }
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      if (track.hasPointerCapture(pointer)) {
        track.releasePointerCapture(pointer);
      }
      delete wrapper.dataset.dragging;
      const ended = dragEnd(
        drag,
        { t: event.timeStamp, scrollLeft: track.scrollLeft },
        stops(),
      );
      drag = IDLE;
      pointer = -1;
      if (ended.dragged) {
        swallowNextClick();
        if (ended.settleAt !== null) {
          glideTo(ended.settleAt);
        }
      }
    };

    const onUp = (event: PointerEvent) => finish(event);

    function onMove(event: PointerEvent) {
      if (event.pointerId !== pointer) {
        return;
      }
      // Released outside the window before the track held the pointer: the
      // button is up and its pointerup never came.
      if (event.buttons === 0) {
        finish(event);
        return;
      }
      const moved = dragMove(
        drag,
        { x: event.clientX, y: event.clientY, t: event.timeStamp },
        maxScroll(track),
      );
      drag = moved.drag;
      if (moved.capture) {
        track.setPointerCapture(event.pointerId);
        wrapper.dataset.dragging = "true";
        getSelection()?.removeAllRanges();
      }
      if (moved.scrollLeft !== null) {
        track.scrollLeft = moved.scrollLeft;
      }
    }

    const onDown = (event: PointerEvent) => {
      stopGlide();
      swallowing?.clear();
      drag = dragPress(event, {
        x: event.clientX,
        y: event.clientY,
        scrollLeft: track.scrollLeft,
      });
      if (drag.phase !== "pressed") {
        return;
      }
      pointer = event.pointerId;
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onUp);
    };

    // Posters are images and a card may be a link: the browser's own drag of
    // either would end the pointer's stream before ours began.
    const onDragStart = (event: Event) => event.preventDefault();

    // --- The wheel.
    const onWheel = (event: WheelEvent) => {
      const by = wheelScroll(event, track.clientWidth);
      if (by === null || maxScroll(track) === 0) {
        return;
      }
      event.preventDefault();
      stopGlide();
      track.scrollLeft += by;
    };

    const observer = new ResizeObserver(measure);
    observer.observe(track);
    const mutations = new MutationObserver(measure);
    mutations.observe(track, { childList: true });
    track.addEventListener("scroll", measure, { passive: true });
    track.addEventListener("pointerdown", onDown);
    track.addEventListener("dragstart", onDragStart);
    track.addEventListener("wheel", onWheel, { passive: false });
    window.addEventListener("resize", measure);
    measure();

    return () => {
      unregister();
      stopGlide();
      swallowing?.clear();
      if (pointer !== -1) {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onUp);
      }
      observer.disconnect();
      mutations.disconnect();
      track.removeEventListener("scroll", measure);
      track.removeEventListener("pointerdown", onDown);
      track.removeEventListener("dragstart", onDragStart);
      track.removeEventListener("wheel", onWheel);
      window.removeEventListener("resize", measure);
      measureRef.current = () => undefined;
      pressRef.current = () => undefined;
    };
  }, [wrapperRef, trackRef]);

  return { edges, press: (direction: "start" | "end") => pressRef.current(direction) };
}

function firstCard(track: HTMLElement): Element | null {
  for (const child of track.children) {
    if (child.getBoundingClientRect().width > 0) {
      return child;
    }
  }
  return null;
}
