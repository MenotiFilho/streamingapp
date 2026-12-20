
import {
  useEffect,
  useMemo,
  useSyncExternalStore,
  type FormEvent,
} from "react";

import { keyOf } from "../../core/browse";
import { blankFeed, feedState } from "../../core/discover";
import { explain } from "../../core/errors";
import type { FeedSnapshot } from "../../core/feedStore";
import { addonLabel } from "../../core/home";
import { marqueeTmdbUnplayable } from "../../core/marqueeDiscover";
import {
  marqueeSearchPlan,
  searchCanReadOn,
  searchCatalogRowNote,
  searchCatalogRowTitles,
  searchNoCatalogsNote,
  searchPromptCopy,
  searchTmdbRowNote,
} from "../../core/marqueeSearch";
import { offersSeeAll } from "../../core/rowGrid";
import { queryOf, searchFeedKey, type SearchKind } from "../../core/search";
import type { MetaPreview } from "../../core/wire";
import { AddonNotice } from "../../kit/AddonNotice";
import { Button } from "../../kit/Button";
import { EmptyState } from "../../kit/EmptyState";
import { Poster } from "../../kit/Poster";
import { RowHeader } from "../../kit/RowHeader";
import { SearchField } from "../../kit/SearchField";
import { useShell } from "../context";
import { usePreviewData } from "../rehearsal/previewData";
import { lookHintHandlers, useLookHints } from "../useLookHints";
import { Carousel } from "../carousel/Carousel";
import { useRowGridOpener } from "./MarqueeRowGrid";
import { MarqueeSeeAllCard, MarqueeSeeAllLink } from "./MarqueeSeeAll";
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
  const { snapshot, session, unplayable } = useShell();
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

  const { draft, query: committed } = view;
  const keyed = !preview && (snapshot?.protection.tmdbHeld ?? false);

  useEffect(() => {
    if (snapshot === null || committed === null) {
      return;
    }
    const plan = marqueeSearchPlan(keyed, committed);
    session.searchCatalogs.search(plan.catalogsQuery);
    for (const feed of plan.tmdbFeeds) {
      session.feeds.read(feed.key, feed.first, feed.next);
    }
  }, [committed, keyed, session, snapshot]);

  const watchedFilmKeys = useMemo(() => {
    const set = new Set<string>();
    for (const entry of snapshot?.watchProgress ?? []) {
      if (entry.watched && entry.title.type === "movie") {
        set.add(`${entry.title.type}:${entry.title.id}`);
      }
    }
    return set;
  }, [snapshot?.watchProgress]);

  const setDraft = (next: string) =>
    session.searchView.set({ draft: next, query: committed });

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const query = queryOf(draft);
    if (query === null) {
      return;
    }
    session.searchView.set({ draft, query });
  };

  const answer = committed === null ? null : catalogAnswers.answers.get(committed);
  const catalogRows = answer?.rows ?? null;
  const catalogTitles = searchCatalogRowTitles(catalogRows ?? []);
  const catalogFailure = answer?.failure ?? null;
  const catalogLoading =
    committed !== null && catalogAnswers.reading.has(committed);
  const prompt = searchPromptCopy(keyed);
  const noCatalogs = searchNoCatalogsNote(keyed);

  const plan = committed !== null ? marqueeSearchPlan(keyed, committed) : null;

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
              placeholder={
                keyed
                  ? "Search movies and series"
                  : "Search Addons’ searchable Catalogs"
              }
              value={draft}
              onChange={setDraft}
            />
          </form>

          <div className="mq-search-results-port" data-testid="search-results">
            {committed === null ? (
              <div className="mq-search-prompt" data-testid="search-prompt">
                <EmptyState icon="search" title={prompt.title} body={prompt.body} />
              </div>
            ) : (
              <>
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
                    const source = addonLabel(snapshot, row.addon);
                    const note = searchCatalogRowNote(row, committed);
                    const title = catalogTitles[index] ?? row.name;
                    const rowTitle = `${title} (${source})`;
                    const openRow = () =>
                      openGrid(
                        { kind: "search-catalog", query: committed, rowKey, title },
                        title,
                      );
                    return (
                      <section
                        key={rowKey}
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
                              onOpen={openRow}
                            />
                          ) : null}
                        </div>

                        {row.metas.length > 0 ? (
                          <Carousel as="ul" className="mq-browse-track mq-browse-track--poster">
                            {row.metas.map((meta) => (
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
                                  watched={watchedFilmKeys.has(
                                    `${meta.type}:${meta.id}`,
                                  )}
                                  unplayable={unplayable.has(meta.id)}
                                  onClick={() => openTitle(row.addon, meta)}
                                />
                              </li>
                            ))}
                            <li key="see-all" className="mq-browse-track-item">
                              <MarqueeSeeAllCard
                                shape="poster"
                                after={row.metas.length}
                                row={rowTitle}
                                data-testid={`see-all-card-${rowKey}`}
                                onOpen={openRow}
                              />
                            </li>
                          </Carousel>
                        ) : null}

                        {row.failure ? (
                          <div className="mq-search-row-notice">
                            <AddonNotice
                              addon={source}
                              reason={explain(row.failure)}
                              pending={catalogLoading}
                              retryLabel="Search again"
                              onRetry={() => session.searchCatalogs.retry(committed)}
                            />
                          </div>
                        ) : note ? (
                          <p className="mq-search-row-status mq-type-caption mq-text-faint">
                            {note}
                          </p>
                        ) : null}
                      </section>
                    );
                  })}

                  {!catalogLoading &&
                  !catalogFailure &&
                  catalogRows?.length === 0 &&
                  noCatalogs ? (
                    <p
                      className="mq-search-status mq-type-caption mq-text-faint"
                      data-testid="search-no-answer"
                    >
                      {noCatalogs}
                    </p>
                  ) : null}
                </div>

                {plan && plan.tmdbFeeds.length > 0 ? (
                  <div data-testid="search-tmdb">
                    {plan.tmdbFeeds.map(({ kind }) => (
                      <TmdbSearchRow
                        key={kind}
                        kind={kind}
                        query={committed}
                        feedKey={searchFeedKey(committed, kind)}
                        feeds={feeds}
                        watchedFilmKeys={watchedFilmKeys}
                        isUnplayable={(id) =>
                          marqueeTmdbUnplayable(snapshot.addons, kind, unplayable, id)
                        }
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

function TmdbSearchRow({
  kind,
  query,
  feedKey,
  feeds,
  watchedFilmKeys,
  isUnplayable,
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
  isUnplayable: (id: string) => boolean;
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
  const readOn = searchCanReadOn(feed);
  const seeAll = offersSeeAll(feed.items.length);
  const rowTitle = `${title} (TMDB)`;

  return (
    <section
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

      {feed.items.length > 0 || readOn ? (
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
                watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
                unplayable={isUnplayable(meta.id)}
                onClick={() => onOpen(meta)}
              />
            </li>
          ))}
          {readOn ? (
            // After the posters, so the D-pad meets them first; it stays while
            // reading, so the focus on it has somewhere to be.
            <li key="read-on" className="mq-browse-track-item mq-search-read-on">
              <Button
                kind="ghost"
                size="md"
                aria-disabled={loading || undefined}
                onClick={onMore}
              >
                Read on
              </Button>
            </li>
          ) : null}
          {seeAll ? (
            <li key="see-all" className="mq-browse-track-item">
              <MarqueeSeeAllCard
                shape="poster"
                after={feed.items.length}
                row={rowTitle}
                data-testid={`see-all-card-${kind}`}
                onOpen={() => onSeeAll(title)}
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
