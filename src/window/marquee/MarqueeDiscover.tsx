import {
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";

import {
  blankFeed,
  feedState,
  type DiscoverKind,
  type DiscoverSource,
} from "../../core/discover";
import { explain } from "../../core/errors";
import { gridPaging } from "../../core/gridPaging";
import { posterGridColumnsForViewport } from "../../core/marqueeLayout";
import {
  DISCOVER_TYPES,
  INITIAL_DISCOVER_FILTERS,
  addonDiscoverBody,
  addonDiscoverEmptyCopy,
  addonDiscoverNoCatalogCopy,
  addonDiscoverOnType,
  addonDiscoverPick,
  addonDiscoverRead,
  addonDiscoverView,
  discoverAddonOf,
  discoverEmptyCopy,
  discoverGenreOptions,
  discoverGridBody,
  discoverReadOnCopy,
  discoverSortOptions,
  marqueeDiscoverRead,
  reconcileDiscoverFilters,
  type DiscoverSortKey,
} from "../../core/marqueeDiscover";
import { watchedFilmKeysOf } from "../../core/title";
import type { MetaPreview } from "../../core/wire";
import { AddonNotice } from "../../kit/AddonNotice";
import { Dropdown } from "../../kit/Dropdown";
import { EmptyState } from "../../kit/EmptyState";
import { Poster } from "../../kit/Poster";
import { ScreenTitle } from "../../kit/ScreenTitle";
import { Spinner } from "../../kit/Spinner";
import { useShell } from "../context";
import { usePreviewData } from "../rehearsal/previewData";
import { lookHintHandlers, useLookHints } from "../useLookHints";
import {
  CINEMETA_MOVIE_GENRES,
  CINEMETA_SERIES_GENRES,
  PREVIEW_ADDON,
} from "../rehearsal/preview";
import { MarqueeGridPort } from "./MarqueeGridPort";
import { useMarqueeTitleOpener as useTitleOpener } from "./MarqueeTitle";
import "./browse.css";

type OpenMenu = "type" | "genre" | "sort" | "catalog" | "filter" | null;

/**
 * Marquee Discover (`14.jpg`, `14b.jpg`):
 * - Single-kind Type dropdown (Movies / Series, ADR-0043 §4 amendment to ADR-0036 §1),
 *   per-kind Genre dropdown, and Sort dropdown passed to the `discover` Action.
 * - 7-column infinite-paging Poster grid backed by the Session `FeedStore`;
 *   the filters are the Session's too, so a destination change keeps them.
 * - With an Addon as the Metadata source, Catalog and Filter take the place of
 *   Sort and Genre, and the grid is that Catalog (ADR-0054 §4).
 */
export function MarqueeDiscover() {
  const preview = usePreviewData();
  const { snapshot, session, setBaseIntentHandler } = useShell();
  const { openTitle, openDiscoveredTitle } = useTitleOpener();
  const look = useLookHints();
  const feeds = useSyncExternalStore(
    session.feeds.subscribe,
    session.feeds.getSnapshot,
  );

  const source: DiscoverSource = preview ? "preview" : "host";
  const active = preview || snapshot !== null;

  const filters = useSyncExternalStore(
    session.discoverFilters.subscribe,
    session.discoverFilters.get,
  );
  const addonChoice = useSyncExternalStore(
    session.addonDiscover.subscribe,
    session.addonDiscover.get,
  );
  const sourceAddon = useMemo(() => discoverAddonOf(snapshot), [snapshot]);
  const view = useMemo(
    () => (sourceAddon ? addonDiscoverView(sourceAddon, filters.kind, addonChoice) : null),
    [sourceAddon, filters.kind, addonChoice],
  );
  const [openMenu, setOpenMenu] = useState<OpenMenu>(null);
  const filtersRef = useRef<HTMLDivElement | null>(null);

  const previewGenres = useMemo(
    () =>
      filters.kind === "series" ? CINEMETA_SERIES_GENRES : CINEMETA_MOVIE_GENRES,
    [filters.kind],
  );
  const genres = useMemo(
    () => discoverGenreOptions(source, filters.kind, previewGenres),
    [source, filters.kind, previewGenres],
  );
  const sorts = useMemo(
    () => discoverSortOptions(source, filters.kind),
    [source, filters.kind],
  );

  const selectedGenre =
    genres.find((option) => option.id === filters.genreId) ?? genres[0]!;
  const selectedSort =
    sorts.find((option) => option.id === filters.sortId) ?? sorts[0]!;

  // Reset filters to defaults if the active arm/source changes (e.g. TMDB key toggled).
  const previous = useRef({ active, source });
  useEffect(() => {
    if (previous.current.active !== active || previous.current.source !== source) {
      session.discoverFilters.set(INITIAL_DISCOVER_FILTERS);
      setOpenMenu(null);
    }
    previous.current = { active, source };
  }, [active, source, session]);

  // A menu of the old source's must not stay down over the new one.
  useEffect(() => {
    setOpenMenu(null);
  }, [sourceAddon?.id]);

  const tmdbRead = useMemo(
    () =>
      marqueeDiscoverRead({
        source,
        kind: filters.kind,
        genre: selectedGenre,
        sort: selectedSort,
        previewAddonId: PREVIEW_ADDON,
      }),
    [source, filters.kind, selectedGenre, selectedSort],
  );
  const addonRead = useMemo(() => (view ? addonDiscoverRead(view) : null), [view]);
  // `null` where the source Addon has no Catalog of this Type.
  const read = view ? addonRead : tmdbRead;

  useEffect(() => {
    // The effect above may have just reset the filters; this render's read is
    // still the old arm's and must not be asked.
    if (!active || !read || session.discoverFilters.get() !== filters) {
      return;
    }
    session.feeds.read(read.key, read.first, read.next);
  }, [active, filters, read, session]);

  // A press outside the filters closes the open menu.
  useEffect(() => {
    if (openMenu === null) {
      return;
    }
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (target instanceof Node && !filtersRef.current?.contains(target)) {
        setOpenMenu(null);
      }
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [openMenu]);

  // Back and the D-pad stay inside an open menu, from the keys and the pad alike.
  useEffect(() => {
    const clear = setBaseIntentHandler((intent) => {
      if (openMenu === null) {
        return false;
      }
      if (intent === "back") {
        setOpenMenu(null);
        return true;
      }
      if (intent === "left" || intent === "right") {
        return true;
      }
      if (intent === "up" || intent === "down") {
        const options = Array.from(
          filtersRef.current?.querySelectorAll<HTMLElement>('[role="listbox"] [role="option"]') ??
            [],
        );
        if (options.length === 0) {
          return true;
        }
        const activeElement = document.activeElement;
        const currentIndex =
          activeElement instanceof HTMLElement ? options.indexOf(activeElement) : -1;
        const nextIndex =
          currentIndex < 0
            ? 0
            : intent === "down"
              ? Math.min(options.length - 1, currentIndex + 1)
              : Math.max(0, currentIndex - 1);
        options[nextIndex]?.focus();
        return true;
      }
      return false;
    });
    return clear;
  }, [openMenu, setBaseIntentHandler]);

  const feed = (read ? feeds.rows.get(read.key) : undefined) ?? blankFeed();
  const loading = read !== null && feeds.reading.has(read.key);
  const state = feedState(feed, loading);
  const pageable = active && (addonRead?.pageable ?? true);
  const more = () => {
    if (read) {
      session.feeds.more(read.key);
    }
  };
  const paging = gridPaging({
    done: feed.done,
    failure: feed.failure,
    pageable,
    reading: loading,
    count: feed.items.length,
  });

  const watchedFilmKeys = useMemo(
    () => watchedFilmKeysOf(snapshot?.watchProgress ?? []),
    [snapshot?.watchProgress],
  );

  const openCard = (meta: MetaPreview) => {
    if (view) {
      openTitle(view.addon.id, meta);
      return;
    }
    if (source === "preview") {
      openTitle(PREVIEW_ADDON, meta);
      return;
    }
    void openDiscoveredTitle(meta);
  };

  const chooseType = (nextId: string) => {
    const nextKind: DiscoverKind = nextId === "series" ? "series" : "movie";
    const nextPreviewGenres =
      nextKind === "series" ? CINEMETA_SERIES_GENRES : CINEMETA_MOVIE_GENRES;
    if (view) {
      session.addonDiscover.set(addonDiscoverOnType(view, nextKind));
    }
    session.discoverFilters.set(
      reconcileDiscoverFilters({
        nextKind,
        genreId: filters.genreId,
        sortId: filters.sortId,
        source,
        previewGenres: nextPreviewGenres,
      }),
    );
  };

  const empty = !view
    ? discoverEmptyCopy(selectedGenre)
    : view.catalog
      ? addonDiscoverEmptyCopy(view)
      : addonDiscoverNoCatalogCopy(view);
  const readOn = discoverReadOnCopy();
  const body = !view
    ? discoverGridBody(feed, state)
    : view.catalog
      ? addonDiscoverBody(feed, state, pageable)
      : "empty";
  const sourceName = view?.addon.name ?? (source === "preview" ? "Cinemeta" : "TMDB");
  const subtitle = view
    ? `From ${view.addon.name}`
    : preview
      ? "Preview · Cinemeta"
      : "From TMDB";

  return (
    <section
      className="mq-browse-screen mq-discover"
      data-testid="discover-screen"
      data-region="discover"
      data-kind="branch"
      data-label="Discover"
    >
      <div className="mq-browse-head">
        <ScreenTitle title="Discover" subtitle={subtitle} />
      </div>

      {snapshot === null && !preview ? (
        <p className="mq-browse-waiting mq-type-caption mq-text-faint" role="status">
          Waiting for the Host…
        </p>
      ) : null}

      {active ? (
        <>
          <div
            ref={filtersRef}
            className="mq-discover-filters"
            data-region="discover-filters"
            data-kind="row"
            data-label="Discover filters"
          >
            <Dropdown
              label="Type"
              options={DISCOVER_TYPES}
              selected={filters.kind}
              open={openMenu === "type"}
              onOpenChange={(open) => setOpenMenu(open ? "type" : null)}
              onSelect={chooseType}
            />
            {view ? (
              <>
                {view.catalog ? (
                  <Dropdown
                    label="Catalog"
                    options={view.catalogs}
                    selected={view.catalog.id}
                    open={openMenu === "catalog"}
                    onOpenChange={(open) => setOpenMenu(open ? "catalog" : null)}
                    onSelect={(catalogId) =>
                      session.addonDiscover.set(addonDiscoverPick(view, { catalogId }))
                    }
                  />
                ) : null}
                {view.filter !== null ? (
                  <Dropdown
                    label="Filter"
                    options={view.filters}
                    selected={view.filter}
                    open={openMenu === "filter"}
                    onOpenChange={(open) => setOpenMenu(open ? "filter" : null)}
                    onSelect={(filter) =>
                      session.addonDiscover.set(addonDiscoverPick(view, { filter }))
                    }
                  />
                ) : null}
              </>
            ) : (
              <>
              <Dropdown
                label="Genre"
                options={genres}
                selected={selectedGenre.id}
                open={openMenu === "genre"}
                onOpenChange={(open) => setOpenMenu(open ? "genre" : null)}
                onSelect={(genreId) =>
                  session.discoverFilters.set({ ...filters, genreId })
                }
              />
              <Dropdown
                label="Sort"
                options={sorts}
                selected={selectedSort.id}
                open={openMenu === "sort"}
                onOpenChange={(open) => setOpenMenu(open ? "sort" : null)}
                onSelect={(sortId) =>
                  session.discoverFilters.set({
                    ...filters,
                    sortId: sortId as DiscoverSortKey,
                  })
                }
              />
              </>
            )}
          </div>

          {openMenu !== null ? (
            <div
              className="mq-discover-dim"
              data-testid="discover-menu-dim"
              aria-hidden="true"
              onClick={() => setOpenMenu(null)}
            />
          ) : null}

          <MarqueeGridPort
            className="mq-browse-grid-port"
            testId="discover-grid-port"
            columns={posterGridColumnsForViewport}
            count={feed.items.length}
            page={paging.page}
            reading={paging.reading}
            onReach={more}
            inert={openMenu !== null}
          >
            {body === "loading" ? (
              <div className="mq-browse-loading">
                <Spinner label="Reading Discover…" />
              </div>
            ) : null}

            {body === "cards" ? (
              <ul
                className="mq-poster-grid"
                data-testid="discover-grid"
                data-region="discover-grid"
                data-kind="grid"
                data-label="Discover results"
              >
                {feed.items.map((meta) => (
                  <li key={meta.id} className="mq-poster-grid-item">
                    <Poster
                      {...lookHintHandlers(look, {
                        addon: view?.addon.id ?? (source === "preview" ? PREVIEW_ADDON : null),
                        type: meta.type,
                        id: meta.id,
                      })}
                      className="mq-browse-card"
                      data-grid-card
                      data-testid={`discover-card-${meta.id}`}
                      name={meta.name}
                      poster={meta.poster}
                      logo={meta.logo}
                      watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
                      onClick={() => openCard(meta)}
                    />
                  </li>
                ))}
              </ul>
            ) : null}

            {body === "empty" ? (
              <div className="mq-browse-empty-stage" data-testid="discover-empty">
                <EmptyState icon="compass" title={empty.title} body={empty.body} />
              </div>
            ) : null}

            {body === "read-on" ? (
              <div className="mq-browse-empty-stage">
                <EmptyState
                  icon="compass"
                  title={readOn.title}
                  body={readOn.body}
                  action={{
                    label: readOn.actionLabel,
                    onPress: more,
                  }}
                />
              </div>
            ) : null}

            {feed.failure ? (
              <div className="mq-browse-notice-wrap" data-testid="discover-failure">
                <AddonNotice
                  addon={sourceName}
                  reason={explain(feed.failure)}
                  pending={loading}
                  onRetry={more}
                />
              </div>
            ) : null}

            {feed.items.length > 0 && loading ? (
              <p
                className="mq-browse-inline-status mq-type-caption mq-text-faint"
                role="status"
              >
                Reading more…
              </p>
            ) : null}
          </MarqueeGridPort>
        </>
      ) : null}
    </section>
  );
}
