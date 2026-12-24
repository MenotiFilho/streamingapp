import { initialsOf } from "../../core/titleExtras";
import type { Person } from "../../core/wire";
import { CardFrame } from "../../kit/CardFrame";
import { useArtChain } from "../../kit/cards";
import { useShownFocus } from "../../kit/controlsFocus";
import { Carousel } from "../carousel/Carousel";

/**
 * The cast, one row for a film and a series. Its cards are list items that take
 * focus, so the D-pad can walk and scroll the row, and are not buttons: they
 * open nothing yet.
 */
export function MarqueeCast({ cast }: { cast: readonly Person[] }) {
  if (cast.length === 0) {
    return null;
  }
  return (
    <Carousel
      as="ul"
      className="mq-title-cast"
      aria-label="Cast"
      data-testid="title-cast"
      data-region="title-cast"
      data-kind="row"
      data-label="Cast"
    >
      {cast.map((person, index) => (
        <CastCard key={`${person.tmdbId ?? person.name}-${index}`} person={person} />
      ))}
    </Carousel>
  );
}

function CastCard({ person }: { person: Person }) {
  const focus = useShownFocus<HTMLLIElement>({});
  const [photo, fail] = useArtChain([person.photo]);

  return (
    <li {...focus.focusProps} className="mq-card mq-cast-card" tabIndex={0} data-focusable>
      <span className="mq-cast-photo">
        <CardFrame kind="poster" shown={focus.shown}>
          {photo ? (
            <img
              className="mq-card-art"
              src={photo}
              alt=""
              loading="lazy"
              draggable={false}
              onError={() => fail(photo)}
            />
          ) : (
            <span className="mq-card-plate mq-cast-initials" aria-hidden="true">
              {initialsOf(person.name)}
            </span>
          )}
        </CardFrame>
      </span>
      <span className="mq-cast-name">{person.name}</span>
      {person.character ? (
        <span className="mq-cast-character">{person.character}</span>
      ) : null}
    </li>
  );
}
