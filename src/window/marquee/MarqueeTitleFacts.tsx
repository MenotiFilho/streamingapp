import { Fragment } from "react";

import { imdbBadge, titleScores } from "../../core/titleExtras";
import type { Rating } from "../../core/wire";
import { Badge } from "../../kit/Badge";
import { metaFacts, type MetaInput } from "../../kit/meta";

/**
 * The Title page's meta line: the kit's, with the certification before the year
 * and the other sources' scores after the genres. The scores are a wrapping box
 * one line high in the room the facts leave, so one that does not fit drops to
 * a hidden line whole, and every later one with it.
 */
export function MarqueeTitleMeta({
  certification,
  ratings,
  rating: imdbRating,
  ...input
}: MetaInput & { certification: string | null; ratings: readonly Rating[] }) {
  const { rating, facts } = metaFacts({ ...input, rating: imdbBadge(imdbRating ?? null, ratings) });
  const certified = certification?.trim();
  const shown = certified
    ? [{ key: "certification", text: certified }, ...facts]
    : facts;
  const scores = titleScores(ratings);
  if (!rating && shown.length === 0 && scores.length === 0) {
    return null;
  }

  const dot = <span className="mq-meta-line-dot" aria-hidden="true" />;
  return (
    <div className="mq-meta-line mq-title-meta">
      {rating ? (
        <>
          <Badge tone="imdb">IMDb</Badge>
          <span className="mq-meta-line-rating">{rating}</span>
        </>
      ) : null}
      {shown.map((fact, index) => (
        <Fragment key={fact.key}>
          {rating || index > 0 ? dot : null}
          <span className="mq-meta-line-fact" data-fact={fact.key}>
            {fact.text}
          </span>
        </Fragment>
      ))}
      {scores.length > 0 ? (
        <span className="mq-title-scores">
          {scores.map((score, index) => (
            <span key={score.source} className="mq-title-score mq-meta-line-fact">
              {rating || shown.length > 0 || index > 0 ? dot : null}
              {`${score.label} ${score.value}`}
            </span>
          ))}
        </span>
      ) : null}
    </div>
  );
}
