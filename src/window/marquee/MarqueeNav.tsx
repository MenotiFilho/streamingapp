import { useEffect, useRef, useState } from "react";

import { formatNavClock, railHeldByPointer, railShouldExpand } from "../../core/homeHero";
import { useInputModality } from "../../core/react/useInputModality";
import { NavRail } from "../../kit/NavRail";
import type { Destination } from "../navigation";

/** Refresh the rail's foot clock without acting as a high-frequency timer. */
function useNow(): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 30_000);
    return () => window.clearInterval(timer);
  }, []);
  return now;
}

export type MarqueeNavProps = {
  active: Destination;
  onChoose: (destination: Destination) => void;
};

/**
 * The Marquee navigation rail wrapper: owns the `rail` spatial-focus region,
 * tracks hover and ADR-0037 navigation-focus expansion, and passes the current
 * clock into the `NavRail` kit primitive.
 */
export function MarqueeNav({ active, onChoose }: MarqueeNavProps) {
  const now = useNow();
  const modality = useInputModality();
  const region = useRef<HTMLDivElement | null>(null);
  const modalityRef = useRef(modality);
  const pendingTab = useRef(false);
  const [hovered, setHovered] = useState(false);
  const [focusedInRail, setFocusedInRail] = useState(false);
  const [keyboardFocusInRail, setKeyboardFocusInRail] = useState(false);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Tab") {
        pendingTab.current = true;
      }
    };
    const onPointerDown = () => {
      pendingTab.current = false;
      setKeyboardFocusInRail(false);
    };
    const onFocusIn = () => {
      pendingTab.current = false;
    };
    document.addEventListener("keydown", onKeyDown, true);
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("focusin", onFocusIn);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("focusin", onFocusIn);
    };
  }, []);

  // The pointer holds the rail open from its collapsed strip, tracked on the
  // page: the region itself passes clicks through to the content beneath.
  useEffect(() => {
    const track = (x: number | null) =>
      setHovered((held) =>
        railHeldByPointer({
          held,
          x,
          strip: region.current?.getBoundingClientRect().width ?? 0,
          modality: modalityRef.current,
        }),
      );
    const onMove = (event: PointerEvent) => {
      // A drag that crosses the strip belongs to what it started on.
      if (event.pointerType === "touch" || event.buttons !== 0) {
        return;
      }
      // Under a Level the rail is inert, and so is its strip.
      track(region.current?.closest("[inert]") ? null : event.clientX);
    };
    const onLeave = () => track(null);
    document.addEventListener("pointermove", onMove);
    document.documentElement.addEventListener("pointerleave", onLeave);
    return () => {
      document.removeEventListener("pointermove", onMove);
      document.documentElement.removeEventListener("pointerleave", onLeave);
    };
  }, []);

  // Navigation modality lets go of a hover; it does not hold the rail.
  useEffect(() => {
    modalityRef.current = modality;
    if (modality !== "pointer") {
      setHovered(false);
    }
  }, [modality]);

  // Catch modality switching to navigation while a rail item already holds focus.
  useEffect(() => {
    const activeElement = document.activeElement;
    const inside = activeElement instanceof Node && Boolean(region.current?.contains(activeElement));
    setFocusedInRail(inside);
    if (!inside) {
      setKeyboardFocusInRail(false);
    }
  }, [modality]);

  const expanded = railShouldExpand({
    hovered,
    focusedInRail,
    modality,
    keyboardFocus: keyboardFocusInRail,
  });

  return (
    <div
      ref={region}
      className="mq-nav-region"
      data-region="rail"
      data-kind="rail"
      data-label="Destinations"
      onFocus={() => {
        const fromTab = pendingTab.current;
        setFocusedInRail(true);
        setKeyboardFocusInRail((held) => fromTab || held);
      }}
      onKeyDown={(event) => {
        if (event.key.startsWith("Arrow")) {
          setFocusedInRail(true);
        }
      }}
      onBlur={(event) => {
        const next = event.relatedTarget as Node | null;
        if (!next || !event.currentTarget.contains(next)) {
          setFocusedInRail(false);
          setKeyboardFocusInRail(false);
        }
      }}
    >
      <NavRail
        expanded={expanded}
        active={active}
        clock={formatNavClock(now)}
        onSelect={onChoose}
      />
    </div>
  );
}
