import { useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import {
  answeredAccount,
  libraryAddon,
  libraryExpired,
  libraryFailure,
  libraryPreview,
} from "../../core/accountLibrary";
import { explain } from "../../core/errors";
import {
  LIBRARY_FILTERS,
  LIBRARY_SIGNED_OUT_BODY,
  LIBRARY_SUBTITLE,
  filterLibraryEntries,
  libraryEmptyCopy,
  libraryEntryProgress,
  libraryEntryWatched,
  type LibraryFilter,
} from "../../core/marqueeLibrary";
import { useLibrary } from "../../core/react/useLibrary";
import { AddonNotice } from "../../kit/AddonNotice";
import { Chip } from "../../kit/Chip";
import { EmptyState } from "../../kit/EmptyState";
import { Poster } from "../../kit/Poster";
import { ScreenTitle } from "../../kit/ScreenTitle";
import { Spinner } from "../../kit/Spinner";
import { ScreenCovered, useShell } from "../context";
import { focusAndReveal } from "../reveal";
import { lookHintHandlers, useLookHints } from "../useLookHints";
import { useSignInLanding } from "../useSignInLanding";
import { useMarqueeTitleOpener as useTitleOpener } from "./MarqueeTitle";
import { useLibraryCardMenu } from "./MarqueeCardMenu";
import { MarqueeSignInChoice } from "./MarqueeSignInChoice";
import { MarqueeStremioSignIn } from "./MarqueeStremioSignIn";
import "./browse.css";

/**
 * Marquee Library (`17.jpg`, `17b.jpg`):
 * - Signed-out gate using Marquee `TextField` and `Button` to sign in to Stremio (`17b.jpg`).
 * - Signed-in collection with `All` / `Movies` / `Series` filter `Chip`s and a
 *   7-column `Poster` grid with watched and progress marks (`17.jpg`).
 * - Expired Stremio sessions prompt sign-in again; empty collections show `EmptyState`.
 */
export function MarqueeLibrary() {
  const { snapshot } = useShell();
  const held = snapshot?.protection.stremioHeld ?? false;
  const onGone = useSignInLanding(held, enterLibrary);

  return (
    <section
      className="mq-browse-screen mq-library"
      data-testid="screen-library"
      data-region="library"
      data-kind="branch"
      data-label="Library"
    >
      <div className="mq-browse-head">
        <ScreenTitle title="Library" subtitle={LIBRARY_SUBTITLE} />
      </div>

      {snapshot === null ? (
        <p className="mq-browse-waiting mq-type-caption mq-text-faint" role="status">
          Waiting for the Host…
        </p>
      ) : held ? (
        <LibraryRoom />
      ) : (
        <div className="mq-library-gate" data-testid="library-gate">
          <p className="mq-library-gate-body">{LIBRARY_SIGNED_OUT_BODY}</p>
          <MarqueeSignInChoice onGone={onGone}>
            <MarqueeStremioSignIn />
          </MarqueeSignInChoice>
        </div>
      )}
    </section>
  );
}

/**
 * Choose the Library on the rail again, which lands focus as arriving does: on
 * the content once it is drawn, the rail shut meanwhile (#447).
 */
function enterLibrary() {
  document.querySelector<HTMLElement>('[data-destination="library"][data-focusable]')?.click();
}

/**
 * Where focus goes when the last card leaves the grid: the chosen filter, never
 * the rail, which opens over the page when it is focused.
 */
function useEmptiedLanding(cards: number) {
  const covered = useContext(ScreenCovered);
  const had = useRef(false);
  const owed = useRef(false);
  useLayoutEffect(() => {
    if (had.current && cards === 0) {
      owed.current = true;
    }
    had.current = cards > 0;
    if (!owed.current || covered) {
      return;
    }
    owed.current = false;
    const room = document.querySelector('[data-testid="screen-library"]');
    if (!room?.contains(document.activeElement)) {
      focusAndReveal(
        room?.querySelector<HTMLElement>('[data-region="library-filters"] [aria-pressed="true"]'),
      );
    }
  });
}

function LibraryRoom() {
  const { snapshot, session } = useShell();
  const { openTitle } = useTitleOpener();
  const cardMenu = useLibraryCardMenu();
  const look = useLookHints();
  const { store, state } = useLibrary(session, snapshot);
  const [filter, setFilter] = useState<LibraryFilter>("all");
  const library = state.answer;
  const error = state.refused;
  const loading = state.reading;

  // Each visit asks again: the account is written by other clients too.
  useEffect(() => {
    void store.read();
  }, [store]);

  // An approval of a Sign-in code shows only in the account answering again.
  // Read aside, so a refusal leaves the code on the screen.
  const readAgain = async () => answeredAccount(await store.read(true)) !== null;
  const load = () => void store.read();

  const watchProgress = snapshot?.watchProgress ?? [];
  const addons = snapshot?.addons ?? [];
  const rows = store.entries();
  const filteredEntries = useMemo(() => filterLibraryEntries(rows, filter), [state, filter]);
  const drawn = useRef(false);
  drawn.current ||= rows.length > 0;
  useEmptiedLanding(filteredEntries.length);

  const failure = libraryFailure(library, error);
  const expired = libraryExpired(failure);
  const onGone = useSignInLanding(!expired, enterLibrary);
  if (failure) {
    return (
      <div className="mq-library-failure" data-testid="library-failure">
        {expired ? (
          <>
            <p role="alert" className="mq-browse-alert">
              {explain(failure)}
            </p>
            <p className="mq-library-expired-note">
              The Stremio session has expired. Sign in again to read your Library.
            </p>
            <MarqueeSignInChoice checkSignedIn={readAgain} onGone={onGone}>
              <MarqueeStremioSignIn onSignedIn={load} />
            </MarqueeSignInChoice>
          </>
        ) : (
          <div className="mq-browse-notice-wrap">
            <AddonNotice
              addon="Stremio"
              reason={explain(failure)}
              onRetry={load}
            />
          </div>
        )}
      </div>
    );
  }

  if (!library && loading) {
    return (
      <div className="mq-browse-loading" data-testid="library-loading">
        <Spinner label="Reading the account Library…" />
      </div>
    );
  }

  if (!library) {
    return (
      <p className="mq-browse-waiting mq-type-caption mq-text-faint" role="status">
        Waiting for the Host…
      </p>
    );
  }

  // Emptied while here, the filters stay: focus has somewhere to be.
  if (rows.length === 0 && !drawn.current) {
    const empty = libraryEmptyCopy("all");
    return (
      <div className="mq-browse-empty-stage" data-testid="library-empty">
        <EmptyState icon="library" title={empty.title} body={empty.body} />
      </div>
    );
  }

  const empty = libraryEmptyCopy(filter);

  return (
    <>
      <div
        className="mq-library-filters"
        data-region="library-filters"
        data-kind="row"
        data-label="Filter Library"
      >
        {LIBRARY_FILTERS.map((option) => (
          <Chip
            key={option.id}
            selected={filter === option.id}
            data-testid={`library-filter-${option.id}`}
            onClick={() => setFilter(option.id)}
          >
            {option.label}
          </Chip>
        ))}
      </div>

      {filteredEntries.length === 0 ? (
        <div className="mq-browse-empty-stage" data-testid="library-empty">
          <EmptyState
            icon="library"
            title={empty.title}
            body={empty.body}
            action={
              empty.canReset
                ? { label: "Show all", onPress: () => setFilter("all") }
                : undefined
            }
          />
        </div>
      ) : (
        <div className="mq-browse-grid-port">
          <ul
            data-card-list
            className="mq-poster-grid"
            data-testid="library-grid"
            data-region="library-grid"
            data-kind="grid"
            data-label="Library titles"
          >
            {filteredEntries.map((entry) => {
              const addon = libraryAddon(addons, entry);
              const preview = libraryPreview(entry);
              const watched = libraryEntryWatched(entry, watchProgress);
              const progress = libraryEntryProgress(entry, watched);
              return (
                <li key={entry.id} className="mq-poster-grid-item">
                  <Poster
                    {...cardMenu(entry, addon ? () => openTitle(addon.id, preview) : null)}
                    {...lookHintHandlers(look, {
                      addon: addon?.id ?? null,
                      type: preview.type,
                      id: preview.id,
                    })}
                    className="mq-browse-card"
                    data-testid={`library-card-${entry.id}`}
                    name={entry.name}
                    poster={entry.poster}
                    watched={watched}
                    progress={progress}
                    onClick={addon ? () => openTitle(addon.id, preview) : undefined}
                  />
                </li>
              );
            })}
          </ul>
        </div>
      )}
    </>
  );
}
