import { AnimatePresence, motion } from "motion/react";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type ReactNode,
  type WheelEvent,
} from "react";

import { answeredTitle } from "../../core/answers";
import { CoverPicture, coveredBottom } from "../../core/coverPicture";
import { AUTOPLAY_SWITCH_LABEL, VOLUME_MAX, autoplayOn } from "../../core/controls";
import { missingStreamVideo, opensPicker, plainEnd, autoplayView } from "../../core/autoplay";
import { seriesAction, seriesRef } from "../../core/episodes";
import type { ActionError } from "../../core/errors";
import { isTypingTarget, playerKey, type Intent } from "../../core/input";
import {
  marqueeEpisodeCode,
  marqueeTopBarFacts,
  marqueeTopBarSubtitle,
  nextPlayerStop,
  osdPinned,
  previewBucket,
  type MarqueePlayerStop,
} from "../../core/osd";
import { hasControl, menuOffered } from "../../core/playerControls";
import { useMissingStream } from "../../core/react/useMissingStream";
import { usePlaybackView } from "../../core/react/usePlaybackView";
import { usePreview } from "../../core/react/usePreview";
import { useReducedMotion } from "../../core/react/useReducedMotion";
import { useStallShown } from "../../core/react/useStallShown";
import { playingName } from "../../core/playback";
import { chapterName, marqueeChaptersPanel } from "../../core/playerPanels";
import { SEEK_STEP_SECONDS } from "../../core/seek";
import type { Session } from "../../core/session";
import {
  offersNextEpisode,
  transportControls,
  type TransportControl,
  type TransportControlId,
} from "../../core/transportControls";
import type { Action } from "../../core/wire";
import { Button } from "../../kit/Button";
import { Opening } from "../../kit/Opening";
import { PlayerControls, type PlayerControlId } from "../../kit/PlayerControls";
import { PlayerTopBar } from "../../kit/PlayerTopBar";
import { SeekBar, type SeekHold } from "../../kit/SeekBar";
import { Spinner } from "../../kit/Spinner";
import { StillWatchingCard } from "../../kit/StillWatchingCard";
import { Switch } from "../../kit/Switch";
import { UpNextCard } from "../../kit/UpNextCard";
import { fade, panel } from "../../kit/motion";
import { openingPhase } from "../../kit/openingPhase";
import type { PlayerMenuId } from "../../kit/playerMenus";
import { seekable } from "../../kit/seekMath";
import { useShell } from "../context";
import { episodesMenuVisible } from "../episodesMenu";
import { FOCUSABLE } from "../layout";
import { Refusal } from "../Refusal";
import { usePreviewData } from "../rehearsal/previewData";
import { focusAndReveal } from "../reveal";
import { onPadRelease } from "../useGamepad";
import { leaveFullscreen, useFullscreen } from "../useFullscreen";
import { useOsdVisibility } from "../useOsdVisibility";
import { POPOVER_RISE_PX } from "./frame";
import { marqueePanelId, marqueePanelLevel, type MarqueePanelName } from "./MarqueePlayerPanels";
import { MarqueeStreamsLoader } from "./MarqueeStreams";
import "./player.css";

const VOLUME_STEP = 5;

const NEXT_EPISODE: Action = { type: "next_episode" };

/** One per Session, so a player that remounts queues behind the one before it. */
const covers = new WeakMap<Session, CoverPicture>();

function coverOf(session: Session): CoverPicture {
  let cover = covers.get(session);
  if (!cover) {
    // `ask`, not `take`: nobody pressed anything, so no alert is cleared or raised.
    cover = new CoverPicture((bottom) => session.ask({ type: "cover_picture", bottom }));
    covers.set(session, cover);
  }
  return cover;
}

function stopOf(element: Element | null): MarqueePlayerStop {
  const stop =
    element instanceof HTMLElement
      ? element.closest<HTMLElement>("[data-player-stop]")?.dataset.playerStop
      : undefined;
  return stop === "picture" || stop === "top" || stop === "seek" ? stop : "strip";
}

function usable(element: HTMLElement | null, cluster: HTMLElement | null): element is HTMLElement {
  return Boolean(
    element &&
      element.isConnected &&
      element.matches(FOCUSABLE) &&
      (!cluster || cluster.contains(element)),
  );
}

function isPanelMenuId(value: string): value is MarqueePanelName {
  return (
    value === "picture" ||
    value === "audio-subtitles" ||
    value === "streams" ||
    value === "episodes" ||
    value === "speed" ||
    value === "chapters" ||
    value === "details"
  );
}

/**
 * The Marquee `in_window` player (`07.jpg`–`13.jpg`, `08b.jpg`–`08f.jpg`):
 * mpv owns the video surface behind a transparent OSD layer.
 */
export function MarqueePlayer() {
  const { session, snapshot, take, ask, popover, pop, push, remove, back, setIntentHandler } =
    useShell();
  const previewMode = usePreviewData();
  const { fullscreen, supported: fullscreenSupported, toggle: toggleFullscreen } = useFullscreen();
  const playback = snapshot?.playback ?? null;
  const [refusal, setRefusal] = useState<ActionError | null>(null);
  const [steppingNext, setSteppingNext] = useState(false);
  const [wheelVolume, setWheelVolume] = useState<number | null>(null);
  const [previewSettled, setPreviewSettled] = useState(() => playback?.state !== "opening");
  const [pointSeconds, setPointSeconds] = useState<number | null>(null);

  const root = useRef<HTMLElement | null>(null);
  const cardWrap = useRef<HTMLElement | null>(null);
  const pictureButton = useRef<HTMLButtonElement | null>(null);
  const strip = useRef<HTMLDivElement | null>(null);
  const endedActions = useRef<HTMLDivElement | null>(null);
  const seekWrap = useRef<HTMLDivElement | null>(null);
  const top = useRef<HTMLDivElement | null>(null);

  const rememberedStrip = useRef<HTMLElement | null>(null);
  const rememberedSeek = useRef<HTMLElement | null>(null);
  const rememberedTop = useRef<HTMLElement | null>(null);
  const pendingStop = useRef<Exclude<MarqueePlayerStop, "picture"> | null>(null);
  const steppingRef = useRef(false);
  const seekHold = useRef<SeekHold>(null);
  const sawOpening = useRef(false);
  const initialFocused = useRef(false);
  const wheel = useRef<{ level: number | null; timer: ReturnType<typeof setTimeout> | null }>({
    level: null,
    timer: null,
  });

  useEffect(
    () => () => {
      if (wheel.current.timer !== null) {
        clearTimeout(wheel.current.timer);
      }
    },
    [],
  );

  useEffect(() => {
    const published = playback?.volume ?? null;
    if (
      wheelVolume !== null &&
      published !== null &&
      Math.abs(published - wheelVolume) < 0.5
    ) {
      setWheelVolume(null);
    }
  }, [playback?.volume, wheelVolume]);

  useEffect(() => {
    const state = playback?.state;
    if (state === "opening") {
      sawOpening.current = true;
      setPreviewSettled(false);
      return;
    }
    if (state === "playing" && sawOpening.current) {
      const timer = setTimeout(() => {
        sawOpening.current = false;
        setPreviewSettled(true);
      }, 600);
      return () => clearTimeout(timer);
    }
    sawOpening.current = false;
    setPreviewSettled(true);
  }, [playback?.state]);

  const pendingAutoplay = autoplayView({ autoplay: playback?.autoplay ?? null }, 0);
  const counting =
    pendingAutoplay.kind === "countdown" || pendingAutoplay.kind === "still_watching";

  const latestPicker = useRef({ snapshot, popover });
  latestPicker.current = { snapshot, popover };
  const onPlayerLevel = () =>
    root.current !== null &&
    root.current.isConnected &&
    !root.current.closest("[inert]") &&
    latestPicker.current.popover === null;

  useMissingStream(
    pendingAutoplay,
    (previous, now) => opensPicker(previous, now) && onPlayerLevel(),
    ({ next }) => {
      const nowPlaying = latestPicker.current.snapshot?.playback.nowPlaying ?? null;
      if (nowPlaying === null) {
        return;
      }
      void ask(seriesAction(seriesRef(latestPicker.current.snapshot, nowPlaying))).then(
        ({ response, error }) => {
          const title = error ? null : answeredTitle(response);
          if (title === null || !onPlayerLevel()) {
            return;
          }
          const id = push({
            name: "Streams",
            kind: "overlay",
            payload: {
              render: () => (
                <MarqueeStreamsLoader
                  title={title}
                  video={missingStreamVideo(title, next)}
                  onOpened={() => remove(id)}
                />
              ),
            },
          });
        },
      );
    },
  );

  const { visible, cursorVisible, wake, putAway } = useOsdVisibility({
    pinned: osdPinned({ popoverOpen: popover !== null, autoplay: pendingAutoplay }),
    // The ended Stream's Next episode is drawn in the OSD and nowhere else.
    holdsUp: () => endedActions.current !== null,
    // Parking the focus is nobody's keyboard move: it rings nothing.
    onHide: () => focusAndReveal(pictureButton.current, { ring: false }),
  });

  const view = usePlaybackView(session, visible || counting);
  const stallUp = useStallShown(playback?.stalled ?? false);
  // No stream to key stills by is no still asked for.
  const stills = playback && hasControl(playback, "seek_preview");
  const preview = usePreview(stills ? (view?.streamKey ?? null) : null, ask);
  const volumeOffered = playback !== null && hasControl(playback, "volume");

  useEffect(
    () =>
      onPadRelease((intent) => {
        if (intent === "left" || intent === "right") {
          seekHold.current?.release(intent === "left" ? -1 : 1);
        }
      }),
    [],
  );
  // A hold belongs to the Stream it began on.
  const streamKey = view?.streamKey ?? null;
  useEffect(() => () => seekHold.current?.drop(), [streamKey]);

  const canControl = view?.controllable ?? false;
  const canTransport = view?.transportable ?? false;
  const canSeek = canTransport && seekable(view?.duration ?? null);

  // The Host is told what the controls cover, so subtitles stay above them
  // (#432). Uncovered at mount, which also follows a reload, and at unmount.
  const cover = coverOf(session);
  const [, setViewport] = useState("");
  useEffect(() => {
    const resized = () => setViewport(`${window.innerWidth}x${window.innerHeight}`);
    window.addEventListener("resize", resized);
    cover.say(0, "");
    return () => {
      window.removeEventListener("resize", resized);
      cover.say(0, "");
    };
  }, [cover]);
  useEffect(() => {
    const state = playback?.state;
    const covering =
      visible &&
      playback?.picture === "in_window" &&
      (state === "opening" || state === "playing" || state === "paused");
    const top = covering ? (seekWrap.current?.getBoundingClientRect().top ?? null) : null;
    cover.say(
      coveredBottom(top, window.innerHeight),
      `${view?.streamKey ?? ""}|${state === "opening"}`,
    );
  });

  const focusStop = useCallback((stop: Exclude<MarqueePlayerStop, "picture">): boolean => {
    const cluster =
      stop === "strip"
        ? (strip.current ?? endedActions.current ?? cardWrap.current)
        : stop === "seek"
          ? seekWrap.current
          : top.current;
    const remembered =
      stop === "strip"
        ? rememberedStrip.current
        : stop === "seek"
          ? rememberedSeek.current
          : rememberedTop.current;
    const preferred =
      stop === "strip"
        ? (cluster?.querySelector<HTMLElement>(
            'button[aria-label="Pause"], button[aria-label="Play"]',
          ) ?? null)
        : null;

    for (const candidate of [remembered, preferred]) {
      if (usable(candidate, cluster)) {
        focusAndReveal(candidate);
        return true;
      }
    }

    const first = cluster?.querySelector<HTMLElement>(FOCUSABLE) ?? null;
    if (!first) {
      return false;
    }
    focusAndReveal(first);
    return true;
  }, []);

  // Focus starts on Play/Pause when the OSD mounts in a transportable state (`07.jpg`).
  useEffect(() => {
    if (initialFocused.current || !visible || counting || popover !== null || !canTransport) {
      return;
    }
    if (focusStop("strip")) {
      initialFocused.current = true;
    }
  }, [canTransport, counting, focusStop, popover, visible]);

  // Focus lands on Cancel (Up next) or Keep watching (Still watching?) when the card appears.
  useEffect(() => {
    if (!counting || popover !== null || root.current?.closest("[inert]")) {
      return;
    }
    const label = pendingAutoplay.kind === "countdown" ? "Cancel" : "Keep watching";
    const target = Array.from(
      cardWrap.current?.querySelectorAll<HTMLButtonElement>("button") ?? [],
    ).find((button) => button.textContent?.trim() === label);
    if (target) {
      focusAndReveal(target);
    }
  }, [counting, pendingAutoplay.kind, popover]);

  useEffect(() => {
    if (!visible) {
      rememberedStrip.current = null;
      rememberedSeek.current = null;
      rememberedTop.current = null;
      return;
    }

    const onFocusIn = (event: FocusEvent) => {
      const target = event.target;
      if (!(target instanceof HTMLElement)) {
        return;
      }
      if (
        strip.current?.contains(target) ||
        endedActions.current?.contains(target) ||
        cardWrap.current?.contains(target)
      ) {
        rememberedStrip.current = target;
      } else if (seekWrap.current?.contains(target)) {
        rememberedSeek.current = target;
      } else if (top.current?.contains(target)) {
        rememberedTop.current = target;
      }
    };

    document.addEventListener("focusin", onFocusIn);
    return () => document.removeEventListener("focusin", onFocusIn);
  }, [visible]);

  useEffect(() => {
    const stop = pendingStop.current;
    if (!stop) {
      return;
    }
    pendingStop.current = null;
    focusStop(stop);
  });

  const stepNextEpisode = useCallback(async () => {
    if (steppingRef.current) {
      return;
    }
    steppingRef.current = true;
    setRefusal(null);
    setSteppingNext(true);
    try {
      const { error } = await ask(NEXT_EPISODE);
      if (error) {
        setRefusal(error);
      }
    } finally {
      steppingRef.current = false;
      setSteppingNext(false);
    }
  }, [ask]);

  const nudgeVolume = useCallback(
    (delta: number) => {
      if (!view) {
        return;
      }
      const current = wheel.current.level ?? view.volume.level;
      const next = Math.min(VOLUME_MAX, Math.max(0, Math.round(current + delta)));
      wheel.current.level = next;
      setWheelVolume(next);
      if (wheel.current.timer !== null) {
        clearTimeout(wheel.current.timer);
      }
      wheel.current.timer = setTimeout(() => {
        const level = wheel.current.level;
        wheel.current.level = null;
        wheel.current.timer = null;
        if (level !== null) {
          void take({ type: "set_volume", level });
        }
      }, 80);
    },
    [take, view],
  );

  // A press is a distance, as the on-screen buttons send it, and is sent at
  // once. A hold only moves the bar's playhead, which seeks once when let go.
  const seekByPad = (direction: -1 | 1, repeats: number) => {
    if (repeats > 0) {
      seekHold.current?.repeat(direction, repeats);
      return;
    }
    seekHold.current?.press(direction);
    void take({ type: "seek", target: { kind: "by", seconds: direction * SEEK_STEP_SECONDS } });
  };

  const handleIntent = (intent: Intent, repeats = 0): boolean => {
    if (intent === "volume_up" || intent === "volume_down") {
      wake("key");
      if (!canControl || !volumeOffered) {
        return false;
      }
      nudgeVolume(intent === "volume_up" ? VOLUME_STEP : -VOLUME_STEP);
      return true;
    }

    if (intent === "previous_chapter" || intent === "next_chapter") {
      if (!canTransport || !playback || playback.chapters.length === 0) {
        return false;
      }
      wake("key");
      const steps = marqueeChaptersPanel(playback);
      const disabled = intent === "next_chapter" ? steps.nextDisabled : steps.previousDisabled;
      // Where the Chapters panel offers no step, neither does the pad.
      if (!disabled) {
        void take({ type: intent });
      }
      return true;
    }

    if (intent !== "up" && intent !== "down" && intent !== "left" && intent !== "right") {
      return false;
    }

    wake("key");

    if (intent === "left" || intent === "right") {
      // Gamepad Left/Right while SeekBar is focused steps playback; keyboard
      // arrows were already handled and prevented by SeekBar's own key handler.
      if (visible && stopOf(document.activeElement) === "seek" && canSeek) {
        seekByPad(intent === "left" ? -1 : 1, repeats);
        return true;
      }
      return false;
    }

    const here: MarqueePlayerStop = visible ? stopOf(document.activeElement) : "picture";
    const next = nextPlayerStop(here, intent, { canSeek, held: repeats > 0 });
    if (!next) {
      return true;
    }
    if (next === "picture") {
      putAway();
      return true;
    }
    if (!visible) {
      pendingStop.current = next;
      return true;
    }
    return focusStop(next);
  };

  useEffect(() => {
    setIntentHandler(handleIntent);
  });

  // Ahead of the shell's own key listener, which skips what was taken here.
  useEffect(() => {
    if (!fullscreenSupported) {
      return;
    }
    const onKeyDown = (event: KeyboardEvent) => {
      // A menu is a Level over the player; any other Level over it keeps its keys.
      const menuOpen = popover !== null;
      if (!menuOpen && !onPlayerLevel()) {
        return;
      }
      const press = playerKey(event, {
        typing: isTypingTarget(document.activeElement),
        menuOpen,
        cardUp: counting,
      });
      if (!press) {
        return;
      }
      event.preventDefault();
      if (event.repeat) {
        return;
      }
      if (press === "toggle_fullscreen") {
        void toggleFullscreen();
        return;
      }
      void leaveFullscreen().then((left) => {
        if (!left && onPlayerLevel()) {
          back();
        }
      });
    };
    document.addEventListener("keydown", onKeyDown, true);
    return () => document.removeEventListener("keydown", onKeyDown, true);
  });

  const handleMenu = useCallback(
    (menu: PlayerMenuId) => {
      if (menu === "fullscreen") {
        void toggleFullscreen();
        return;
      }
      if (!isPanelMenuId(menu)) {
        return;
      }
      const id = marqueePanelId(menu);
      if (popover === id) {
        pop();
        return;
      }
      if (popover !== null) {
        pop();
      }
      push(marqueePanelLevel(menu));
    },
    [pop, popover, push, toggleFullscreen],
  );

  const { point: pointPreview } = preview;
  const pointedBucket = useRef<number | null>(null);
  useEffect(() => {
    pointedBucket.current = null;
  }, [pointPreview]);
  const handlePoint = useCallback(
    (seconds: number | null) => {
      const whole = seconds === null ? null : Math.floor(seconds);
      setPointSeconds((current) => (current === whole ? current : whole));
      const bucket = seconds === null ? null : previewBucket(seconds);
      if (pointedBucket.current !== bucket) {
        pointedBucket.current = bucket;
        pointPreview(seconds);
      }
    },
    [pointPreview],
  );

  if (!playback || !view) {
    return null;
  }

  const allControls = transportControls(view);
  const controlOf = (id: TransportControlId): TransportControl =>
    allControls.find((held) => held.id === id)!;
  const rewind = controlOf("rewind");
  const playPauseControl = controlOf("playPause");
  const forward = controlOf("forward");
  const nextEpisode = controlOf("next");

  const stepping = steppingNext || nextEpisode.pending;
  const state = view.state;
  const picture = view.picture;
  const episodesMenu = episodesMenuVisible(playback);
  const showPreview =
    view.state === "opening" || (!previewSettled && Boolean(view.openingPreview?.art));
  const phase = openingPhase(playback);

  const takeAction = (action: Action) => {
    void take(action);
  };

  const openMenu: PlayerMenuId | null =
    popover?.startsWith("popover-") && isPanelMenuId(popover.slice("popover-".length))
      ? (popover.slice("popover-".length) as PlayerMenuId)
      : null;

  const availableMenus: PlayerMenuId[] = [
    "picture",
    "audio-subtitles",
    "streams",
    ...(episodesMenu ? (["episodes"] as const) : []),
    "speed",
    "chapters",
    "details",
    ...(fullscreenSupported ? (["fullscreen"] as const) : []),
  ];
  const offeredMenus = availableMenus.filter((menu) => menuOffered(playback, menu));

  const pendingControls: PlayerControlId[] = [
    ...(rewind.pending ? (["rewind"] as const) : []),
    ...(playPauseControl.pending ? (["playPause"] as const) : []),
    ...(forward.pending ? (["forward"] as const) : []),
    ...(stepping ? (["nextEpisode"] as const) : []),
  ];

  const subtitle = marqueeTopBarSubtitle(playback, snapshot?.watchProgress ?? []);
  const facts = marqueeTopBarFacts(playback.nowPlaying);
  const pointedChapter = pointSeconds !== null ? view.chapterAt(pointSeconds) : null;
  const pointedChapterName = pointedChapter ? chapterName(pointedChapter) : null;

  const onWheel = (event: WheelEvent<HTMLElement>) => {
    if (!canControl || !volumeOffered || event.deltaY === 0) {
      return;
    }
    nudgeVolume(event.deltaY < 0 ? VOLUME_STEP : -VOLUME_STEP);
  };

  return (
    <section
      ref={root}
      className="mq-player"
      aria-label="Playing"
      role="region"
      data-testid="shell-player"
      data-state={state}
      data-picture={picture}
      data-cursor={cursorVisible ? "visible" : "hidden"}
      data-osd={visible ? "visible" : "hidden"}
      data-region="player"
      data-kind="branch"
      data-label="Player"
      onWheel={onWheel}
    >
      <div
        className="mq-player-picture"
        data-testid="picture"
        data-picture={picture}
        data-state={state}
      >
        {previewMode && picture === "in_window" && !showPreview && view.openingPreview?.art ? (
          <div className="mq-player-still" data-testid="rehearsal-picture" aria-hidden="true">
            <img className="mq-player-still-art" src={view.openingPreview.art} alt="" />
            <span className="mq-player-still-scrim" />
          </div>
        ) : null}

        {canTransport ? (
          <button
            ref={pictureButton}
            type="button"
            className="mq-picture-toggle"
            data-testid="picture-toggle"
            data-focusable
            data-player-stop="picture"
            aria-label="Play or pause"
            onClick={() => takeAction({ type: "set_paused", paused: view.state === "playing" })}
          />
        ) : null}

        {showPreview && phase ? (
          <div
            className="mq-player-opening"
            data-testid="opening-preview"
            data-art={view.openingPreview?.art ? "true" : "false"}
          >
            {view.openingPreview?.art ? (
              <img
                className="mq-player-opening-art"
                data-testid="opening-preview-art"
                src={view.openingPreview.art}
                alt=""
              />
            ) : null}
            <span className="mq-player-opening-dim" aria-hidden="true" />
            <div className="mq-player-opening-center" data-testid="opening-stream">
              <Opening
                title={view.openingPreview?.title ?? view.title}
                logo={view.openingPreview?.logo ?? view.logo}
                logoReserve={view.logoReserve}
                phase={phase}
                detail={
                  state === "opening"
                    ? (view.torrentLine ?? `Opening ${playingName(view.nowPlaying)}…`)
                    : null
                }
              />
            </div>
          </div>
        ) : null}

        {stallUp ? (
          <div className="mq-player-stalled" data-testid="stall-card">
            <Spinner />
          </div>
        ) : null}

        {state === "ended" && plainEnd(view.autoplay) ? (
          <p className="mq-player-ended-note" data-testid="stream-ended">
            The Stream reached its end.
          </p>
        ) : null}
      </div>

      {view.autoplay.kind === "countdown" ? (
        <>
          <div className="mq-player-autoplay-scrim" aria-hidden="true" />
          <aside
            ref={cardWrap}
            className="mq-player-autoplay"
            data-testid="autoplay-card"
            data-region="autoplay-card"
            data-kind="row"
            data-label="Up next"
            data-player-stop="strip"
          >
            <UpNextCard
              episode={marqueeEpisodeCode(view.autoplay.next.episode)}
              name={view.autoplay.next.name}
              still={view.autoplay.next.still}
              secondsLeft={view.autoplay.digit}
              fraction={view.autoplay.fraction}
              pending={stepping}
              onPlayNow={() => void stepNextEpisode()}
              onCancel={() => takeAction({ type: "cancel_autoplay" })}
            />
          </aside>
        </>
      ) : view.autoplay.kind === "still_watching" ? (
        <>
          <div className="mq-player-still-dim" aria-hidden="true" />
          <aside
            ref={cardWrap}
            className="mq-player-autoplay"
            data-testid="autoplay-card"
            data-region="autoplay-card"
            data-kind="row"
            data-label="Still watching?"
            data-player-stop="strip"
          >
            <StillWatchingCard
              next={
                view.autoplay.next.name
                  ? `${marqueeEpisodeCode(view.autoplay.next.episode)} · ${view.autoplay.next.name}`
                  : marqueeEpisodeCode(view.autoplay.next.episode)
              }
              pending={stepping}
              onKeepWatching={() => void stepNextEpisode()}
              onStop={() => takeAction({ type: "stop_playback" })}
            />
          </aside>
        </>
      ) : null}

      {visible ? (
        <div className="mq-player-osd" data-testid="shell-osd">
          <div className="mq-player-bottom-scrim" aria-hidden="true" />

          <div
            ref={top}
            className="mq-player-top"
            data-region="osd-top"
            data-kind="row"
            data-label="Player top bar"
            data-player-stop="top"
          >
            <PlayerTopBar
              title={view.title}
              subtitle={subtitle}
              facts={facts}
              onBack={() => takeAction({ type: "stop_playback" })}
              onClose={() => takeAction({ type: "stop_playback" })}
            />
          </div>

          <div className="mq-player-bottom">
            <AnimatePresence initial={false}>
              {stepping ? (
                <OsdRise className="mq-player-waiting" role="status" data-testid="episode-loading">
                  Loading the next episode…
                </OsdRise>
              ) : null}
            </AnimatePresence>

            {refusal ? (
              <div className="mq-player-refusal">
                <Refusal error={refusal} testId="osd-refusal" />
              </div>
            ) : null}

            {canControl ? (
              <>
                <div
                  ref={seekWrap}
                  className="mq-player-seek"
                  data-region="osd-seek"
                  data-kind="row"
                  data-label="Seek bar"
                  data-player-stop="seek"
                >
                  <SeekBar
                    hold={seekHold}
                    position={view.position}
                    duration={view.duration}
                    buffered={playback.buffered}
                    chapters={view.chapters}
                    still={preview.still?.image ?? null}
                    chapterName={pointedChapterName}
                    disabled={!canTransport}
                    onPoint={handlePoint}
                    onCommit={(seconds) =>
                      takeAction({ type: "seek", target: { kind: "to", seconds } })
                    }
                  />
                </div>

                <div
                  ref={strip}
                  className="mq-player-strip"
                  data-region="osd-strip"
                  data-kind="row"
                  data-label="Player controls"
                  data-player-stop="strip"
                >
                  <PlayerControls
                    playing={view.state === "playing"}
                    volume={wheelVolume ?? view.volume.level}
                    volumeShown={volumeOffered}
                    muted={view.volume.muted}
                    disabled={!canTransport}
                    onPlayPause={() => takeAction(playPauseControl.action)}
                    onSeekBy={(seconds) =>
                      takeAction({ type: "seek", target: { kind: "by", seconds } })
                    }
                    onToggleMute={() =>
                      takeAction({ type: "set_muted", muted: !view.volume.muted })
                    }
                    onVolume={(level) => takeAction({ type: "set_volume", level })}
                    onNextEpisode={
                      offersNextEpisode(view) ? () => void stepNextEpisode() : undefined
                    }
                    nextEpisodeDisabled={nextEpisode.disabled || stepping}
                    menus={offeredMenus}
                    openMenu={openMenu}
                    fullscreen={fullscreen}
                    pending={pendingControls}
                    onMenu={handleMenu}
                  />
                </div>
              </>
            ) : null}

            {state === "ended" && plainEnd(view.autoplay) && !nextEpisode.disabled ? (
              <div
                ref={endedActions}
                className="mq-player-ended-actions"
                data-region="osd-ended"
                data-kind="row"
                data-label="Next episode"
                data-player-stop="strip"
              >
                <Button
                  kind="primary"
                  size="lg"
                  data-testid="next-episode-after-end"
                  disabled={stepping}
                  onClick={() => void stepNextEpisode()}
                >
                  Next episode
                </Button>
                {playback.episode ? (
                  <div className="mq-player-autoplay-toggle">
                    <span className="mq-player-autoplay-label">{AUTOPLAY_SWITCH_LABEL}</span>
                    <Switch
                      checked={autoplayOn(snapshot)}
                      label={AUTOPLAY_SWITCH_LABEL}
                      data-testid="autoplay-switch"
                      onChange={(autoplay) => void take({ type: "set_autoplay", autoplay })}
                    />
                  </div>
                ) : null}
              </div>
            ) : null}
          </div>
        </div>
      ) : null}
    </section>
  );
}

function OsdRise({
  className,
  children,
  ...rest
}: {
  className: string;
  children: ReactNode;
  role?: string;
  "data-testid"?: string;
}) {
  const reducedMotion = useReducedMotion();
  return (
    <motion.div
      className={className}
      initial={reducedMotion ? { opacity: 0 } : { opacity: 0, y: POPOVER_RISE_PX }}
      animate={reducedMotion ? { opacity: 1 } : { opacity: 1, y: 0 }}
      exit={reducedMotion ? { opacity: 0 } : { opacity: 0, y: POPOVER_RISE_PX }}
      transition={reducedMotion ? fade() : panel()}
      {...rest}
    >
      {children}
    </motion.div>
  );
}
