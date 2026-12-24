import { useMemo } from "react";

import { useMoreLikeThis } from "../core/react/useMoreLikeThis";
import { watchedFilmKeysOf } from "../core/title";
import { initialsOf, titleScores } from "../core/titleExtras";
import type { Session, SessionState } from "../core/session";
import type { MetaPreview, Person, Rating, Title } from "../core/wire";
import { PhoneArt } from "../kit/phone/controls";
import { PhoneRowHeader } from "../kit/phone/PhoneRowHeader";
import { PosterSlot } from "./PosterSlot";

/** Two lines at most; a score that does not fit is hidden whole, the last first. */
export function TitleScores({ ratings }: { ratings: readonly Rating[] }) {
  const scores = titleScores(ratings);
  if (scores.length === 0) {
    return null;
  }
  return (
    <ul className="mq-remote-title-scores" aria-label="Scores">
      {scores.map((score) => (
        <li key={score.source}>{`${score.label} ${score.value}`}</li>
      ))}
    </ul>
  );
}

/** The cast. Its cards are list items, not buttons: they open nothing yet. */
export function TitleCast({ cast }: { cast: readonly Person[] }) {
  if (cast.length === 0) {
    return null;
  }
  return (
    <section className="mq-remote-row mq-remote-title-row" data-testid="title-cast">
      <div className="mq-remote-row-head">
        <PhoneRowHeader title="Cast" />
      </div>
      <ul className="mq-remote-track mq-remote-cast" aria-label="Cast" data-kept-scroll="cast">
        {cast.map((person, index) => (
          <li key={`${person.tmdbId ?? person.name}-${index}`} className="mq-remote-cast-card">
            <span className="mq-remote-cast-photo">
              <PhoneArt
                src={person.photo}
                lazy
                className="mq-ph-cover"
                fallback={
                  <span className="mq-ph-plate" aria-hidden="true">
                    {initialsOf(person.name)}
                  </span>
                }
              />
            </span>
            <span className="mq-remote-cast-name">{person.name}</span>
            {person.character ? (
              <span className="mq-remote-cast-character">{person.character}</span>
            ) : null}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The last row; nothing at all until it has cards. */
export function TitleMoreLikeThis({
  title,
  session,
  state,
  onOpen,
}: {
  title: Title;
  session: Session;
  state: SessionState;
  onOpen: (addon: string, preview: MetaPreview) => void;
}) {
  const { snapshot } = state;
  const row = useMoreLikeThis(title, snapshot, session);
  const watched = useMemo(
    () => watchedFilmKeysOf(snapshot?.watchProgress ?? []),
    [snapshot?.watchProgress],
  );
  if (!row) {
    return null;
  }
  return (
    <section className="mq-remote-row mq-remote-title-row">
      <div className="mq-remote-row-head">
        <PhoneRowHeader title="More like this" />
      </div>
      <div className="mq-remote-track" data-testid="title-similar" data-kept-scroll="similar">
        {row.cards.map((meta) => (
          <PosterSlot
            key={`${meta.type}:${meta.id}`}
            name={meta.name}
            poster={meta.poster}
            testId={`similar-card-${meta.id}`}
            watched={watched.has(`${meta.type}:${meta.id}`)}
            onPress={() => onOpen(row.addon, meta)}
          />
        ))}
      </div>
    </section>
  );
}
