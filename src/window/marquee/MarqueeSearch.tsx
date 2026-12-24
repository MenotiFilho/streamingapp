import {
  useContext,
  useEffect,
  useMemo,
  useSyncExternalStore,
  type FormEvent,
} from "react";

import { keyOf } from "../../core/browse";
import { blankFeed, feedMore, feedState } from "../../core/discover";
import { explain } from "../../core/errors";
import type { FeedSnapshot } from "../../core/feedStore";
import { addonLabel } from "../../core/home";
import {
  marqueeSearchPlan,
  searchCatalogRowNote,
  searchCatalogRowTitles,
  searchPromptCopy,
  searchTmdbRowNote,
} from "../../core/marqueeSearch";
import { useBestMatch } from "../../core/react/useBestMatch";
import { useSearchTyping } from "../../core/react/useSearchTyping";
import { offersSeeAll } from "../../core/rowGrid";
import { pressMore, ROW_MORE_STEP, rowMore } from "../../core/rowMore";
import { searchFeedKey, type SearchKind } from "../../core/search";
import { searchShownKey } from "../../core/shownStore";
import { yearOf } from "../../core/homeProgramme";
import { watchedFilmKeysOf } from "../../core/title";
import type { CatalogRow, MetaPreview } from "../../core/wire";
import type { BestCard } from "../../core/bestMatch";
import { AddonNotice } from "../../kit/AddonNotice";
import { CardCaption } from "../../kit/CardCaption";
import { EmptyState } from "../../kit/EmptyState";
import { Poster } from "../../kit/Poster";
import { RowHeader } from "../../kit/RowHeader";
import { SearchField } from "../../kit/SearchField";
import { ScreenCovered, useShell } from "../context";
import { usePreviewData } from "../rehearsal/previewData";
import { lookHintHandlers, useLookHints } from "../useLookHints";
import { Carousel } from "../carousel/Carousel";
import { useRowGridOpener } from "./MarqueeRowGrid";
import { MarqueeMoreCard, useMoreFocus } from "./MarqueeMore";
import { MarqueeSeeAllLink } from "./MarqueeSeeAll";
import { useMarqueeTitleOpener as useTitleOpener } from "./MarqueeTitle";
import "./browse.css";

/**
 * Marquee Search (`16.jpg`, ADR-0043 §4):
 * - Single SearchField querying Addons' searchable Catalogs (`search_catalogs`)
 *   and TMDB (`search` for Movies and Series when a key is held) together.
 * - Keeps Movies and Series together in rows (ADR-0036 §1).
 * - Disabled Addons are already skipped by the Host (`ADR-0044 §2`).
 */
export function MarqueeSearch() {
  const preview = usePreviewData();
  const { snapshot, session } = useShell();
  const { openTitle, openDiscoveredTitle } = useTitleOpener();
  const look = useLookHints();
  const openGrid = useRowGridOpener();

  const view = useSyncExternalStore(
    session.searchView.subscribe,
    session.searchView.get,
  );
  const feeds = useSyncExternalStore(
    session.feeds.subscribe,
    session.feeds.getSnapshot,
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
  const best = useBestMatch(session, snapshot, committed, !preview);

  useEffect(() => {
    if (snapshot === null || committed === null) {
      return;
    }
    const plan = marqueeSearchPlan(committed);
    session.searchCatalogs.search(plan.catalogsQuery);
    if (!preview) {
      for (const feed of plan.tmdbFeeds) {
        session.feeds.read(feed.key, feed.first, feed.next);
      }
    }
  }, [committed, preview, session, snapshot]);

  const watchedFilmKeys = useMemo(
    () => watchedFilmKeysOf(snapshot?.watchProgress ?? []),
    [snapshot?.watchProgress],
  );

  useSearchTyping(session.searchTyping, useContext(ScreenCovered));

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    session.searchTyping.submit();
  };

  const answer = committed === null ? null : catalogAnswers.answers.get(committed);
  const catalogRows = answer?.rows ?? null;
  const catalogTitles = searchCatalogRowTitles(catalogRows ?? []);
  const catalogFailure = answer?.failure ?? null;
  const catalogLoading =
    committed !== null && catalogAnswers.reading.has(committed);
  const prompt = searchPromptCopy();

  const tmdbFeeds = committed !== null && !preview ? marqueeSearchPlan(committed).tmdbFeeds : [];

  return (
    <section
      className="mq-browse-screen mq-search"
      data-testid="search-screen"
      data-region="search-screen"
      data-kind="branch"
      data-label="Search"
    >
      <h1 className="mq-visually-hidden">Search</h1>

      {snapshot === null ? (
        <p className="mq-browse-waiting mq-type-caption mq-text-faint" role="status">
          Waiting for the Host…
        </p>
      ) : (
        <>
          <form
            className="mq-search-bar"
            role="search"
            aria-label="Search"
            data-region="search-bar"
            data-kind="branch"
            data-label="Search"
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

          <div className="mq-search-results-port" data-testid="search-results">
            {committed === null ? (
              <div className="mq-search-prompt" data-testid="search-prompt">
                <EmptyState icon="search" title={prompt.title} body={prompt.body} />
              </div>
            ) : (
              <>
                {best.length > 0 ? (
                  <BestMatchRow
                    cards={best}
                    watchedFilmKeys={watchedFilmKeys}
                    look={look}
                    onOpen={({ addon, meta }) =>
                      addon === null ? void openDiscoveredTitle(meta) : openTitle(addon, meta)
                    }
                  />
                ) : null}

                <div data-testid="search-catalogs">
                  {catalogLoading && !catalogRows ? (
                    <p
                      role="status"
                      className="mq-search-status mq-type-caption mq-text-faint"
                      data-testid="search-catalogs-loading"
                    >
                      Searching every searchable Catalog…
                    </p>
                  ) : null}

                  {catalogFailure ? (
                    <div
                      className="mq-search-row-notice"
                      data-testid="search-catalogs-failure"
                    >
                      <AddonNotice
                        addon="Catalogs"
                        reason={explain(catalogFailure)}
                        pending={catalogLoading}
                        retryLabel="Search again"
                        onRetry={() => session.searchCatalogs.retry(committed)}
                      />
                    </div>
                  ) : null}

                  {catalogRows?.map((row, index) => {
                    const rowKey = keyOf(row);
                    const title = catalogTitles[index] ?? row.name;
                    const shownKey = searchShownKey(committed, rowKey);
                    return (
                      <CatalogSearchRow
                        key={rowKey}
                        row={row}
                        rowKey={rowKey}
                        title={title}
                        query={committed}
                        source={addonLabel(snapshot, row.addon)}
                        shown={shownCounts.get(shownKey) ?? ROW_MORE_STEP}
                        pending={catalogLoading}
                        watchedFilmKeys={watchedFilmKeys}
                        look={look}
                        onOpen={(meta) => openTitle(row.addon, meta)}
                        onRetry={() => session.searchCatalogs.retry(committed)}
                        onShow={(count) => session.searchShown.set(shownKey, count)}
                        onSeeAll={() =>
                          openGrid(
                            { kind: "search-catalog", query: committed, rowKey, title },
                            title,
                          )
                        }
                      />
                    );
                  })}

                </div>

                {tmdbFeeds.length > 0 ? (
                  <div data-testid="search-tmdb">
                    {tmdbFeeds.map(({ kind }) => (
                      <TmdbSearchRow
                        key={kind}
                        kind={kind}
                        query={committed}
                        feedKey={searchFeedKey(committed, kind)}
                        feeds={feeds}
                        watchedFilmKeys={watchedFilmKeys}
                        onMore={() => session.feeds.more(searchFeedKey(committed, kind))}
                        onOpen={(meta) => void openDiscoveredTitle(meta)}
                        onSeeAll={(title) =>
                          openGrid(
                            { kind: "search-tmdb", query: committed, feedKind: kind },
                            title,
                          )
                        }
                        look={look}
                      />
                    ))}
                  </div>
                ) : null}
              </>
            )}
          </div>
        </>
      )}
    </section>
  );
}

/** The Titles that match by name, one card each, over every source's own row. */
function BestMatchRow({
  cards,
  watchedFilmKeys,
  look,
  onOpen,
}: {
  cards: readonly BestCard[];
  watchedFilmKeys: ReadonlySet<string>;
  look: ReturnType<typeof useLookHints>;
  onOpen: (open: BestCard["open"]) => void;
}) {
  return (
    <section
      className="mq-search-row"
      data-testid="search-row-best-match"
      data-region="search-row:best-match"
      data-kind="row"
      data-label="Best match"
    >
      <div className="mq-search-row-head">
        <RowHeader title="Best match" />
      </div>
      <Carousel as="ul" className="mq-browse-track mq-browse-track--poster">
        {cards.map(({ key, meta, open }) => (
          <li key={key} className="mq-browse-track-item">
            <Poster
              {...lookHintHandlers(look, {
                addon: open.addon,
                type: open.meta.type,
                id: open.meta.id,
              })}
              className="mq-browse-card"
              data-testid={`best-match-card-${key}`}
              name={meta.name}
              poster={meta.poster}
              logo={meta.logo}
              watched={watchedFilmKeys.has(`${open.meta.type}:${open.meta.id}`)}
              onClick={() => onOpen(open)}
            />
            <CardCaption title={meta.name} note={yearOf(meta)} />
          </li>
        ))}
      </Carousel>
    </section>
  );
}

/** One Addon's Catalog row of a search: it has the one page, shown twenty at a time. */
function CatalogSearchRow({
  row,
  rowKey,
  title,
  query,
  source,
  shown,
  pending,
  watchedFilmKeys,
  look,
  onOpen,
  onRetry,
  onShow,
  onSeeAll,
}: {
  row: CatalogRow;
  rowKey: string;
  title: string;
  query: string;
  source: string;
  shown: number;
  pending: boolean;
  watchedFilmKeys: ReadonlySet<string>;
  look: ReturnType<typeof useLookHints>;
  onOpen: (meta: MetaPreview) => void;
  onRetry: () => void;
  onShow: (count: number) => void;
  onSeeAll: () => void;
}) {
  const note = searchCatalogRowNote(row, query);
  const rowTitle = `${title} (${source})`;
  // An Addon's search has no next page: More only shows what it already sent.
  const reach = {
    held: row.metas.length,
    shown,
    done: true,
    pageable: false,
    reading: false,
    failed: false,
  };
  const more = rowMore(reach);
  const { rowRef, pressed } = useMoreFocus(more);
  return (
    <section
      ref={rowRef}
      className="mq-search-row"
      data-testid={`search-row-${rowKey}`}
      data-region={`search-row:${rowKey}`}
      data-kind="row"
      data-label={rowTitle}
    >
      <div className="mq-search-row-head">
        <RowHeader title={title} source={source} />
        {offersSeeAll(row.metas.length) ? (
          <MarqueeSeeAllLink
            row={rowTitle}
            data-testid={`see-all-link-${rowKey}`}
            onOpen={onSeeAll}
          />
        ) : null}
      </div>

      {more.visible > 0 ? (
        <Carousel as="ul" className="mq-browse-track mq-browse-track--poster">
          {row.metas.slice(0, more.visible).map((meta) => (
            <li key={meta.id} className="mq-browse-track-item">
              <Poster
                {...lookHintHandlers(look, {
                  addon: row.addon,
                  type: meta.type,
                  id: meta.id,
                })}
                className="mq-browse-card"
                data-testid={`search-card-${row.addon}-${meta.id}`}
                name={meta.name}
                poster={meta.poster}
                logo={meta.logo}
                watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
                onClick={() => onOpen(meta)}
              />
              <CardCaption title={meta.name} note={yearOf(meta)} />
            </li>
          ))}
          {more.card ? (
            <li key="more" className="mq-browse-track-item">
              <MarqueeMoreCard
                row={rowTitle}
                card={more.card}
                data-testid={`more-card-${rowKey}`}
                onPress={() => {
                  const press = pressMore(reach);
                  if (press.kind === "reveal") {
                    pressed(more.visible);
                    onShow(press.shown);
                  }
                }}
              />
            </li>
          ) : null}
        </Carousel>
      ) : null}

      {row.failure ? (
        <div className="mq-search-row-notice">
          <AddonNotice
            addon={source}
            reason={explain(row.failure)}
            pending={pending}
            retryLabel="Search again"
            onRetry={onRetry}
          />
        </div>
      ) : note ? (
        <p className="mq-search-row-status mq-type-caption mq-text-faint">{note}</p>
      ) : null}
    </section>
  );
}

function TmdbSearchRow({
  kind,
  query,
  feedKey,
  feeds,
  watchedFilmKeys,
  onMore,
  onOpen,
  onSeeAll,
  look,
}: {
  kind: SearchKind;
  query: string;
  feedKey: string;
  feeds: FeedSnapshot;
  watchedFilmKeys: ReadonlySet<string>;
  onMore: () => void;
  onOpen: (meta: MetaPreview) => void;
  /** Open the row's whole grid, headed by the row's name. */
  onSeeAll: (title: string) => void;
  look: ReturnType<typeof useLookHints>;
}) {
  const feed = feeds.rows.get(feedKey) ?? blankFeed();
  const loading = feeds.reading.has(feedKey);
  const state = feedState(feed, loading);
  const note = searchTmdbRowNote(feed, state, kind, query);
  const title = kind === "movie" ? "Movies" : "Series";
  const seeAll = offersSeeAll(feed.items.length);
  const rowTitle = `${title} (TMDB)`;
  // A TMDB page is the step itself, so every card it holds is drawn.
  const reach = {
    held: feed.items.length,
    shown: null,
    done: feed.done,
    pageable: feedMore(feed) || loading,
    reading: loading,
    failed: feed.failure !== null,
  };
  const more = rowMore(reach);
  const { rowRef, pressed } = useMoreFocus(more);

  return (
    <section
      ref={rowRef}
      className="mq-search-row"
      data-testid={`search-row-${kind}`}
      data-region={`search-row:${kind}`}
      data-kind="row"
      data-label={rowTitle}
    >
      <div className="mq-search-row-head">
        <RowHeader title={title} source="TMDB" />
        {seeAll ? (
          <MarqueeSeeAllLink
            row={rowTitle}
            data-testid={`see-all-link-${kind}`}
            onOpen={() => onSeeAll(title)}
          />
        ) : null}
      </div>

      {feed.items.length > 0 ? (
        <Carousel as="ul" className="mq-browse-track mq-browse-track--poster">
          {feed.items.map((meta) => (
            <li key={meta.id} className="mq-browse-track-item">
              <Poster
                {...lookHintHandlers(look, {
                  addon: null,
                  type: meta.type,
                  id: meta.id,
                })}
                className="mq-browse-card"
                data-testid={`search-card-${kind}-${meta.id}`}
                name={meta.name}
                poster={meta.poster}
                logo={meta.logo}
                watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
                onClick={() => onOpen(meta)}
              />
              <CardCaption title={meta.name} note={yearOf(meta)} />
            </li>
          ))}
          {more.card ? (
            <li key="more" className="mq-browse-track-item">
              <MarqueeMoreCard
                row={rowTitle}
                card={more.card}
                data-testid={`more-card-${kind}`}
                onPress={() => {
                  pressed(more.visible);
                  onMore();
                }}
              />
            </li>
          ) : null}
        </Carousel>
      ) : null}

      {feed.failure ? (
        <div className="mq-search-row-notice">
          <AddonNotice
            addon="TMDB"
            reason={explain(feed.failure)}
            pending={loading}
            onRetry={onMore}
          />
        </div>
      ) : note ? (
        <p className="mq-search-row-status mq-type-caption mq-text-faint">{note}</p>
      ) : null}
    </section>
  );
}
