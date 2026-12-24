import {
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
  type Ref,
} from "react";

import {
  blankFeed,
  feedState,
  type DiscoverKind,
} from "../core/discover";
import { explain } from "../core/errors";
import { gridPaging, type PageState } from "../core/gridPaging";
import {
  DISCOVER_TYPES,
  addonDiscoverBody,
  addonDiscoverEmptyCopy,
  addonDiscoverNoCatalogCopy,
  addonDiscoverOnType,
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
} from "../core/marqueeDiscover";
import { watchedFilmKeysOf } from "../core/title";
import type { NewLevel } from "../core/navigation";
import { useGridEnd } from "../core/react/useGridEnd";
import type { Session, SessionState } from "../core/session";
import type { MetaPreview } from "../core/wire";
import { Dropdown } from "../kit/Dropdown";
import { EmptyState } from "../kit/EmptyState";
import { PhoneAddonNotice } from "../kit/phone/PhoneAddonNotice";
import { discoverMenuLevel, type DiscoverMenu } from "./DiscoverSheet";
import { PosterSlot } from "./PosterSlot";
import { titleLevelOf, type RemotePayload } from "./levels";

type OpenMenu = "type" | "genre" | "sort" | null;

export type DiscoverProps = {
  session: Session;
  state: SessionState;
  push: (level: NewLevel<RemotePayload>) => string;
};

export function Discover({ session, state, push }: DiscoverProps) {
  const snapshot = state.snapshot;
  const feeds = useSyncExternalStore(
    session.feeds.subscribe,
    session.feeds.getSnapshot,
  );
  const filters = useSyncExternalStore(
    session.discoverFilters.subscribe,
    session.discoverFilters.get,
  );

  const addonChoice = useSyncExternalStore(
    session.addonDiscover.subscribe,
    session.addonDiscover.get,
  );
  const sourceAddon = useMemo(() => discoverAddonOf(snapshot), [snapshot]);
  // `null` where TMDB is in effect.
  const view = useMemo(
    () => (sourceAddon ? addonDiscoverView(sourceAddon, filters.kind, addonChoice) : null),
    [sourceAddon, filters.kind, addonChoice],
  );

  const [openMenu, setOpenMenu] = useState<OpenMenu>(null);
  const filtersRef = useRef<HTMLDivElement | null>(null);

  const genres = useMemo(
    () => discoverGenreOptions("host", filters.kind),
    [filters.kind],
  );
  const sorts = useMemo(
    () => discoverSortOptions("host", filters.kind),
    [filters.kind],
  );

  const selectedGenre =
    genres.find((option) => option.id === filters.genreId) ?? genres[0]!;
  const selectedSort =
    sorts.find((option) => option.id === filters.sortId) ?? sorts[0]!;

  useEffect(() => {
    const next = reconcileDiscoverFilters({
      nextKind: filters.kind,
      genreId: filters.genreId,
      sortId: filters.sortId,
      source: "host",
    });
    if (next.genreId !== filters.genreId || next.sortId !== filters.sortId) {
      session.discoverFilters.set(next);
    }
  }, [filters.genreId, filters.kind, filters.sortId, session]);

  useEffect(() => {
    if (openMenu === null) {
      return;
    }
    const onPointerDown = (event: PointerEvent) => {
      if (
        filtersRef.current &&
        event.target instanceof Node &&
        !filtersRef.current.contains(event.target)
      ) {
        setOpenMenu(null);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  }, [openMenu]);

  // A menu of the old source's must not stay down over the new one.
  useEffect(() => {
    setOpenMenu(null);
  }, [sourceAddon?.id]);

  const tmdbRead = useMemo(
    () =>
      snapshot !== null
        ? marqueeDiscoverRead({
            source: "host",
            kind: filters.kind,
            genre: selectedGenre,
            sort: selectedSort,
            previewAddonId: "",
          })
        : null,
    [filters.kind, selectedGenre, selectedSort, snapshot],
  );
  const addonRead = useMemo(() => (view ? addonDiscoverRead(view) : null), [view]);
  // `null` where the source Addon has no Catalog of this Type.
  const readPlan = view ? addonRead : tmdbRead;
  const pageable = addonRead?.pageable ?? true;

  useEffect(() => {
    if (!readPlan || session.discoverFilters.get() !== filters) {
      return;
    }
    session.feeds.read(readPlan.key, readPlan.first, readPlan.next);
  }, [filters, readPlan, session]);

  const watchedFilmKeys = useMemo(
    () => watchedFilmKeysOf(snapshot?.watchProgress ?? []),
    [snapshot?.watchProgress],
  );

  const feed = (readPlan ? feeds.rows.get(readPlan.key) : null) ?? blankFeed();
  const reading = readPlan !== null && feeds.reading.has(readPlan.key);
  const stateOf = feedState(feed, reading);
  const body = !view
    ? discoverGridBody(feed, stateOf)
    : view.catalog
      ? addonDiscoverBody(feed, stateOf, pageable)
      : "empty";
  const paging = gridPaging({
    done: feed.done,
    failure: feed.failure,
    pageable,
    reading,
    count: feed.items.length,
  });

  const pageTarget: PageState | null = readPlan !== null ? paging.page : null;
  const gridRef = useGridEnd({
    count: feed.items.length,
    page: pageTarget,
    reading: paging.reading,
    onReach: () => {
      if (readPlan !== null) {
        session.feeds.more(readPlan.key);
      }
    },
  });

  const pickKind = (nextKind: DiscoverKind) => {
    setOpenMenu(null);
    if (view) {
      session.addonDiscover.set(addonDiscoverOnType(view, nextKind));
    }
    session.discoverFilters.set(
      reconcileDiscoverFilters({
        nextKind,
        genreId: filters.genreId,
        sortId: filters.sortId,
        source: "host",
      }),
    );
  };

  const pickGenre = (genreId: string) => {
    setOpenMenu(null);
    session.discoverFilters.set({ ...filters, genreId });
  };

  const pickSort = (sortId: string) => {
    setOpenMenu(null);
    session.discoverFilters.set({
      ...filters,
      sortId: sortId as DiscoverSortKey,
    });
  };

  const openMeta = (meta: MetaPreview) => {
    push(titleLevelOf(view?.addon.id ?? null, meta));
  };

  const openChoices = (menu: DiscoverMenu, addonId: string) => {
    setOpenMenu(null);
    push(discoverMenuLevel(menu, addonId));
  };

  const emptyCopy = !view
    ? discoverEmptyCopy(selectedGenre)
    : view.catalog
      ? addonDiscoverEmptyCopy(view)
      : addonDiscoverNoCatalogCopy(view);
  const readOnCopy = discoverReadOnCopy();

  return (
    <section
      className="mq-remote-screen"
      aria-label="Discover"
      data-testid="remote-discover"
    >
      <header className="mq-remote-large-head">
        <div className="mq-remote-large-head-titles">
          <h1 className="mq-remote-large-title">Discover</h1>
          {snapshot !== null ? <p className="mq-remote-large-subtitle">From {view?.addon.name ?? "TMDB"}</p> : null}
        </div>
      </header>

      {snapshot === null ? (
        <p className="mq-remote-waiting" role="status">
          Waiting for the Host…
        </p>
      ) : (
        <>
          <div
            className="mq-remote-filters"
            ref={filtersRef}
            data-source={view ? "addon" : undefined}
            data-testid="discover-filters"
          >
            <Dropdown
              label="Type"
              hideLabel
              open={openMenu === "type"}
              onOpenChange={(next) => setOpenMenu(next ? "type" : null)}
              options={DISCOVER_TYPES.map((item) => ({ id: item.id, label: item.label }))}
              selected={filters.kind}
              onSelect={(id) => pickKind(id as DiscoverKind)}
            />
            {view ? (
              <>
                {view.catalog ? (
                  <Dropdown
                    label="Catalog"
                    open={false}
                    onOpenChange={() => openChoices("catalog", view.addon.id)}
                    options={view.catalogs}
                    selected={view.catalog.id}
                    onSelect={() => {}}
                  />
                ) : null}
                {view.filter !== null ? (
                  <Dropdown
                    label="Filter"
                    open={false}
                    onOpenChange={() => openChoices("filter", view.addon.id)}
                    options={view.filters}
                    selected={view.filter}
                    onSelect={() => {}}
                  />
                ) : null}
              </>
            ) : (
              <>
                <Dropdown
                  label="Genre"
                  hideLabel
                  open={openMenu === "genre"}
                  onOpenChange={(next) => setOpenMenu(next ? "genre" : null)}
                  options={genres.map((item) => ({ id: item.id, label: item.label }))}
                  selected={selectedGenre.id}
                  onSelect={pickGenre}
                />
                <Dropdown
                  label="Sort"
                  hideLabel
                  open={openMenu === "sort"}
                  onOpenChange={(next) => setOpenMenu(next ? "sort" : null)}
                  options={sorts.map((item) => ({ id: item.id, label: item.label }))}
                  selected={selectedSort.id}
                  onSelect={pickSort}
                />
              </>
            )}
          </div>

          <DiscoverGridBodyView
            body={body}
            metas={feed.items}
            gridRef={gridRef as Ref<HTMLDivElement>}
            reading={reading}
            failureReason={feed.failure ? explain(feed.failure) : null}
            emptyCopy={emptyCopy}
            sourceName={view?.addon.name ?? "Discover"}
            readOnCopy={readOnCopy}
            watchedFilmKeys={watchedFilmKeys}
            onOpen={openMeta}
            onRetry={() => {
              if (readPlan !== null) {
                session.feeds.more(readPlan.key);
              }
            }}
            onReadOn={() => {
              if (readPlan !== null) {
                session.feeds.more(readPlan.key);
              }
            }}
          />
        </>
      )}
    </section>
  );
}

function DiscoverGridBodyView({
  body,
  metas,
  gridRef,
  reading,
  failureReason,
  emptyCopy,
  sourceName,
  readOnCopy,
  watchedFilmKeys,
  onOpen,
  onRetry,
  onReadOn,
}: {
  body: ReturnType<typeof discoverGridBody>;
  metas: readonly MetaPreview[];
  gridRef: Ref<HTMLDivElement>;
  reading: boolean;
  failureReason: string | null;
  emptyCopy: { title: string; body: string };
  /** Who the failure notice names. */
  sourceName: string;
  readOnCopy: { title: string; body: string; actionLabel: string };
  watchedFilmKeys: ReadonlySet<string>;
  onOpen: (meta: MetaPreview) => void;
  onRetry: () => void;
  onReadOn: () => void;
}) {
  let content: ReactNode = null;

  if (body === "loading") {
    content = (
      <p className="mq-remote-waiting" role="status" data-testid="discover-loading">
        Reading Discover…
      </p>
    );
  } else if (body === "empty") {
    content = (
      <div data-testid="discover-empty">
        <EmptyState icon="compass" title={emptyCopy.title} body={emptyCopy.body} />
      </div>
    );
  } else if (body === "read-on") {
    content = (
      <div data-testid="discover-read-on">
        <EmptyState
          icon="compass"
          title={readOnCopy.title}
          body={readOnCopy.body}
          action={{ label: readOnCopy.actionLabel, onPress: onReadOn }}
        />
      </div>
    );
  } else if (body === "cards") {
    content = (
      <>
        <div className="mq-remote-grid" data-testid="discover-grid">
          {metas.map((meta) => (
            <PosterSlot
              key={meta.id}
              name={meta.name}
              poster={meta.poster}
              testId={`discover-card-${meta.id}`}
              watched={watchedFilmKeys.has(`${meta.type}:${meta.id}`)}
              gridCard
              onPress={() => onOpen(meta)}
            />
          ))}
        </div>

        {reading ? (
          <p className="mq-remote-grid-status" role="status">
            Reading on…
          </p>
        ) : null}
      </>
    );
  }

  return (
    <div ref={gridRef}>
      {content}
      {failureReason ? (
        <div className="mq-remote-row-notice" data-testid="discover-failure">
          <PhoneAddonNotice
            title={sourceName}
            reason={failureReason}
            disabled={reading}
            onRetry={onRetry}
          />
        </div>
      ) : null}
    </div>
  );
}
