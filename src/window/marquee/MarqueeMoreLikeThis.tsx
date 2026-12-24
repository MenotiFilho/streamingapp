import { useMemo } from "react";

import { useMoreLikeThis } from "../../core/react/useMoreLikeThis";
import { watchedFilmKeysOf } from "../../core/title";
import type { MetaPreview, Title } from "../../core/wire";
import { Poster } from "../../kit/Poster";
import { RowHeader } from "../../kit/RowHeader";
import { Carousel } from "../carousel/Carousel";
import { useShell } from "../context";
import { lookHintHandlers, useLookHints } from "../useLookHints";

/** The Title page's last row (#534); nothing at all until it has cards. */
export function MarqueeMoreLikeThis({
  title,
  onOpen,
}: {
  title: Title;
  onOpen: (addon: string, preview: MetaPreview) => void;
}) {
  const { snapshot, session } = useShell();
  const look = useLookHints();
  const row = useMoreLikeThis(title, snapshot, session);
  const watched = useMemo(
    () => watchedFilmKeysOf(snapshot?.watchProgress ?? []),
    [snapshot?.watchProgress],
  );
  if (!row) {
    return null;
  }
  return (
    <section className="mq-title-similar">
      <RowHeader title="More like this" />
      <Carousel
        as="ul"
        className="mq-title-similar-track"
        aria-label="More like this"
        data-testid="title-similar"
        data-region="title-similar"
        data-kind="row"
        data-label="More like this"
      >
        {row.cards.map((meta) => (
          <li key={`${meta.type}:${meta.id}`}>
            <Poster
              {...lookHintHandlers(look, { addon: row.addon, type: meta.type, id: meta.id })}
              data-testid={`similar-card-${meta.id}`}
              name={meta.name}
              poster={meta.poster}
              logo={meta.logo}
              watched={watched.has(`${meta.type}:${meta.id}`)}
              onClick={() => onOpen(row.addon, meta)}
            />
          </li>
        ))}
      </Carousel>
    </section>
  );
}
