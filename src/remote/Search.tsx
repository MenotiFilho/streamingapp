import { useEffect, useMemo, useSyncExternalStore, type FormEvent } from "react";

import { keyOf } from "../core/browse";
import { blankFeed, feedMore, feedState } from "../core/discover";
import { explain } from "../core/errors";
import { addonLabel } from "../core/home";
import {
  marqueeSearchPlan,
  searchCatalogRowNote,
  searchCatalogRowTitles,
  searchPromptCopy,
  searchTmdbRowNote,
} from "../core/marqueeSearch";
import type { NewLevel } from "../core/navigation";
import { useBestMatch } from "../core/react/useBestMatch";
import { useSearchTyping } from "../core/react/useSearchTyping";
import { offersSeeAll } from "../core/rowGrid";
import { pressMore, ROW_MORE_STEP, rowMore } from "../core/rowMore";
import { searchFeedKey, type SearchKind } from "../core/search";
import type { Session, SessionState } from "../core/session";
import { searchShownKey } from "../core/shownStore";
import { yearOf } from "../core/homeProgramme";
import { watchedFilmKeysOf } from "../core/title";
import type { MetaPreview } from "../core/wire";
import { EmptyState } from "../kit/EmptyState";
import { SearchField } from "../kit/SearchField";
import { PhoneAddonNotice } from "../kit/phone/PhoneAddonNotice";
import { PhoneRowHeader } from "../kit/phone/PhoneRowHeader";
import { MoreCard } from "./MoreCard";
import { PosterSlot } from "./PosterSlot";
import { rowGridLevel, titleLevelOf, type RemotePayload } from "./levels";

export type SearchProps = {
  session: Session;
  state: SessionState;
  push: (level: NewLevel<RemotePayload>) => string;
};

export function Search({ session, state, push }: SearchProps) {
  const snapshot = state.snapshot;

  const view = useSyncExternalStore(
    session.searchView.subscribe,
    session.searchView.get,
  );
  const catalogAnswers = useSyncExternalStore(
    session.searchCatalogs.subscribe,
    session.searchCatalogs.getSnapshot,
  );
  const shownCounts = useSyncExternalStore(
    session.searchShown.subscribe,
    session.searchShown.getSnapshot,
  );

  const { draft, query: committed } = view;
  useSearchTyping(session.searchTyping);
  const best = useBestMatch(session, snapshot, committed);

  useEffect(() => {
    if (
      committed === null ||
      snapshot === null ||
      session.searchView.get().query !== committed
    ) {
      return;
    }
    const plan = marqueeSearchPlan(committed);
    session.searchCatalogs.search(plan.catalogsQuery);
    for (const feed of plan.tmdbFeeds) {
      session.feeds.read(feed.key, feed.first, feed.next);
    }
  }, [committed, snapshot, session]);

  const watchedFilmKeys = useMemo(
    () => watchedFilmKeysOf(snapshot?.watchProgress ?? []),
    [snapshot?.watchProgress],
  );

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    session.searchTyping.submit();
  };

  const openTitle = (addon: string | null, meta: MetaPreview) => {
    push(titleLevelOf(addon, meta));
  };

  const answer = committed === null ? null : catalogAnswers.answers.get(committed);
  const catalogRows = answer?.rows ?? null;
  const catalogTitles = searchCatalogRowTitles(catalogRows ?? []);
  const catalogFailure = answer?.failure ?? null;
  const catalogLoading = committed !== null && catalogAnswers.reading.has(committed);
  const prompt = searchPromptCopy();
  const plan = committed !== null ? marqueeSearchPlan(committed) : null;

  return (
    <section
      className="mq-remote-screen"
      aria-label="Search"
      data-testid="remote-search"
    >
      <h1 className="mq-remote-visually-hidden">Search</h1>

      {snapshot === null ? (
        <p className="mq-remote-waiting" role="status">
          Waiting for the Host…
        </p>
      ) : (
        <>
          <form
            className="mq-remote-search-bar"
            role="search"
            aria-label="Search"
            onSubmit={submit}
          >
            <SearchField
              label="Search for a Title"
              placeholder="Search movies and series"
              value={draft}
              onChange={session.searchTyping.type}
              onCompose={session.searchTyping.compose}
            />
          </form>

          {committed === null ? (
            <div data-testid="search-prompt">
              <EmptyState icon="search" title={prompt.title} body={prompt.body} />
            </div>
          ) : (
            <div className="mq-remote-search-results" data-testid="search-results">
              {best.length > 0 ? (
                <section className="mq-remote-row" data-testid="search-row-best-match">
                  <div className="mq-remote-row-head">
                    <PhoneRowHeader title="Best match" />
                  </div>
                  <div className="mq-remote-track">
                    {best.map(({ key, meta, open }) => (
                      <PosterSlot
                        key={key}
                        name={meta.name}
                        poster={meta.poster}
                        caption={{ year: yearOf(meta) }}
                        testId={`best-match-card-${key}`}
                        watched={watchedFilmKeys.has(`${open.meta.type}:${open.meta.id}`)}
                        onPress={() => openTitle(open.addon, open.meta)}
                      />
                    ))}
                  </div>
                </section>
              ) : null}

              {catalogLoading && !catalogRows ? (
                <p className="mq-remote-row-note" role="status" data-testid="search-catalogs-loading">
                  Searching every searchable Catalog…
                </p>
              ) : null}

              {catalogFailure ? (
                <div className="mq-remote-row-notice" data-testid="search-catalogs-failure">
                  <PhoneAddonNotice
                    title="Catalogs"
                    reason={explain(catalogFailure)}
                    disabled={catalogLoading}
                    onRetry={() => session.searchCatalogs.retry(committed)}
                  />
                </div>
              ) : null}

              {catalogRows?.map((row, index) => {
                const rowKey = keyOf(row);
                const source = addonLabel(snapshot, row.addon);
                const title = catalogTitles[index] ?? row.name;
                const rowTitle = `${title} (${source})`;
                const note = searchCatalogRowNote(row, committed);
                const shownKey = searchShownKey(committed, rowKey);
                // An Addon's search has no next page: More only shows what it already sent.
                const reach = {
                  held: row.metas.length,
                  shown: shownCounts.get(shownKey) ?? ROW_MORE_STEP,
                  done: true,
                  pageable: false,
                  reading: false,
                  failed: false,
                };
                const more = rowMore(reach);
                return (
                  <section
                    key={rowKey}
                    className="mq-remote-row"
                    data-testid={`search-row-${rowKey}`}
                  >
                    <div className="mq-remote-row-head">
                      <PhoneRowHeader
                        title={title}
                        source={source}
                        onSeeAll={
                          offersSeeAll(row.metas.length)
                            ? () =>
                                push(
                                  rowGridLevel(
                                    {
                                      kind: "search-catalog",
                                      query: committed,
                                      rowKey,
                                      title,
                                    },
                                    rowTitle,
                                  ),
                                )
                            : undefined
                        }
                      />
                    </div>

                    {more.visible > 0 ? (
                      <div className="mq-remote-track">
                        {row.metas.slice(0, more.visible).map((meta) => (
                          <PosterSlot
                            key={meta.id}
                            name={meta.name}
                            poster={meta.poster}
                            caption={{ year: yearOf(meta) }}
                            testId={`search-card-${row.addon}-${meta.id}`}
                            watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
                            onPress={() => openTitle(row.addon, meta)}
                          />
                        ))}
                        {more.card ? (
                          <MoreCard
                            row={rowTitle}
                            card={more.card}
                            testId={`more-card-${rowKey}`}
                            onPress={() => {
                              const press = pressMore(reach);
                              if (press.kind === "reveal") {
                                session.searchShown.set(shownKey, press.shown);
                              }
                            }}
                          />
                        ) : null}
                      </div>
                    ) : null}

                    {row.failure ? (
                      <div className="mq-remote-row-notice">
                        <PhoneAddonNotice
                          title={source}
                          reason={explain(row.failure)}
                          disabled={catalogLoading}
                          onRetry={() => session.searchCatalogs.retry(committed)}
                        />
                      </div>
                    ) : note ? (
                      <p className="mq-remote-row-note">{note}</p>
                    ) : null}
                  </section>
                );
              })}

              {plan?.tmdbFeeds.map(({ kind }) => (
                <TmdbSearchRow
                  key={kind}
                  kind={kind}
                  query={committed}
                  session={session}
                  watchedFilmKeys={watchedFilmKeys}
                  onOpen={(meta) => openTitle(null, meta)}
                  onSeeAll={(name) =>
                    push(
                      rowGridLevel({ kind: "search-tmdb", query: committed, feedKind: kind }, name),
                    )
                  }
                />
              ))}
            </div>
          )}
        </>
      )}
    </section>
  );
}

function TmdbSearchRow({
  kind,
  query,
  session,
  watchedFilmKeys,
  onOpen,
  onSeeAll,
}: {
  kind: SearchKind;
  query: string;
  session: Session;
  watchedFilmKeys: ReadonlySet<string>;
  onOpen: (meta: MetaPreview) => void;
  /** Open the row's grid; `name` is the row as the accessible name says it. */
  onSeeAll: (name: string) => void;
}) {
  const feeds = useSyncExternalStore(session.feeds.subscribe, session.feeds.getSnapshot);
  const feedKey = searchFeedKey(query, kind);
  const feed = feeds.rows.get(feedKey) ?? blankFeed();
  const reading = feeds.reading.has(feedKey);
  const phase = feedState(feed, reading);
  const title = kind === "movie" ? "Movies" : "Series";
  const rowTitle = `${title} (TMDB)`;
  const note = searchTmdbRowNote(feed, phase, kind, query);
  // A TMDB page is the step itself, so every card it holds is drawn.
  const reach = {
    held: feed.items.length,
    shown: null,
    done: feed.done,
    pageable: feedMore(feed) || reading,
    reading,
    failed: feed.failure !== null,
  };
  const more = rowMore(reach);

  return (
    <section className="mq-remote-row" data-testid={`remote-search-row-${kind}`}>
      <div className="mq-remote-row-head">
        <PhoneRowHeader
          title={title}
          source="TMDB"
          onSeeAll={offersSeeAll(feed.items.length) ? () => onSeeAll(rowTitle) : undefined}
        />
      </div>

      {feed.items.length > 0 ? (
        <div className="mq-remote-track">
          {feed.items.map((meta) => (
            <PosterSlot
              key={meta.id}
              name={meta.name}
              poster={meta.poster}
              caption={{ year: yearOf(meta) }}
              testId={`search-card-${kind}-${meta.id}`}
              watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
              onPress={() => onOpen(meta)}
            />
          ))}
          {more.card ? (
            <MoreCard
              row={rowTitle}
              card={more.card}
              testId={`more-card-${kind}`}
              onPress={() => session.feeds.more(feedKey)}
            />
          ) : null}
        </div>
      ) : null}

      {feed.failure ? (
        <div className="mq-remote-row-notice">
          <PhoneAddonNotice
            title="TMDB"
            reason={explain(feed.failure)}
            disabled={reading}
            onRetry={() => session.feeds.more(feedKey)}
          />
        </div>
      ) : note ? (
        <p className="mq-remote-row-note">{note}</p>
      ) : null}
    </section>
  );
}
