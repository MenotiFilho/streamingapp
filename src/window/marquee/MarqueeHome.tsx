import { logoReserve } from "../../core/logoReserve";
import { animate, motion, useMotionValue, type MotionStyle } from "motion/react";
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";

import { cardKey } from "../../core/cardMenu";
import {
  catalogKey,
  declaredCatalogs,
  keyOf,
  pageable,
  type DeclaredCatalog,
  type Row,
} from "../../core/browse";
import { explain } from "../../core/errors";
import { addonLabel, featuredRow } from "../../core/home";
import {
  continueRowHeroTarget,
  heroDisplayFor,
  heroSlideLogo,
  heroMode,
  heroPadStep,
  heroRotatesInMode,
  heroSlideTitle,
  heroSlides,
  heroTransitionOnFocus,
  heroWatchIntent,
  homeRowRegionId,
  homeUsesPageLayout,
  marqueeHomeEmptyState,
  resumeAction,
  shouldReturnToRotatingHero,
  topHomeRowId,
  wideCardNote,
  type HeroFocusTarget,
  type HeroSlideItem,
  type MarqueeHeroMode,
} from "../../core/homeHero";
import {
  FEATURE_CLOCK_MS,
  FEATURE_DRAG_IDLE,
  FEATURE_START,
  clampItem,
  featureDragBegin,
  featureDragClick,
  featureDragEnd,
  featureDragMove,
  featureElapse,
  featureHold,
  featureJump,
  featureProgress,
  featureRelease,
  featureStepThrough,
  type FeatureDrag,
  type FeatureProgramme,
} from "../../core/homeProgramme";
import { inputModality, markNavigation } from "../../core/inputModality";
import { progressOf } from "../../core/library";
import type { LookHintTarget } from "../../core/lookHint";
import { offersSeeAll } from "../../core/rowGrid";
import { pressMore, ROW_MORE_STEP, rowMore } from "../../core/rowMore";
import { watchedFilmKeysOf } from "../../core/title";
import type { ContinueEntry } from "../../core/wire";
import { useInputModality } from "../../core/react/useInputModality";
import { Button } from "../../kit/Button";
import { CardCaption } from "../../kit/CardCaption";
import { useCalmMotion } from "../../kit/controlsFocus";
import { Hero } from "../../kit/Hero";
import { Icon } from "../../kit/icons";
import { panel } from "../../kit/motion";
import { Poster } from "../../kit/Poster";
import { RowHeader } from "../../kit/RowHeader";
import { warmLogo } from "../../kit/logoArt";
import { WideCard } from "../../kit/WideCard";
import { useShell } from "../context";
import { firstFocusable } from "../layout";
import { useLookHints } from "../useLookHints";
import { focusAndReveal } from "../reveal";
import { Carousel } from "../carousel/Carousel";
import { useCardMenu } from "./MarqueeCardMenu";
import { useContinueOpener, useRowGridOpener } from "./MarqueeRowGrid";
import { useMarqueeTitleOpener as useTitleOpener } from "./MarqueeScreens";
import { MarqueeMoreCard, useMoreFocus } from "./MarqueeMore";
import { MarqueeSeeAllLink } from "./MarqueeSeeAll";
import {
  clampRowsScrollTop,
  followingRowsViewportHeight,
  marqueeUnitPx,
  navigationRowsShiftFromPage,
  navigationScrollTopFromPage,
  pageScrollTopFromNavigation,
  rowFades,
} from "./frame";

const NO_ENTRIES: ContinueEntry[] = [];

/** What Watch now resumes, or null when the slide's Title has to be opened. */
function resumeOf(slide: HeroSlideItem, continueWatching: readonly ContinueEntry[]) {
  if (slide.kind === "continue") {
    return resumeAction(slide.entry);
  }
  const intent = heroWatchIntent(slide.meta, slide.addon, continueWatching);
  return intent.kind === "resume" ? intent.action : null;
}

/**
 * Marquee Home (`01.jpg`–`03.jpg`, `docs/design-system.md` §8):
 * - Rotating hero, Continue watching first and then Featured (#512), with Watch
 *   now + Details + HeroTicks, transitioning to Following focus when focus moves
 *   into Continue watching or Catalog rows.
 * - Continue watching WideCards with Title wordmark (`logo`) and UP NEXT.
 * - Catalog Poster rows, plus Host empty and error states.
 */
export function MarqueeHome() {
  const { snapshot, session, chosenDestination, choose, home, take, setBaseIntentHandler } =
    useShell();
  const { openTitle } = useTitleOpener();
  const openEntry = useContinueOpener();
  const cardMenu = useCardMenu();
  const openGrid = useRowGridOpener();
  const look = useLookHints();
  const calm = useCalmMotion();
  const { rows, answered, paging, shown } = useSyncExternalStore(home.subscribe, home.getSnapshot);
  const synopses = useSyncExternalStore(
    session.heroSynopses.subscribe,
    session.heroSynopses.getSnapshot,
  );

  const root = useRef<HTMLElement | null>(null);
  const rowsScroll = useRef<HTMLDivElement | null>(null);
  const rowNodes = useRef(new Map<string, HTMLElement>());
  const scrollAnim = useRef<{ stop: () => void } | null>(null);
  const shiftAnim = useRef<{ stop: () => void } | null>(null);
  const rowsShiftMv = useMotionValue(1);
  const watchNowButton = useRef<HTMLButtonElement | null>(null);
  const detailsButton = useRef<HTMLButtonElement | null>(null);
  const focusedAtLaunch = useRef(false);
  const pendingHeroFocus = useRef(false);
  const drag = useRef<FeatureDrag>(FEATURE_DRAG_IDLE);
  const heroWidth = useRef(0);
  const homeScrollTopRef = useRef(0);
  const rowsScrollTopRef = useRef(0);
  const lastFocusedCardRef = useRef<{
    element: HTMLElement;
    rowId: string;
    heroTarget: HeroFocusTarget;
  } | null>(null);

  const modality = useInputModality();
  const isPageLayout = homeUsesPageLayout(modality);
  const [programme, setProgramme] = useState<FeatureProgramme>(FEATURE_START);
  const [focusTarget, setFocusTarget] = useState<HeroFocusTarget | null>(null);
  const [focusedRowId, setFocusedRowId] = useState<string | null>(null);

  const catalogs = useMemo<DeclaredCatalog[]>(() => declaredCatalogs(snapshot), [snapshot]);
  const catalogFingerprint = useMemo(
    () => catalogs.map((catalog) => catalogKey(catalog)).join("|"),
    [catalogs],
  );
  const declaredKeys = useMemo(
    () => new Set(catalogs.map((catalog) => catalogKey(catalog))),
    [catalogs],
  );
  const visibleRows = rows.filter((row) => declaredKeys.has(keyOf(row)));

  const featuredCatalog = snapshot?.featuredCatalog;
  const featuredKey = featuredCatalog
    ? keyOf({
        addon: featuredCatalog.addon,
        type: featuredCatalog.catalog.type,
        id: featuredCatalog.catalog.id,
      })
    : null;

  useEffect(() => {
    home.enter();
  }, [home]);

  useEffect(() => {
    home.sync(declaredCatalogs(snapshot), featuredKey);
  }, [home, catalogFingerprint, featuredKey]);

  const featured = featuredRow(snapshot, visibleRows);
  const featuredDeclared =
    featuredKey !== null && catalogs.some((catalog) => catalogKey(catalog) === featuredKey);
  const continueWatching = snapshot?.continueWatching ?? NO_ENTRIES;
  const slides = useMemo(
    () => (featuredDeclared ? heroSlides({ continueWatching, featured }) : []),
    [continueWatching, featured, featuredDeclared],
  );
  const heroPending = featuredKey !== null && featuredDeclared && !answered.has(featuredKey);
  const hasSlides = slides.length > 0;
  const hasHeroStage = hasSlides || heroPending || snapshot === null;

  const activeIndex = clampItem(programme.index, slides.length);
  const slide = slides[activeIndex] ?? null;
  const currentHeroMode = heroMode(modality, hasSlides, focusTarget);
  const rotating = heroRotatesInMode(slides.length, currentHeroMode, programme.held);
  const progress = featureProgress(programme);

  const prevLayoutRef = useRef<{ page: boolean; heroMode: MarqueeHeroMode }>({
    page: isPageLayout,
    heroMode: currentHeroMode,
  });

  const hasContinue = continueWatching.length > 0;
  const empty = marqueeHomeEmptyState(snapshot, catalogs.length);

  // The programme starts over when the Featured catalog or what the hero opens on
  // changes, and not when the Featured titles join Continue watching's.
  const opensOn = slides[0] ? heroSlideTitle(slides[0]) : null;
  useEffect(() => {
    setProgramme(FEATURE_START);
  }, [featuredKey, opensOn?.type, opensOn?.id]);

  useEffect(() => {
    if (!rotating) {
      return;
    }
    const timer = window.setInterval(() => {
      setProgramme((current) => featureElapse(current, slides.length, FEATURE_CLOCK_MS));
    }, FEATURE_CLOCK_MS);
    return () => window.clearInterval(timer);
  }, [rotating, slides.length]);

  const jumpTo = useCallback(
    (index: number) => {
      setProgramme((current) => featureJump(current, slides.length, index));
    },
    [slides.length],
  );

  const step = (direction: -1 | 1) =>
    setProgramme((current) => featureStepThrough(current, slides.length, direction));

  const openSlide = (shown: HeroSlideItem) =>
    shown.kind === "continue" ? openEntry(shown.entry) : openTitle(shown.addon, shown.meta);

  // Pressing Up from this row returns focus to the rotating hero's Watch now.
  const firstFocusableRowId = topHomeRowId({ continueWatching, rows: visibleRows });

  useEffect(() => {
    const clear = setBaseIntentHandler((intent) => {
      const active = document.activeElement;
      const activeRegion =
        active instanceof HTMLElement ? active.closest("[data-region]") : null;
      const activeRowId = activeRegion?.getAttribute("data-region") ?? null;
      if (currentHeroMode === "rotating") {
        const control =
          active === null
            ? null
            : active === watchNowButton.current
              ? "watch"
              : active === detailsButton.current
                ? "details"
                : null;
        const next =
          control && heroPadStep({ control, intent, index: activeIndex, count: slides.length });
        if (next === null) {
          return false;
        }
        markNavigation();
        jumpTo(next);
        return true;
      }
      if (intent !== "up" || currentHeroMode !== "following") {
        return false;
      }
      if (
        !shouldReturnToRotatingHero({
          mode: currentHeroMode,
          activeRowId,
          firstFocusableRowId,
        })
      ) {
        return false;
      }
      markNavigation();
      pendingHeroFocus.current = true;
      lastFocusedCardRef.current = null;
      setFocusedRowId(null);
      setFocusTarget((current) => heroTransitionOnFocus(current, { kind: "hero-action" }));
      return true;
    });
    return clear;
  }, [activeIndex, currentHeroMode, firstFocusableRowId, jumpTo, setBaseIntentHandler, slides.length]);

  const attachRow = useCallback((id: string) => (node: HTMLElement | null) => {
    if (node) {
      rowNodes.current.set(id, node);
    } else {
      rowNodes.current.delete(id);
    }
  }, []);

  // Keep scroll position seamless when switching between pointer page layout and
  // navigation following mode (#392).
  useLayoutEffect(() => {
    const prev = prevLayoutRef.current;
    prevLayoutRef.current = { page: isPageLayout, heroMode: currentHeroMode };
    if (prev.page === isPageLayout) {
      return;
    }

    const homeEl = root.current;
    const port = rowsScroll.current;
    const unitPx = marqueeUnitPx(window.innerWidth, window.innerHeight);

    if (isPageLayout) {
      scrollAnim.current?.stop();
      scrollAnim.current = null;
      shiftAnim.current?.stop();
      shiftAnim.current = null;
      const rowsShiftNow = calm
        ? prev.heroMode === "following"
          ? 0
          : 1
        : rowsShiftMv.get();
      const targetHomeTop = pageScrollTopFromNavigation({
        hasHeroStage,
        rowsScrollTop: rowsScrollTopRef.current,
        rowsShift: rowsShiftNow,
        unitPx,
      });
      rowsShiftMv.jump(1);
      if (port) {
        port.scrollTop = 0;
      }
      rowsScrollTopRef.current = 0;
      if (homeEl) {
        homeEl.scrollTop = targetHomeTop;
        homeScrollTopRef.current = homeEl.scrollTop;
      } else {
        homeScrollTopRef.current = targetHomeTop;
      }
      setFocusedRowId(null);
      setFocusTarget(null);
      return;
    }

    const active = document.activeElement;
    const card = lastFocusedCardRef.current;
    const hasCardFocus = Boolean(
      card &&
        active instanceof HTMLElement &&
        (active === card.element || card.element.contains(active)),
    );
    const following = currentHeroMode === "following" || (hasSlides && hasCardFocus);
    const prevHomeScrollTop = homeScrollTopRef.current;
    const seeded = navigationScrollTopFromPage({
      hasHeroStage,
      homeScrollTop: prevHomeScrollTop,
      following,
      unitPx,
    });
    const initialShift = navigationRowsShiftFromPage({
      hasHeroStage,
      homeScrollTop: prevHomeScrollTop,
      following,
      unitPx,
    });
    shiftAnim.current?.stop();
    shiftAnim.current = null;
    rowsShiftMv.jump(initialShift);
    if (homeEl) {
      homeEl.scrollTop = 0;
    }
    homeScrollTopRef.current = 0;
    if (port) {
      port.scrollTop = seeded;
      rowsScrollTopRef.current = port.scrollTop;
    } else {
      rowsScrollTopRef.current = seeded;
    }

    if (hasCardFocus && card) {
      setFocusedRowId(card.rowId);
      setFocusTarget(card.heroTarget);
    }
  }, [calm, currentHeroMode, hasSlides, hasHeroStage, isPageLayout, rowsShiftMv]);

  // A row that rises past where rows rest fades out before the rows viewport's
  // edge (#492). Opacity, not a mask: a mask over the scrolling port doubles the
  // frame time in WebKitGTK.
  const fadeRisenRows = useCallback(() => {
    const port = rowsScroll.current;
    if (!port) {
      return;
    }
    // The band is the port's top padding, and only under a hero.
    const band =
      hasHeroStage && !isPageLayout ? parseFloat(getComputedStyle(port).paddingTop) || 0 : 0;
    const nodes = [...rowNodes.current.values()];
    const places = nodes.map((node) => ({ top: node.offsetTop, said: node.style.opacity }));
    for (const { index, opacity } of rowFades(port.scrollTop, band, places)) {
      nodes[index]!.style.opacity = opacity;
    }
  }, [hasHeroStage, isPageLayout]);

  // Align the focused row's RowHeader to the top of the rows viewport (`y=480`)
  // in navigation modality so no previous row's captions peek in above it (`02.jpg`, `03.jpg`).
  useEffect(() => {
    const port = rowsScroll.current;
    if (!port || isPageLayout) {
      scrollAnim.current?.stop();
      scrollAnim.current = null;
      return;
    }
    const unitPx = marqueeUnitPx(window.innerWidth, window.innerHeight);
    const viewportHeight = followingRowsViewportHeight({
      hasHeroStage,
      homeHeight: root.current?.clientHeight ?? 0,
      portClientHeight: port.clientHeight,
      unitPx,
    });
    // Under a hero the port starts with a fade band above where a row rests.
    const band = hasHeroStage ? parseFloat(getComputedStyle(port).paddingTop) || 0 : 0;
    const row = focusedRowId ? rowNodes.current.get(focusedRowId) : undefined;
    const targetTop = clampRowsScrollTop({
      focusedRowId,
      rowOffsetTop: row ? row.offsetTop - band : 0,
      scrollHeight: port.scrollHeight - band,
      viewportHeight,
    });
    scrollAnim.current?.stop();
    if (calm) {
      port.scrollTop = targetTop;
      rowsScrollTopRef.current = port.scrollTop;
      return;
    }
    scrollAnim.current = animate(port.scrollTop, targetTop, {
      ...panel(),
      onUpdate: (value) => {
        port.scrollTop = value;
        rowsScrollTopRef.current = port.scrollTop;
      },
      onComplete: () => {
        scrollAnim.current = null;
        rowsScrollTopRef.current = port.scrollTop;
      },
    });
    return () => {
      scrollAnim.current?.stop();
      scrollAnim.current = null;
    };
  }, [calm, focusedRowId, hasHeroStage, isPageLayout]);

  // Rows that arrive or grow, and a change of layout, move no scroll.
  useLayoutEffect(fadeRisenRows, [fadeRisenRows, rows, shown, continueWatching.length]);

  useLayoutEffect(() => {
    if (!pendingHeroFocus.current) {
      return;
    }
    if (currentHeroMode !== "rotating" || !hasSlides) {
      pendingHeroFocus.current = false;
      return;
    }
    if (!watchNowButton.current) {
      return;
    }
    pendingHeroFocus.current = false;
    focusAndReveal(watchNowButton.current);
  }, [currentHeroMode, hasSlides]);

  const hasContent =
    empty !== null ||
    hasSlides ||
    continueWatching.length > 0 ||
    visibleRows.some((row) => row.metas.length > 0 || row.failure !== null);

  useEffect(() => {
    if (chosenDestination || focusedAtLaunch.current || !hasContent || (heroPending && !hasSlides)) {
      return;
    }
    const first =
      watchNowButton.current ?? (root.current ? firstFocusable(root.current) : null);
    if (!first) {
      return;
    }
    focusedAtLaunch.current = true;
    focusAndReveal(first);
  });

  const display = heroDisplayFor({
    mode: currentHeroMode,
    slide,
    target: focusTarget,
    continueWatching,
    rows: visibleRows,
    found: synopses,
  });

  // The hero turns on a clock: each slide's logo is there before its turn.
  useEffect(() => {
    slides.forEach((each) => warmLogo(heroSlideLogo(each)));
  }, [slides]);

  // Only the Title the rotating hero is on is asked for, never a row's card.
  useEffect(() => {
    if (slide && display?.mode === "rotating") {
      session.heroSynopses.want(slide, display.synopsis);
    }
  });

  const onHeroPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (currentHeroMode !== "rotating" || (event.pointerType === "mouse" && event.button !== 0)) {
      return;
    }
    heroWidth.current = event.currentTarget.getBoundingClientRect().width;
    drag.current = featureDragBegin(event.clientX, event.clientY, event.timeStamp);
    setProgramme(featureHold);
  };

  const onHeroPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const moved = featureDragMove(
      drag.current,
      event.clientX,
      event.clientY,
      event.timeStamp,
      heroWidth.current,
    );
    drag.current = moved.drag;
    if (moved.drag.axis === "across") {
      event.currentTarget.setPointerCapture?.(event.pointerId);
    }
  };

  const endHeroDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!drag.current.active) {
      return;
    }
    const ended = featureDragEnd(drag.current, heroWidth.current, event.timeStamp);
    drag.current = ended.drag;
    if (event.currentTarget.hasPointerCapture?.(event.pointerId)) {
      event.currentTarget.releasePointerCapture?.(event.pointerId);
    }
    if (ended.direction !== null && slides.length > 1) {
      step(ended.direction);
    }
    setProgramme(featureRelease);
  };

  const onHeroClickCapture = (event: ReactMouseEvent<HTMLDivElement>) => {
    const click = featureDragClick(drag.current, event.detail);
    drag.current = click.drag;
    if (!click.ours) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  };

  // Every Snapshot brings new arrays: the set is new only when what it holds is.
  const watched = [...watchedFilmKeysOf(snapshot?.watchProgress ?? [])].join("\n");
  const watchedFilmKeys = useMemo(() => new Set(watched.split("\n")), [watched]);

  /**
   * Focus arrived on a row's control: under navigation the row comes up and the
   * hero follows `heroTarget`. A card that cannot say what to show moves neither.
   */
  const focusInRow = (
    element: HTMLElement,
    rowId: string,
    heroTarget: HeroFocusTarget | null,
  ) => {
    if (!heroTarget) {
      lastFocusedCardRef.current = null;
      return;
    }
    lastFocusedCardRef.current = { element, rowId, heroTarget };
    if (inputModality() === "navigation") {
      setFocusedRowId(rowId);
      setFocusTarget((current) =>
        heroTransitionOnFocus(current, { kind: "row-card", target: heroTarget }),
      );
    }
  };

  const rowActions = useStableHandlers<RowActions>({
    focusCard: (element, rowId, target, heroTarget) => {
      look.rest("focus", target);
      focusInRow(element, rowId, heroTarget);
    },
    focusControl: focusInRow,
    rest: (target) => look.rest("pointer", target),
    left: (source) => look.left(source),
    openTitle: (addon, meta) => openTitle(addon, meta),
    openEntry: (entry) => openEntry(entry),
    openMenu: (entry, event) => cardMenu(entry).onContextMenu(event),
    openRow: (key, name) => openGrid({ kind: "home", rowKey: key, name }, name),
    openContinue: () => openGrid({ kind: "continue" }, "Continue watching"),
    more: (key, press) => home.more(key, press),
  });

  const rowsShift = currentHeroMode === "rotating" ? 1 : 0;

  useEffect(() => {
    shiftAnim.current?.stop();
    shiftAnim.current = null;
    if (!hasHeroStage || isPageLayout) {
      return;
    }
    if (calm) {
      rowsShiftMv.jump(rowsShift);
      return;
    }
    shiftAnim.current = animate(rowsShiftMv, rowsShift, panel());
    return () => {
      shiftAnim.current?.stop();
      shiftAnim.current = null;
    };
  }, [calm, hasHeroStage, isPageLayout, rowsShift, rowsShiftMv]);

  return (
    <section
      ref={root}
      className="mq-home"
      data-testid="home-screen"
      data-home-layout={isPageLayout ? "page" : "navigation"}
      data-reveal-axis={isPageLayout ? undefined : "x"}
      data-has-hero={hasHeroStage ? "true" : "false"}
      data-hero-mode={hasHeroStage ? currentHeroMode : undefined}
      onScroll={(event) => {
        if (isPageLayout) {
          homeScrollTopRef.current = event.currentTarget.scrollTop;
        }
      }}
    >
      <h1 className="mq-visually-hidden">Home</h1>

      {display ? (
        <div
          className="mq-home-hero"
          data-testid="marquee-hero"
          data-region="home-hero"
          data-kind="branch"
          data-label="Featured"
          data-active-slide={slide ? heroSlideTitle(slide).id : undefined}
          onPointerDown={onHeroPointerDown}
          onPointerMove={onHeroPointerMove}
          onPointerUp={endHeroDrag}
          onPointerCancel={endHeroDrag}
          onClickCapture={onHeroClickCapture}
        >
          <Hero
            mode={display.mode}
            titleKey={display.titleKey}
            name={display.name}
            logo={display.logo}
            logoReserve={display.logoReserve}
            backdrop={display.backdrop}
            poster={display.poster}
            smallDevice={snapshot?.preferences.ceilings !== undefined}
            meta={display.meta}
            synopsis={display.synopsis}
            actions={
              slide ? (
                <>
                  <Button
                    ref={watchNowButton}
                    kind="primary"
                    size="lg"
                    icon="play"
                    onFocus={() => {
                      lastFocusedCardRef.current = null;
                      setFocusedRowId(null);
                      setFocusTarget((current) =>
                        heroTransitionOnFocus(current, { kind: "hero-action" }),
                      );
                    }}
                    onClick={() => {
                      const resume = resumeOf(slide, continueWatching);
                      if (resume) {
                        void take(resume);
                      } else {
                        openSlide(slide);
                      }
                    }}
                  >
                    Watch now
                  </Button>
                  <Button
                    ref={detailsButton}
                    kind="secondary"
                    size="lg"
                    icon="info"
                    onFocus={() => {
                      lastFocusedCardRef.current = null;
                      setFocusedRowId(null);
                      setFocusTarget((current) =>
                        heroTransitionOnFocus(current, { kind: "hero-action" }),
                      );
                    }}
                    onClick={() => openSlide(slide)}
                  >
                    Details
                  </Button>
                </>
              ) : undefined
            }
            ticks={
              slides.length > 1
                ? {
                    count: slides.length,
                    active: activeIndex,
                    progress,
                    labels: slides.map(
                      (each) =>
                        `Show ${each.kind === "continue" ? each.entry.title.name : each.meta.name}`,
                    ),
                    onSelect: jumpTo,
                    onStep: step,
                  }
                : undefined
            }
          />
        </div>
      ) : hasHeroStage ? (
        <div
          className="mq-home-hero-placeholder"
          data-testid="marquee-hero-placeholder"
          role="status"
          aria-label="Loading featured titles"
        />
      ) : null}

      <motion.div
        ref={rowsScroll}
        className="mq-home-rows"
        style={
          hasHeroStage && !isPageLayout
            ? ({ "--mq-rows-shift": rowsShiftMv } as MotionStyle)
            : undefined
        }
        onScroll={(event) => {
          if (!isPageLayout) {
            rowsScrollTopRef.current = event.currentTarget.scrollTop;
            fadeRisenRows();
          }
        }}
      >
        {hasContinue ? (
          <HomeContinueRow
            entries={continueWatching}
            attachRow={attachRow}
            actions={rowActions}
          />
        ) : null}

        {empty ? (
          <div className="mq-empty-state" data-testid="home-empty">
            <span className="mq-empty-state-disc" aria-hidden="true">
              <Icon name="puzzle" className="mq-empty-state-icon" />
            </span>
            <h2 className="mq-type-heading mq-empty-state-title">{empty.title}</h2>
            <p className="mq-type-body mq-text-muted mq-empty-state-body">{empty.body}</p>
            <Button kind="primary" size="lg" onClick={() => choose("addons")}>
              Open Addons
            </Button>
          </div>
        ) : null}

        {visibleRows.map((row) => {
          const key = keyOf(row);
          return (
            <HomeCatalogRow
              key={key}
              row={row}
              rowKey={key}
              answered={answered.has(key)}
              reading={paging.has(key)}
              shown={shown.get(key) ?? ROW_MORE_STEP}
              source={addonLabel(snapshot, row.addon)}
              canPage={pageable(snapshot, row)}
              attachRow={attachRow}
              actions={rowActions}
              watchedFilmKeys={watchedFilmKeys}
            />
          );
        })}

        {snapshot === null ? (
          <p className="mq-home-waiting mq-type-caption mq-text-faint" role="status">
            Waiting for the Host…
          </p>
        ) : null}
      </motion.div>
    </section>
  );
}

/**
 * What a row asks of Home. One object for the life of the screen, so that a row
 * whose data did not change is not drawn again when focus moves.
 */
type RowActions = {
  focusCard: (
    element: HTMLElement,
    rowId: string,
    target: LookHintTarget,
    heroTarget: HeroFocusTarget | null,
  ) => void;
  /** *See all* and *More*: the row's own controls, which rest on no Title. */
  focusControl: (element: HTMLElement, rowId: string, heroTarget: HeroFocusTarget | null) => void;
  rest: (target: LookHintTarget) => void;
  left: (source: "focus" | "pointer") => void;
  openTitle: ReturnType<typeof useTitleOpener>["openTitle"];
  openEntry: (entry: ContinueEntry) => void;
  openMenu: (entry: ContinueEntry, event: ReactMouseEvent<HTMLElement>) => void;
  openRow: (key: string, name: string) => void;
  openContinue: () => void;
  more: (key: string, press: ReturnType<typeof pressMore>) => void;
};

/** `handlers` behind functions that never change and always reach the latest. */
function useStableHandlers<T extends { [name in keyof T]: (...args: never[]) => void }>(
  handlers: T,
): T {
  const latest = useRef(handlers);
  latest.current = handlers;
  const [stable] = useState(
    () =>
      Object.fromEntries(
        (Object.keys(handlers) as (keyof T)[]).map((name) => [
          name,
          (...args: never[]) => latest.current[name](...args),
        ]),
      ) as T,
  );
  return stable;
}

function cardFocusProps(
  actions: RowActions,
  rowId: string,
  target: LookHintTarget,
  heroTarget: HeroFocusTarget | null,
) {
  return {
    onFocus: (event: React.FocusEvent<HTMLElement>) =>
      actions.focusCard(event.currentTarget, rowId, target, heroTarget),
    onBlur: () => actions.left("focus"),
    onPointerEnter: () => actions.rest(target),
    onPointerLeave: () => actions.left("pointer"),
  };
}

const HomeContinueRow = memo(function HomeContinueRow({
  entries,
  attachRow,
  actions,
}: {
  entries: readonly ContinueEntry[];
  attachRow: (id: string) => (node: HTMLElement | null) => void;
  actions: RowActions;
}) {
  const heroTarget = continueRowHeroTarget(entries);
  return (
    <section
      ref={attachRow("home-continue")}
      className="mq-home-row mq-home-row--continue"
      data-testid="home-continue"
      data-region="home-continue"
      data-kind="row"
      data-label="Continue watching"
    >
      <div className="mq-home-row-head">
        <RowHeader title="Continue watching" />
        <MarqueeSeeAllLink
          onFocus={(event) =>
            actions.focusControl(event.currentTarget, "home-continue", heroTarget)
          }
          row="Continue watching"
          data-testid="see-all-link-continue"
          onOpen={actions.openContinue}
        />
      </div>
      <Carousel as="ul" className="mq-row-track mq-row-track--wide" data-card-list>
        {entries.map((entry) => (
          <li key={cardKey(entry.title)} className="mq-home-wide-item">
            <WideCard
              {...cardFocusProps(
                actions,
                "home-continue",
                { addon: entry.title.addon, type: entry.title.type, id: entry.title.id },
                { kind: "continue", entry },
              )}
              data-card-key={cardKey(entry.title)}
              onContextMenu={(event) => actions.openMenu(entry, event)}
              name={entry.title.name}
              backdrop={entry.title.background ?? null}
              still={entry.video.thumbnail ?? null}
              logo={entry.title.logo ?? null}
              logoReserve={logoReserve(entry.title.id, entry.video.id)}
              progress={progressOf(entry)}
              upNext={entry.upNext}
              data-testid={`resume-${entry.video.id}`}
              onClick={() => actions.openEntry(entry)}
            />
            <CardCaption note={wideCardNote(entry)} />
          </li>
        ))}
      </Carousel>
    </section>
  );
});

type HomeCatalogRowProps = {
  row: Row;
  rowKey: string;
  answered: boolean;
  reading: boolean;
  /** How many cards the row has been asked to show. */
  shown: number;
  source: string;
  canPage: boolean;
  attachRow: (id: string) => (node: HTMLElement | null) => void;
  actions: RowActions;
  watchedFilmKeys: ReadonlySet<string>;
};

/**
 * One Catalog row: its posters, and at its end the *More* card (#412). While
 * focus is on *More* the hero keeps to the row's last card, as it did for the
 * *See all* card before it; once the first new card takes focus, the hero
 * follows that one.
 */
const HomeCatalogRow = memo(function HomeCatalogRow({
  row,
  rowKey,
  answered,
  reading,
  shown,
  source,
  canPage,
  attachRow,
  actions,
  watchedFilmKeys,
}: HomeCatalogRowProps) {
  const reach = {
    held: row.metas.length,
    shown,
    done: row.done,
    pageable: canPage,
    reading,
    failed: row.failure !== null,
  };
  const more = rowMore(reach);
  const items = row.metas.slice(0, more.visible);
  const { rowRef, pressed } = useMoreFocus(more);
  const rowRegionId = homeRowRegionId(rowKey);
  const rowTitle = `${row.name} (${source})`;
  const lastItem = items.at(-1);
  const seeAllProps = {
    onFocus: (event: React.FocusEvent<HTMLElement>) =>
      actions.focusControl(
        event.currentTarget,
        rowRegionId,
        lastItem ? { kind: "catalog", addon: row.addon, meta: lastItem } : null,
      ),
  };
  return (
    <section
      ref={(node) => {
        rowRef.current = node;
        attachRow(rowRegionId)(node);
      }}
      className="mq-home-row"
      data-testid={`home-row-${rowKey}`}
      data-region={rowRegionId}
      data-kind="row"
      data-label={row.name}
    >
      <div className="mq-home-row-head">
        <RowHeader title={row.name} source={source} />
        {offersSeeAll(items.length) ? (
          <MarqueeSeeAllLink
            {...seeAllProps}
            row={rowTitle}
            data-testid={`see-all-link-${rowKey}`}
            onOpen={() => actions.openRow(rowKey, row.name)}
          />
        ) : null}
      </div>
      {items.length > 0 ? (
        <Carousel as="ul" className="mq-row-track mq-row-track--poster">
          {items.map((meta) => (
            <li key={meta.id} className="mq-home-poster-item">
              <Poster
                {...cardFocusProps(
                  actions,
                  rowRegionId,
                  { addon: row.addon, type: meta.type, id: meta.id },
                  { kind: "catalog", addon: row.addon, meta },
                )}
                name={meta.name}
                poster={meta.poster}
                logo={meta.logo}
                watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
                data-testid={`card-${row.addon}-${meta.id}`}
                onClick={() => actions.openTitle(row.addon, meta)}
              />
            </li>
          ))}
          {more.card ? (
            <li key="more" className="mq-home-poster-item">
              <MarqueeMoreCard
                {...seeAllProps}
                row={rowTitle}
                card={more.card}
                data-testid={`more-card-${rowKey}`}
                onPress={() => {
                  pressed(more.visible);
                  actions.more(rowKey, pressMore(reach));
                }}
              />
            </li>
          ) : null}
        </Carousel>
      ) : null}
      {row.failure ? (
        <div role="alert" className="mq-row-notice mq-row-notice--danger">
          <Icon name="triangle-alert" className="mq-row-notice-icon" />
          <div className="mq-row-notice-copy">
            <span className="mq-type-label">{`${source} did not answer`}</span>
            <span className="mq-type-caption mq-text-faint">{explain(row.failure)}</span>
          </div>
        </div>
      ) : row.metas.length === 0 ? (
        <p className="mq-row-status mq-type-caption mq-text-faint">
          {answered ? "The Addon answered with no Titles in this Catalog." : "Reading Catalog…"}
        </p>
      ) : null}
    </section>
  );
});
