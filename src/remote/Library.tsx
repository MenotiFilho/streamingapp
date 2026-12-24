import { useEffect, useState } from "react";

import {
  answeredAccount,
  libraryAddon,
  libraryExpired,
  libraryFailure,
  libraryPreview,
} from "../core/accountLibrary";
import { explain } from "../core/errors";
import { cardKey } from "../core/cardMenu";
import { useLibrary } from "../core/react/useLibrary";
import {
  LIBRARY_FILTERS,
  LIBRARY_SIGNED_OUT_BODY,
  LIBRARY_SUBTITLE,
  filterLibraryEntries,
  libraryEmptyCopy,
  libraryEntryProgress,
  libraryEntryWatched,
  type LibraryFilter,
} from "../core/marqueeLibrary";
import type { NewLevel } from "../core/navigation";
import type { Session, SessionState } from "../core/session";
import { Chip } from "../kit/Chip";
import { EmptyState } from "../kit/EmptyState";
import { PhoneAddonNotice } from "../kit/phone/PhoneAddonNotice";
import { PhonePoster } from "../kit/phone/PhonePoster";
import { libraryCardMenuLevel, titleLevelOf, type RemotePayload } from "./levels";
import { StremioSignIn } from "./StremioSignIn";
import { StremioSignInForm } from "./StremioSignInForm";

export type LibraryProps = {
  session: Session;
  state: SessionState;
  push: (level: NewLevel<RemotePayload>) => string;
};

export function Library({ session, state, push }: LibraryProps) {
  const snapshot = state.snapshot;
  const held = snapshot?.protection.stremioHeld ?? false;

  return (
    <section
      className="mq-remote-screen"
      aria-label="Library"
      data-testid="remote-library"
    >
      <header className="mq-remote-large-head">
        <div className="mq-remote-large-head-titles">
          <h1 className="mq-remote-large-title">Library</h1>
          <p className="mq-remote-large-subtitle">{LIBRARY_SUBTITLE}</p>
        </div>
      </header>

      {snapshot === null ? (
        <p className="mq-remote-waiting" role="status">
          Waiting for the Host…
        </p>
      ) : held ? (
        <LibraryRoom session={session} state={state} push={push} />
      ) : (
        <div className="mq-remote-gate" data-testid="remote-library-gate">
          <h2 className="mq-remote-gate-title">Sign in to Stremio</h2>
          <p className="mq-remote-gate-body">{LIBRARY_SIGNED_OUT_BODY}</p>
          <StremioSignIn session={session} state={state}>
            <StremioSignInForm session={session} />
          </StremioSignIn>
        </div>
      )}
    </section>
  );
}

function LibraryRoom({
  session,
  state,
  push,
}: {
  session: Session;
  state: SessionState;
  push: (level: NewLevel<RemotePayload>) => string;
}) {
  const snapshot = state.snapshot;
  const [filter, setFilter] = useState<LibraryFilter>("all");
  const { store, state: held } = useLibrary(session, snapshot);
  const library = held.answer;
  const error = held.refused;
  const reading = held.reading;

  // Each visit asks again: the account is written by other clients too.
  useEffect(() => {
    void store.read();
  }, [store]);

  // An approval of a Sign-in code shows only in the account answering again.
  // Read aside, so a refusal leaves the code on the screen.
  const readAgain = async () => answeredAccount(await store.read(true)) !== null;
  const load = () => void store.read();

  const failure = libraryFailure(library, error);
  const expired = libraryExpired(failure);
  const entries = store.entries();
  const addons = snapshot?.addons ?? [];
  const watchProgress = snapshot?.watchProgress ?? [];
  const filtered = filterLibraryEntries(entries, filter);
  const emptyCopy = libraryEmptyCopy(filter);

  if (library === null && !failure) {
    return (
      <p className="mq-remote-waiting" role="status" data-testid="library-loading">
        Reading your Library…
      </p>
    );
  }

  return (
    <>
      <div className="mq-remote-chips" data-testid="library-filters">
        {LIBRARY_FILTERS.map((item) => (
          <Chip
            key={item.id}
            selected={filter === item.id}
            data-testid={`library-filter-${item.id}`}
            onClick={() => setFilter(item.id)}
          >
            {item.label}
          </Chip>
        ))}
      </div>

      {expired ? (
        <div className="mq-remote-gate" data-testid="library-expired">
          <h2 className="mq-remote-gate-title">Stremio session expired</h2>
          <p className="mq-remote-gate-body" role="alert">
            {failure ? explain(failure) : "Your Stremio session has expired."}
          </p>
          <StremioSignIn session={session} state={state} checkSignedIn={readAgain}>
            <StremioSignInForm session={session} onSignedIn={load} />
          </StremioSignIn>
        </div>
      ) : (
        <>
          {failure ? (
            <div className="mq-remote-row-notice" data-testid="remote-library-failure">
              <PhoneAddonNotice
                title="Stremio Library"
                reason={explain(failure)}
                disabled={reading}
                onRetry={load}
              />
            </div>
          ) : null}

          {filtered.length > 0 ? (
            <div className="mq-remote-grid" data-testid="library-grid" data-card-list>
              {filtered.map((entry) => {
                const addon = libraryAddon(addons, entry);
                const watched = libraryEntryWatched(entry, watchProgress);
                const progress = libraryEntryProgress(entry, watched);
                const preview = libraryPreview(entry);
                return (
                  <div
                    key={`${entry.type}/${entry.id}`}
                    className="mq-remote-poster-slot"
                    data-watched={watched || undefined}
                  >
                    <PhonePoster
                      name={entry.name}
                      poster={entry.poster}
                      progress={progress}
                      testId={`library-card-${entry.id}`}
                      cardKey={cardKey(entry)}
                      onMenu={(card) =>
                        push(libraryCardMenuLevel(entry, card, addon?.id ?? null))
                      }
                      onPress={() => {
                        if (!addon) {
                          return;
                        }
                        push(titleLevelOf(addon.id, preview));
                      }}
                    />
                    {watched ? (
                      <span
                        className="mq-remote-poster-badge"
                        data-tone="accent"
                        aria-hidden="true"
                      >
                        Watched
                      </span>
                    ) : null}
                  </div>
                );
              })}
            </div>
          ) : !reading ? (
            <div data-testid="remote-library-empty">
              <EmptyState
                icon="library"
                title={emptyCopy.title}
                body={emptyCopy.body}
              />
            </div>
          ) : null}
        </>
      )}
    </>
  );
}
