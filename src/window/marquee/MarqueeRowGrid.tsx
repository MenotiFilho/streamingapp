import { logoReserve } from "../../core/logoReserve";
import { useCallback, useEffect, useMemo, useRef, useSyncExternalStore } from "react";

import { cardKey } from "../../core/cardMenu";
import { explain } from "../../core/errors";
import { progressOf } from "../../core/library";
import { levelPosterGridColumnsForViewport } from "../../core/marqueeLayout";
import {
  continueOpening,
  rowGridMore,
  rowGridView,
  type RowGridSource,
} from "../../core/rowGrid";
import { wideCardNote } from "../../core/homeHero";
import { yearOf } from "../../core/homeProgramme";
import { watchedFilmKeysOf } from "../../core/title";
import type { ContinueEntry, MetaPreview } from "../../core/wire";
import { AddonNotice } from "../../kit/AddonNotice";
import { CardCaption } from "../../kit/CardCaption";
import { IconButton } from "../../kit/IconButton";
import { Poster } from "../../kit/Poster";
import { ScreenTitle } from "../../kit/ScreenTitle";
import { Spinner } from "../../kit/Spinner";
import { WideCard } from "../../kit/WideCard";
import { useShell } from "../context";
import { focusAndReveal } from "../reveal";
import { lookHintHandlers, useLookHints } from "../useLookHints";
import { useCardMenu } from "./MarqueeCardMenu";
import { MarqueeGridPort } from "./MarqueeGridPort";
import { useMarqueeTitleOpener } from "./MarqueeTitle";
import "./browse.css";
import "./rowGrid.css";

/** Push a row's whole grid as a Level above the screen that holds the row. */
export function useRowGridOpener() {
  const { push } = useShell();
  return useCallback(
    (source: RowGridSource, title: string) => {
      push({
        name: `All of ${title}`,
        kind: "overlay",
        payload: { render: () => <MarqueeRowGrid source={source} /> },
      });
    },
    [push],
  );
}

/** Open a Continue watching entry's Title, as its row and its grid both do. */
export function useContinueOpener() {
  const { openTitle, openDiscoveredTitle } = useMarqueeTitleOpener();
  return useCallback(
    (entry: ContinueEntry) => {
      const { addon, preview } = continueOpening(entry);
      if (addon) {
        openTitle(addon, preview);
        return;
      }
      void openDiscoveredTitle(preview);
    },
    [openDiscoveredTitle, openTitle],
  );
}

/**
 * One row's *See all* (#391, `docs/design-system.md` §8): the row's name over
 * everything its store holds, in a grid as wide as the window. It reads the
 * row on every render and pages the row's own store, so what it reads is in the
 * row after Back.
 */
export function MarqueeRowGrid({ source }: { source: RowGridSource }) {
  const { snapshot, session, home, back } = useShell();
  const { openTitle, openDiscoveredTitle } = useMarqueeTitleOpener();
  const openEntry = useContinueOpener();
  const cardMenu = useCardMenu();
  const look = useLookHints();
  const homeRows = useSyncExternalStore(home.subscribe, home.getSnapshot);
  const feeds = useSyncExternalStore(session.feeds.subscribe, session.feeds.getSnapshot);
  const search = useSyncExternalStore(
    session.searchCatalogs.subscribe,
    session.searchCatalogs.getSnapshot,
  );

  const view = rowGridView(source, { snapshot, home: homeRows, feeds, search });
  const { cards } = view;
  // A Search grid names its cards as its row does.
  const captioned = source.kind.startsWith("search-");
  const more = () =>
    rowGridMore(source, { home, feeds: session.feeds, searchCatalogs: session.searchCatalogs });

  const watchedFilmKeys = useMemo(
    () => watchedFilmKeysOf(snapshot?.watchProgress ?? []),
    [snapshot?.watchProgress],
  );

  // The grid opens on its first card rather than on Back.
  const root = useRef<HTMLElement | null>(null);
  const focusedFirst = useRef(false);
  useEffect(() => {
    if (focusedFirst.current) {
      return;
    }
    const first = root.current?.querySelector<HTMLElement>("[data-grid-card]:not([disabled])");
    if (!first || first.closest("[inert]")) {
      return;
    }
    focusedFirst.current = true;
    focusAndReveal(first);
  });

  const openMeta = (meta: MetaPreview) => {
    if (cards.kind === "catalog") {
      openTitle(cards.addon, meta);
      return;
    }
    void openDiscoveredTitle(meta);
  };

  return (
    <section
      ref={root}
      className="mq-browse-screen mq-row-grid"
      data-testid="row-grid"
      data-region="row-grid"
      data-kind="branch"
      data-label={`All of ${view.title}`}
    >
      <div
        className="mq-row-grid-head"
        data-region="row-grid-head"
        data-kind="row"
        data-label="Row head"
      >
        <IconButton
          icon="arrow-left"
          kind="glass"
          size="sm"
          label="Back"
          data-testid="row-grid-back"
          onClick={back}
        />
        <ScreenTitle title={view.title} subtitle={view.subtitle ?? undefined} />
      </div>

      <MarqueeGridPort
        className="mq-browse-grid-port mq-row-grid-port"
        testId="row-grid-port"
        columns={levelPosterGridColumnsForViewport}
        count={view.count}
        page={view.paging.page}
        reading={view.paging.reading}
        onReach={more}
      >
        {view.loading ? (
          <div className="mq-browse-loading">
            <Spinner label="Reading the row…" />
          </div>
        ) : null}

        {cards.kind === "continue" ? (
          <ul
            className="mq-wide-grid"
            data-region="row-grid-cards"
            data-kind="grid"
            data-label={view.title}
            data-card-list
          >
            {cards.entries.map((entry) => (
              <li key={cardKey(entry.title)} className="mq-poster-grid-item">
                <WideCard
                  {...lookHintHandlers(look, {
                    addon: entry.title.addon,
                    type: entry.title.type,
                    id: entry.title.id,
                  })}
                  {...cardMenu(entry)}
                  data-grid-card
                  data-testid={`row-grid-resume-${entry.video.id}`}
                  name={entry.title.name}
                  backdrop={entry.title.background ?? null}
                  still={entry.video.thumbnail ?? null}
                  logo={entry.title.logo ?? null}
                  logoReserve={logoReserve(entry.title.id, entry.video.id)}
                  progress={progressOf(entry)}
                  upNext={entry.upNext}
                  onClick={() => openEntry(entry)}
                />
                <CardCaption note={wideCardNote(entry)} />
              </li>
            ))}
          </ul>
        ) : view.count > 0 ? (
          <ul
            className="mq-poster-grid"
            data-region="row-grid-cards"
            data-kind="grid"
            data-label={view.title}
          >
            {cards.metas.map((meta) => (
              <li key={meta.id} className="mq-poster-grid-item">
                <Poster
                  {...lookHintHandlers(look, {
                    addon: cards.kind === "catalog" ? cards.addon : null,
                    type: meta.type,
                    id: meta.id,
                  })}
                  className="mq-browse-card"
                  data-grid-card
                  data-testid={`row-grid-card-${meta.id}`}
                  name={meta.name}
                  poster={meta.poster}
                  logo={meta.logo}
                  watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
                  onClick={() => openMeta(meta)}
                />
                {captioned ? <CardCaption title={meta.name} note={yearOf(meta)} /> : null}
              </li>
            ))}
          </ul>
        ) : null}

        {view.note ? (
          <p className="mq-browse-inline-status mq-type-caption mq-text-faint">{view.note}</p>
        ) : null}

        {view.failure ? (
          <div className="mq-browse-notice-wrap" data-testid="row-grid-failure">
            <AddonNotice
              addon={view.answerer}
              reason={explain(view.failure)}
              pending={view.loading || view.paging.reading}
              retryLabel={view.retry ?? undefined}
              onRetry={view.retry ? more : undefined}
            />
          </div>
        ) : null}

        {view.paging.reading && view.count > 0 ? (
          <p className="mq-browse-inline-status mq-type-caption mq-text-faint" role="status">
            Reading more…
          </p>
        ) : null}
      </MarqueeGridPort>
    </section>
  );
}
