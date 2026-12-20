import { animate, motion, useMotionValue, type MotionStyle } from "motion/react";
import {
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

import { catalogKey, declaredCatalogs, keyOf, type DeclaredCatalog } from "../../core/browse";
import { explain } from "../../core/errors";
import { addonLabel, featuredRow } from "../../core/home";
import {
  MARQUEE_HERO_SLIDES,
  continueRowHeroTarget,
  continueRowLanding,
  heroDisplayFor,
  heroMode,
  heroRotatesInMode,
  heroTransitionOnFocus,
  heroWatchIntent,
  homeRowRegionId,
  homeUsesPageLayout,
  linedUpAbove,
  marqueeHomeEmptyState,
  shouldReturnToRotatingHero,
  topHomeRowId,
  wideCardNote,
  type HeroFocusTarget,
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
import { progressOf, resumable } from "../../core/library";
import type { LookHintTarget } from "../../core/lookHint";
import { homeRailItems, offersSeeAll, rowGridUnplayable } from "../../core/rowGrid";
import { useInputModality } from "../../core/react/useInputModality";
import { Button } from "../../kit/Button";
import { CardCaption } from "../../kit/CardCaption";
import { useCalmMotion } from "../../kit/controlsFocus";
import { Hero } from "../../kit/Hero";
import { Icon } from "../../kit/icons";
import { panel } from "../../kit/motion";
import { Poster } from "../../kit/Poster";
import { RowHeader } from "../../kit/RowHeader";
import { WideCard } from "../../kit/WideCard";
import { useShell } from "../context";
import { firstFocusable } from "../layout";
import { useLookHints } from "../useLookHints";
import { focusAndReveal } from "../reveal";
import { Carousel } from "../carousel/Carousel";
import { useContinueOpener, useRowGridOpener } from "./MarqueeRowGrid";
import { useMarqueeTitleOpener as useTitleOpener } from "./MarqueeScreens";
import { MarqueeSeeAllCard, MarqueeSeeAllLink } from "./MarqueeSeeAll";
import {
  clampRowsScrollTop,
  followingRowsViewportHeight,
  marqueeUnitPx,
  navigationRowsShiftFromPage,
  navigationScrollTopFromPage,
  pageScrollTopFromNavigation,
} from "./frame";

/** A node's horizontal span, for lining a focused card up with a row above it. */
function rectOf(node: Element | null): { x: number; w: number } {
  const box = node?.getBoundingClientRect();
  return { x: box?.left ?? 0, w: box?.width ?? 0 };
}

/**
 * Marquee Home (`01.jpg`–`03.jpg`, `docs/design-system.md` §8):
 * - Rotating Featured hero with Watch now + Details + HeroTicks, transitioning
 *   to Following focus when focus moves into Continue watching or Catalog rows.
 * - Continue watching WideCards with Title wordmark (`logo`), UP NEXT, and
 *   `addon_disabled` / `addon_removed` unplayable marks.
 * - Catalog Poster rows, plus Host empty and error states.
 */
export function MarqueeHome() {
  const { snapshot, chosenDestination, choose, home, take, setBaseIntentHandler, unplayable } =
    useShell();
  const { openTitle } = useTitleOpener();
  const openEntry = useContinueOpener();
  const openGrid = useRowGridOpener();
  const look = useLookHints();
  const calm = useCalmMotion();
  const { rows, answered, paged } = useSyncExternalStore(home.subscribe, home.getSnapshot);

  const root = useRef<HTMLElement | null>(null);
  const rowsScroll = useRef<HTMLDivElement | null>(null);
  const rowNodes = useRef(new Map<string, HTMLElement>());
  const scrollAnim = useRef<{ stop: () => void } | null>(null);
  const shiftAnim = useRef<{ stop: () => void } | null>(null);
  const rowsShiftMv = useMotionValue(1);
  const watchNowButton = useRef<HTMLButtonElement | null>(null);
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
  const featuredMetas = useMemo(
    () => (featured?.metas ?? []).slice(0, MARQUEE_HERO_SLIDES),
    [featured],
  );
  const featuredDeclared =
    featuredKey !== null && catalogs.some((catalog) => catalogKey(catalog) === featuredKey);
  const heroPending = featuredKey !== null && featuredDeclared && !answered.has(featuredKey);
  const hasFeatured = featuredMetas.length > 0;
  const hasHeroStage = hasFeatured || heroPending || snapshot === null;

  const activeIndex = clampItem(programme.index, featuredMetas.length);
  const rotatingItem = featuredMetas[activeIndex] ?? null;
  const currentHeroMode = heroMode(modality, hasFeatured, focusTarget);
  const rotating = heroRotatesInMode(featuredMetas.length, currentHeroMode, programme.held);
  const progress = featureProgress(programme);

  const prevLayoutRef = useRef<{ page: boolean; heroMode: MarqueeHeroMode }>({
    page: isPageLayout,
    heroMode: currentHeroMode,
  });

  const continueWatching = snapshot?.continueWatching ?? [];
  const hasContinue = continueWatching.length > 0;
  const empty = marqueeHomeEmptyState(snapshot, catalogs.length);

  // Reset the rotating programme when the Featured catalog itself changes.
  useEffect(() => {
    setProgramme(FEATURE_START);
  }, [featuredKey, featuredMetas[0]?.id]);

  useEffect(() => {
    if (!rotating) {
      return;
    }
    const timer = window.setInterval(() => {
      setProgramme((current) => featureElapse(current, featuredMetas.length, FEATURE_CLOCK_MS));
    }, FEATURE_CLOCK_MS);
    return () => window.clearInterval(timer);
  }, [rotating, featuredMetas.length]);

  // Pressing Up from this row returns focus to the rotating hero's Watch now.
  const firstFocusableRowId = topHomeRowId({ continueWatching, rows: visibleRows });

  useEffect(() => {
    const clear = setBaseIntentHandler((intent) => {
      const active = document.activeElement;
      const activeRegion =
        active instanceof HTMLElement ? active.closest("[data-region]") : null;
      const activeRowId = activeRegion?.getAttribute("data-region") ?? null;
      const continueRow = rowNodes.current.get("home-continue");
      const landing = continueRowLanding({
        intent,
        activeRowId,
        continueWatching,
        rows: visibleRows,
        linedUp: linedUpAbove(
          rectOf(active),
          Array.from(
            continueRow?.querySelectorAll<HTMLElement>(
              "[data-focusable]:not([disabled]):not([data-focus-shortcut])",
            ) ?? [],
            rectOf,
          ),
        ),
      });
      if (landing) {
        markNavigation();
        focusAndReveal(
          landing.kind === "entry"
            ? continueRow?.querySelector<HTMLElement>(".mq-wide-card:not([disabled])")
            : continueRow?.querySelector<HTMLElement>(".mq-see-all-card"),
        );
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
  }, [continueWatching, currentHeroMode, firstFocusableRowId, setBaseIntentHandler, visibleRows]);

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
    const following = currentHeroMode === "following" || (hasFeatured && hasCardFocus);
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
  }, [calm, currentHeroMode, hasFeatured, hasHeroStage, isPageLayout, rowsShiftMv]);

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
    const targetTop = clampRowsScrollTop({
      focusedRowId,
      rowOffsetTop: focusedRowId ? (rowNodes.current.get(focusedRowId)?.offsetTop ?? 0) : 0,
      scrollHeight: port.scrollHeight,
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

  useLayoutEffect(() => {
    if (!pendingHeroFocus.current) {
      return;
    }
    if (currentHeroMode !== "rotating" || !hasFeatured) {
      pendingHeroFocus.current = false;
      return;
    }
    if (!watchNowButton.current) {
      return;
    }
    pendingHeroFocus.current = false;
    focusAndReveal(watchNowButton.current);
  }, [currentHeroMode, hasFeatured]);

  const hasContent =
    empty !== null ||
    hasFeatured ||
    continueWatching.length > 0 ||
    visibleRows.some((row) => row.metas.length > 0 || row.failure !== null);

  useEffect(() => {
    if (chosenDestination || focusedAtLaunch.current || !hasContent || heroPending) {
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
    rotatingItem,
    target: focusTarget,
    continueWatching,
    rows: visibleRows,
  });

  const jumpTo = useCallback(
    (index: number) => {
      setProgramme((current) => featureJump(current, featuredMetas.length, index));
    },
    [featuredMetas.length],
  );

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
    if (ended.direction !== null && featuredMetas.length > 1) {
      const direction = ended.direction;
      setProgramme((current) => featureStepThrough(current, featuredMetas.length, direction));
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

  const watchedFilmKeys = useMemo(() => {
    const set = new Set<string>();
    for (const entry of snapshot?.watchProgress ?? []) {
      if (entry.watched && entry.title.type === "movie") {
        set.add(`${entry.title.type}:${entry.title.id}`);
      }
    }
    return set;
  }, [snapshot?.watchProgress]);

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

  const cardFocusProps = (
    rowId: string,
    target: LookHintTarget,
    heroTarget: HeroFocusTarget | null,
  ) => ({
    onFocus: (event: React.FocusEvent<HTMLElement>) => {
      look.rest("focus", target);
      focusInRow(event.currentTarget, rowId, heroTarget);
    },
    onBlur: () => look.left("focus"),
    onPointerEnter: () => look.rest("pointer", target),
    onPointerLeave: () => look.left("pointer"),
  });

  // *See all* is the row's own control: the hero keeps to the row's last card.
  const seeAllFocusProps = (rowId: string, heroTarget: HeroFocusTarget | null) => ({
    onFocus: (event: React.FocusEvent<HTMLElement>) =>
      focusInRow(event.currentTarget, rowId, heroTarget),
  });

  const continueHeroTarget = continueRowHeroTarget(continueWatching);
  const openContinueGrid = () => openGrid({ kind: "continue" }, "Continue watching");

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
          data-active-slide={rotatingItem?.id}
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
            backdrop={display.backdrop}
            poster={display.poster}
            meta={display.meta}
            synopsis={display.synopsis}
            actions={
              rotatingItem && featured ? (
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
                      const intent = heroWatchIntent(
                        rotatingItem,
                        featured.addon,
                        continueWatching,
                      );
                      if (intent.kind === "resume") {
                        void take(intent.action);
                      } else {
                        openTitle(intent.addon, intent.preview);
                      }
                    }}
                  >
                    Watch now
                  </Button>
                  <Button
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
                    onClick={() => openTitle(featured.addon, rotatingItem)}
                  >
                    Details
                  </Button>
                </>
              ) : undefined
            }
            ticks={
              featuredMetas.length > 1
                ? {
                    count: featuredMetas.length,
                    active: activeIndex,
                    progress,
                    labels: featuredMetas.map((item) => `Show ${item.name}`),
                    onSelect: jumpTo,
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
          }
        }}
      >
        {hasContinue ? (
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
                {...seeAllFocusProps("home-continue", continueHeroTarget)}
                row="Continue watching"
                data-testid="see-all-link-continue"
                onOpen={openContinueGrid}
              />
            </div>
            <Carousel as="ul" className="mq-row-track mq-row-track--wide">
              {continueWatching.map((entry) => {
                const playable = resumable(entry);
                const hintTarget: LookHintTarget = {
                  addon: entry.title.addon,
                  type: entry.title.type,
                  id: entry.title.id,
                };
                return (
                  <li key={`${entry.title.type}/${entry.video.id}`} className="mq-home-wide-item">
                    <WideCard
                      {...cardFocusProps(
                        "home-continue",
                        hintTarget,
                        playable ? { kind: "continue", entry } : null,
                      )}
                      name={entry.title.name}
                      backdrop={entry.title.background ?? null}
                      still={entry.video.thumbnail ?? null}
                      logo={entry.title.logo ?? null}
                      progress={progressOf(entry)}
                      upNext={entry.upNext}
                      unplayable={entry.unplayable?.reason ?? null}
                      data-testid={`resume-${entry.video.id}`}
                      onClick={playable ? () => openEntry(entry) : undefined}
                    />
                    <CardCaption title={entry.title.name} note={wideCardNote(entry)} />
                  </li>
                );
              })}
              <li key="see-all" className="mq-home-wide-item">
                <MarqueeSeeAllCard
                  {...seeAllFocusProps("home-continue", continueHeroTarget)}
                  shape="wide"
                  after={continueWatching.length}
                  row="Continue watching"
                  data-testid="see-all-card-continue"
                  onOpen={openContinueGrid}
                />
              </li>
            </Carousel>
          </section>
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
          const isAnswered = answered.has(key);
          const source = addonLabel(snapshot, row.addon);
          const items = homeRailItems(row, paged.has(key));
          const rowRegionId = homeRowRegionId(key);
          const rowTitle = `${row.name} (${source})`;
          const lastItem = items.at(-1);
          const seeAllProps = seeAllFocusProps(
            rowRegionId,
            lastItem ? { kind: "catalog", addon: row.addon, meta: lastItem } : null,
          );
          const openRow = () => openGrid({ kind: "home", rowKey: key, name: row.name }, row.name);
          return (
            <section
              key={key}
              ref={attachRow(rowRegionId)}
              className="mq-home-row"
              data-testid={`home-row-${key}`}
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
                    data-testid={`see-all-link-${key}`}
                    onOpen={openRow}
                  />
                ) : null}
              </div>
              {items.length > 0 ? (
                <Carousel as="ul" className="mq-row-track mq-row-track--poster">
                  {items.map((meta) => (
                    <li key={meta.id} className="mq-home-poster-item">
                      <Poster
                        {...cardFocusProps(
                          rowRegionId,
                          { addon: row.addon, type: meta.type, id: meta.id },
                          { kind: "catalog", addon: row.addon, meta },
                        )}
                        name={meta.name}
                        poster={meta.poster}
                        watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
                        unplayable={rowGridUnplayable(
                          { kind: "catalog", addon: row.addon, metas: items },
                          snapshot,
                          unplayable,
                          meta.id,
                        )}
                        data-testid={`card-${row.addon}-${meta.id}`}
                        onClick={() => openTitle(row.addon, meta)}
                      />
                    </li>
                  ))}
                  <li key="see-all" className="mq-home-poster-item">
                    <MarqueeSeeAllCard
                      {...seeAllProps}
                      shape="poster"
                      after={items.length}
                      row={rowTitle}
                      data-testid={`see-all-card-${key}`}
                      onOpen={openRow}
                    />
                  </li>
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
                  {isAnswered
                    ? "The Addon answered with no Titles in this Catalog."
                    : "Reading Catalog…"}
                </p>
              ) : null}
            </section>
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
