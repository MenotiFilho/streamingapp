import { AnimatePresence, motion, usePresence } from "motion/react";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  useContext,
} from "react";

import type { Intent } from "../../core/input";
import { inputModality } from "../../core/inputModality";
import { useReducedMotion } from "../../core/react/useReducedMotion";
import { fade, panel } from "../../kit/motion";
import { firstFocusable } from "../layout";
import type { Destination, ShellLevel } from "../navigation";
import { focusAndReveal } from "../reveal";
import { toggleFullscreen, useFullscreen } from "../useFullscreen";
import { useSpatialFocus } from "../useSpatialFocus";
import { WindowChrome } from "../WindowChrome";
import {
  LEVEL_PUSH_PX,
  MARQUEE_RULES,
  POPOVER_RISE_PX,
  destinationTransition,
  isSettingsLeaf,
  levelPushed,
  levelRises,
  rootBack,
} from "./frame";
import { BackTrapContext, type BackTrap } from "../backTrap";
import { useDevice } from "../device";
import { ScreenCovered } from "../context";
import type { ProfileEntry } from "../../kit/NavRail";
import { MarqueeNav } from "./MarqueeNav";

export type MarqueeFrameProps = {
  destination: Destination;
  onChooseDestination: (destination: Destination) => void;
  screen: ReactNode;
  levels: readonly ShellLevel[];
  /** Back while a Level is open; at a page's root the frame answers it. */
  onBack: () => void;
  onBaseIntent?: (intent: Intent) => boolean;
  dock?: ReactNode;
  /** The rail's *Switch profile*, where there is another profile. */
  switchProfile?: ProfileEntry;
};

function MarqueeScreenLayer({
  destination,
  children,
}: {
  destination: Destination;
  children: ReactNode;
}) {
  const [present, safeToRemove] = usePresence();
  const covered = useContext(ScreenCovered);
  return (
    <motion.div
      className="mq-screen-layer"
      data-page={destination}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={destinationTransition()}
      aria-hidden={present ? undefined : true}
      inert={present ? undefined : true}
      onAnimationComplete={() => {
        if (!present) {
          safeToRemove();
        }
      }}
    >
      <ScreenCovered.Provider value={covered || !present}>{children}</ScreenCovered.Provider>
    </motion.div>
  );
}

function MarqueeScreenStack({
  destination,
  children,
}: {
  destination: Destination;
  children: ReactNode;
}) {
  return (
    <div
      className="mq-screen-stack"
      data-region="screen"
      data-kind="branch"
      data-label="the content"
    >
      <AnimatePresence initial={false}>
        <MarqueeScreenLayer key={destination} destination={destination}>
          {children}
        </MarqueeScreenLayer>
      </AnimatePresence>
    </div>
  );
}

function MarqueeLevelShell({
  level,
  hidden,
  underPlayer,
  chrome,
  attach,
}: {
  level: ShellLevel;
  hidden: boolean;
  underPlayer: boolean;
  chrome: boolean;
  attach: (node: HTMLDivElement | null) => void;
}) {
  const [present, safeToRemove] = usePresence();
  const reducedMotion = useReducedMotion();
  const pushed = levelPushed(level.kind);
  const rises = levelRises(level.kind);
  const node = useRef<HTMLDivElement | null>(null);
  const setRef = useCallback(
    (element: HTMLDivElement | null) => {
      node.current = element;
      attach(element);
    },
    [attach],
  );

  useEffect(() => {
    if (present) {
      return;
    }
    const active = document.activeElement;
    if (active instanceof HTMLElement && node.current?.contains(active)) {
      active.blur();
    }
  }, [present]);

  return (
    <motion.div
      ref={setRef}
      className="mq-level-shell"
      data-level-id={level.id}
      data-level={level.name}
      data-level-kind={level.kind}
      data-under-player={underPlayer ? "true" : undefined}
      data-region={`level:${level.id}`}
      data-kind="branch"
      data-label={level.name}
      aria-hidden={!present || hidden ? true : undefined}
      inert={!present || hidden ? true : undefined}
      initial={
        reducedMotion
          ? { opacity: 0 }
          : pushed
            ? { opacity: 0, x: LEVEL_PUSH_PX }
            : rises
              ? { opacity: 0, y: POPOVER_RISE_PX }
              : false
      }
      animate={
        underPlayer
          ? { opacity: 0 }
          : reducedMotion
            ? { opacity: 1 }
            : pushed
              ? { opacity: 1, x: 0 }
              : rises
                ? { opacity: 1, y: 0 }
                : undefined
      }
      exit={
        reducedMotion
          ? { opacity: 0 }
          : pushed
            ? { opacity: 0, x: LEVEL_PUSH_PX }
            : rises
              ? { opacity: 0, y: POPOVER_RISE_PX }
              : { opacity: 0 }
      }
      transition={
        underPlayer
          ? { duration: 0 }
          : pushed || rises
            ? reducedMotion
              ? fade()
              : panel()
            : { duration: 0 }
      }
      onAnimationComplete={() => {
        if (!present) {
          safeToRemove();
        }
      }}
    >
      {level.payload.render()}
      {chrome && present ? <WindowChrome /> : null}
    </motion.div>
  );
}

/**
 * The Marquee window frame: the collapsible side rail, the base screen beside
 * it, any pushed overlay levels stacked above, and the WindowChrome top band.
 */
export function MarqueeFrame({
  destination,
  onChooseDestination,
  screen,
  levels,
  onBack,
  onBaseIntent,
  dock = null,
  switchProfile,
}: MarqueeFrameProps) {
  const frame = useRef<HTMLDivElement | null>(null);
  const base = useRef<HTMLDivElement | null>(null);
  const levelNodes = useRef(new Map<string, HTMLDivElement>());
  const firstDestination = useRef(true);
  const top = levels[levels.length - 1] ?? null;
  const playerIndex = levels.findIndex((level) => level.kind === "player");
  const takeover = playerIndex >= 0;
  const topIndex = levels.length - 1;
  const docked = Boolean(dock);
  const settingsLeaf = isSettingsLeaf(top);
  const navInteractive = levels.length === 0 || settingsLeaf;
  const { supported } = useFullscreen();
  const { leave } = useDevice();

  useEffect(() => {
    if (!supported) {
      return;
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "F11" || event.repeat) {
        return;
      }
      event.preventDefault();
      void toggleFullscreen();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [supported]);

  const attachLevel = useCallback((node: HTMLDivElement | null) => {
    const id = node?.dataset.levelId;
    if (id && node) {
      levelNodes.current.set(id, node);
    }
  }, []);

  const activeRoot = () => {
    if (levels.length === 0 || settingsLeaf || docked) {
      return frame.current;
    }
    const level = levels[levels.length - 1];
    if (level) {
      return levelNodes.current.get(level.id) ?? null;
    }
    return base.current;
  };

  const railItem = useCallback(
    (of: Destination) =>
      frame.current?.querySelector<HTMLElement>(`[data-destination="${of}"][data-focusable]`),
    [],
  );

  const backTraps = useRef<BackTrap[]>([]);
  const holdBack = useCallback((trap: BackTrap) => {
    backTraps.current.push(trap);
    return () => {
      backTraps.current = backTraps.current.filter((held) => held !== trap);
    };
  }, []);

  const back = () => {
    if ([...backTraps.current].reverse().some((trap) => trap())) {
      return;
    }
    if (levels.length > 0) {
      onBack();
      return;
    }
    // The page's own step first: an open menu, Settings' way up.
    if (onBaseIntent?.("back")) {
      return;
    }
    const step = rootBack({
      destination,
      onRail: Boolean(document.activeElement?.closest('[data-region="rail"]')),
      focusShown: inputModality() === "navigation",
    });
    if (step === "rail") {
      focusAndReveal(railItem(destination));
    } else if (step === "home") {
      // A press on the rail's own item, so Home is entered as a choice is (#447).
      railItem("home")?.click();
    } else {
      leave?.();
    }
  };

  const { enterPage } = useSpatialFocus({
    root: activeRoot,
    levelKey: `${top ? `level:${top.id}` : `base:${destination}`}${docked ? ":dock" : ""}`,
    onBack: back,
    onIntent: top?.payload.onIntent ?? onBaseIntent,
    rules: levels.length === 0 || settingsLeaf ? MARQUEE_RULES : undefined,
  });

  const restoreDestinationFocus = useCallback(() => {
    if (firstDestination.current) {
      firstDestination.current = false;
      return;
    }
    focusAndReveal(railItem(destination));
  }, [destination, railItem]);

  useLayoutEffect(() => {
    restoreDestinationFocus();
  }, [restoreDestinationFocus]);

  /** A destination chosen on the rail whose page has not taken focus yet. */
  const entering = useRef<{ destination: Destination; item: Element } | null>(null);
  const [entryRequest, setEntryRequest] = useState(0);

  const chooseFromRail = useCallback(
    (next: Destination) => {
      const item = railItem(next);
      // The chosen item holds focus until the page has something to take it.
      focusAndReveal(item);
      entering.current = item ? { destination: next, item } : null;
      setEntryRequest((count) => count + 1);
      onChooseDestination(next);
    },
    [onChooseDestination, railItem],
  );

  const enterRef = useRef(enterPage);
  enterRef.current = enterPage;

  // A page may still be reading its content: watch for it, and give up as soon
  // as the person does something else, so nothing takes focus from them.
  useLayoutEffect(() => {
    const pending = entering.current;
    const root = frame.current;
    if (!pending || !root) {
      return;
    }
    const observer = new MutationObserver(() => attempt());
    const stop = () => {
      observer.disconnect();
      document.removeEventListener("focusin", onFocusIn);
      document.removeEventListener("pointerdown", giveUp, true);
    };
    const giveUp = () => {
      entering.current = null;
      stop();
    };
    const onFocusIn = (event: FocusEvent) => {
      if (event.target !== pending.item) {
        giveUp();
      }
    };
    const attempt = () => {
      if (entering.current !== pending) {
        return;
      }
      if (document.activeElement !== pending.item) {
        giveUp();
        return;
      }
      const page = root.querySelector<HTMLElement>(
        `[data-page="${pending.destination}"]:not([inert])`,
      );
      if (page && enterRef.current(page)) {
        giveUp();
      }
    };

    attempt();
    if (entering.current === pending) {
      observer.observe(root, {
        subtree: true,
        childList: true,
        attributeFilter: ["disabled", "inert"],
      });
      document.addEventListener("focusin", onFocusIn);
      document.addEventListener("pointerdown", giveUp, true);
    }
    return stop;
  }, [entryRequest]);

  const previousDocked = useRef(false);
  const previousTop = useRef<string | null>(null);
  useLayoutEffect(() => {
    const id = top?.id ?? null;
    const arrived =
      docked && id !== null && (!previousDocked.current || id !== previousTop.current);
    previousDocked.current = docked;
    previousTop.current = id;
    if (!arrived) {
      return;
    }
    const node = levelNodes.current.get(id);
    const active = document.activeElement;
    if (!node || (active instanceof HTMLElement && node.contains(active))) {
      return;
    }
    focusAndReveal(firstFocusable(node));
  }, [docked, top?.id]);

  return (
    <BackTrapContext.Provider value={holdBack}>
      <div
        ref={frame}
        className="mq-frame"
        data-testid="shell-frame"
        data-reveal="center"
        data-region="frame"
        data-kind="branch"
        data-label="the window"
      >
        <div
          className="mq-nav-slot"
          inert={navInteractive ? undefined : true}
          aria-hidden={navInteractive ? undefined : true}
        >
          <MarqueeNav
            active={destination}
            onChoose={chooseFromRail}
            switchProfile={switchProfile}
          />
        </div>

        <div
          ref={base}
          className="mq-base"
          data-region="shell"
          data-kind="branch"
          data-label="the shell"
          data-takeover={takeover ? "true" : undefined}
          aria-hidden={levels.length > 0 ? true : undefined}
          inert={levels.length > 0 ? true : undefined}
        >
          <main className="mq-stage">
            <ScreenCovered.Provider value={levels.length > 0}>
              <MarqueeScreenStack destination={destination}>{screen}</MarqueeScreenStack>
            </ScreenCovered.Provider>
          </main>
          {levels.length === 0 ? <WindowChrome /> : null}
        </div>

        <AnimatePresence initial={false}>
          {levels.map((level, index) => (
            <MarqueeLevelShell
              key={level.id}
              level={level}
              hidden={index < topIndex}
              underPlayer={playerIndex >= 0 && index < playerIndex}
              // A menu is not a screen: Up from its first item stays in it (#457).
              chrome={index === topIndex && !takeover && level.kind !== "popover"}
              attach={attachLevel}
            />
          ))}
        </AnimatePresence>

        {dock}
      </div>
    </BackTrapContext.Provider>
  );
}
