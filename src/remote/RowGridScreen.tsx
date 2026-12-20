import { useLayoutEffect, useMemo, useSyncExternalStore, type Ref } from "react";

import { explain } from "../core/errors";
import { wideCardNote } from "../core/homeHero";
import { cardName, progressOf, resumable } from "../core/library";
import { continueArt } from "../core/home";
import type { NewLevel } from "../core/navigation";
import { useGridEnd } from "../core/react/useGridEnd";
import {
  rowGridMore,
  rowGridUnplayable,
  rowGridView,
  type RowGridSource,
} from "../core/rowGrid";
import type { Session, SessionState } from "../core/session";
import { PhoneAddonNotice } from "../kit/phone/PhoneAddonNotice";
import { PhoneCardCaption } from "../kit/phone/PhoneCardCaption";
import { PhoneHeader } from "../kit/phone/PhoneHeader";
import { PhoneWideCard } from "../kit/phone/PhoneWideCard";
import { PosterSlot } from "./PosterSlot";
import { continueLevel, titleLevelOf, type RemotePayload } from "./levels";

export type RowGridScreenProps = {
  source: RowGridSource;
  session: Session;
  state: SessionState;
  push: (level: NewLevel<RemotePayload>) => string;
  pop: () => void;
};

/**
 * A row's whole grid (*See all*, #399; ADR-0043 §5). It holds no cards of its
 * own: it reads the row from the store the row reads and pages that store, so a
 * page it reads is in the row after Back. The decisions are `core/rowGrid`'s.
 */
export function RowGridScreen({ source, session, state, push, pop }: RowGridScreenProps) {
  const { snapshot } = state;
  const home = useSyncExternalStore(session.home.subscribe, session.home.getSnapshot);
  const feeds = useSyncExternalStore(session.feeds.subscribe, session.feeds.getSnapshot);
  const search = useSyncExternalStore(
    session.searchCatalogs.subscribe,
    session.searchCatalogs.getSnapshot,
  );

  const view = rowGridView(source, { snapshot, home, feeds, search });
  const { cards } = view;
  const more = () =>
    rowGridMore(source, {
      home: session.home,
      feeds: session.feeds,
      searchCatalogs: session.searchCatalogs,
    });

  // The page scrolls the window and Home's own offset is still on it: a grid
  // opens at its first card, not where the row it came from was.
  useLayoutEffect(() => {
    window.scrollTo(0, 0);
  }, []);

  const gridRef = useGridEnd({
    count: view.count,
    page: view.paging.page,
    reading: view.paging.reading,
    onReach: more,
  });

  const watchedFilmKeys = useMemo(() => {
    const set = new Set<string>();
    for (const entry of snapshot?.watchProgress ?? []) {
      if (entry.watched && entry.title.type === "movie") {
        set.add(`${entry.title.type}:${entry.title.id}`);
      }
    }
    return set;
  }, [snapshot?.watchProgress]);

  return (
    <section
      className="mq-remote-screen"
      aria-label={`All of ${view.title}`}
      data-testid="remote-row-grid"
    >
      <PhoneHeader title={view.title} subtitle={view.subtitle} onBack={pop} />

      <div ref={gridRef as Ref<HTMLDivElement>} className="mq-remote-grid-body">
        {view.loading ? (
          <p className="mq-remote-waiting" role="status">
            Reading the row…
          </p>
        ) : null}

        {cards.kind === "continue" ? (
          <div className="mq-remote-wide-grid" data-testid="row-grid-cards">
            {cards.entries.map((entry) => {
              const playable = resumable(entry);
              return (
                <div
                  key={`${entry.title.type}/${entry.video.id}`}
                  className="mq-remote-wide-slot"
                  data-unplayable={!playable || undefined}
                >
                  <PhoneWideCard
                    name={cardName(entry)}
                    art={continueArt(entry)}
                    logo={entry.title.logo}
                    upNext={entry.upNext}
                    progress={progressOf(entry)}
                    disabled={!playable}
                    testId={`row-grid-resume-${entry.video.id}`}
                    onPress={() => push(continueLevel(entry))}
                  />
                  <PhoneCardCaption title={cardName(entry)} note={wideCardNote(entry)} />
                </div>
              );
            })}
          </div>
        ) : view.count > 0 ? (
          <div className="mq-remote-grid" data-testid="row-grid-cards">
            {cards.metas.map((meta) => (
              <PosterSlot
                key={meta.id}
                name={meta.name}
                poster={meta.poster}
                testId={`row-grid-card-${meta.id}`}
                watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
                unplayable={rowGridUnplayable(cards, snapshot, state.unplayable, meta.id)}
                gridCard
                onPress={() =>
                  push(titleLevelOf(cards.kind === "catalog" ? cards.addon : null, meta))
                }
              />
            ))}
          </div>
        ) : null}

        {view.paging.reading && view.count > 0 ? (
          <p className="mq-remote-grid-status" role="status">
            Reading more…
          </p>
        ) : null}

        {view.note ? <p className="mq-remote-row-note">{view.note}</p> : null}

        {view.failure ? (
          <div className="mq-remote-row-notice" data-testid="row-grid-failure">
            <PhoneAddonNotice
              title={view.answerer}
              reason={explain(view.failure)}
              disabled={view.loading || view.paging.reading}
              onRetry={view.retry ? more : undefined}
            />
          </div>
        ) : null}
      </div>
    </section>
  );
}
