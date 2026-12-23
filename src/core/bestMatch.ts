/**
 * Search's *Best match* row (#449): which Titles match the query by name, in
 * what order, one card per Title. One rule for both clients, asking the Host
 * nothing: it reads the answers already held.
 */

import type { MetaPreview } from "./wire";

export const BEST_MATCH_LIMIT = 10;

/** One answered row, in its source's own order; `addon` is null for TMDB. */
export type SourceRow = { addon: string | null; metas: readonly MetaPreview[] };

export type BestCard = {
  /** Stable for as long as the card is shown. */
  key: string;
  /** What the card draws; it does not change once shown. */
  meta: MetaPreview;
  /** What a press opens: an Addon's copy before TMDB's. */
  open: { addon: string | null; meta: MetaPreview };
  /** Everything this Title is known by, to recognise it in a later answer. */
  same: readonly string[];
};

/** A Watch progress or Continue watching entry, as far as its ids go. */
type Linked = { title: { type: string; id: string }; aliases?: readonly string[] };

/** The groups of `type:id` spellings the Host says are one Title (ADR-0048). */
export function linkedIdsOf(entries: readonly Linked[]): string[][] {
  return entries
    .filter((entry) => (entry.aliases?.length ?? 0) > 0)
    .map(({ title, aliases = [] }) => [title.id, ...aliases].map((id) => `${title.type}:${id}`));
}

const LEADING_ARTICLE = /^(the|an|a|os|o|as|um|uma) (?=.)/;

/** Case, accents and a leading article aside, with `mark` standing for punctuation. */
function plain(text: string, mark: " " | ""): string {
  return text
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s]+/gu, mark)
    .replace(/\s+/g, " ")
    .trim()
    .replace(LEADING_ARTICLE, "");
}

/** Lower is better: exact, start, whole word, part; Infinity for no match. */
function band(name: string, query: string): number {
  if (!query) {
    return Infinity;
  }
  if (name === query) {
    return 0;
  }
  if (name.startsWith(query)) {
    return 1;
  }
  if (` ${name} `.includes(` ${query} `)) {
    return 2;
  }
  return name.includes(query) ? 3 : Infinity;
}

/** The better band of the two ways to read punctuation: `Spider-Man` is both. */
function nameBand(name: string, query: string): number {
  return Math.min(
    ...([" ", ""] as const).map((mark) => band(plain(name, mark), plain(query, mark))),
  );
}

/**
 * Previews carry no link between `tt…` and `tmdb:…`, so type, name and year
 * stand in for one (`sameTitle`). A missing year matches nothing.
 */
function sameByName(meta: MetaPreview): string | null {
  const year = meta.releaseInfo?.match(/\d{4}/)?.[0];
  const name = plain(meta.name, " ").replaceAll(" ", "");
  return year && name ? `${meta.type}|${name}|${year}` : null;
}

/** The sources whose ids a set of spellings holds: `tt`, `tmdb:`, an Addon's own. */
function sourcesOf(same: Iterable<string>): Set<string> {
  return new Set(
    [...same]
      .filter((key) => !key.includes("|"))
      .map((key) => key.slice(key.indexOf(":") + 1).replace(/\d.*$/, "")),
  );
}

/**
 * Whether two sets of spellings are one Title. An id they share says so. A name
 * and year they share says so only across sources: within one, two ids are two
 * Titles.
 */
function sameTitle(a: ReadonlySet<string>, b: ReadonlySet<string>): boolean {
  const shared = [...a].filter((key) => b.has(key));
  if (shared.some((key) => !key.includes("|"))) {
    return true;
  }
  const held = sourcesOf(b);
  return shared.length > 0 && ![...sourcesOf(a)].some((source) => held.has(source));
}

type Group = {
  same: Set<string>;
  copies: { addon: string | null; meta: MetaPreview }[];
  /** The best of its copies' name bands; Infinity when none matches. */
  band: number;
  position: number;
  rows: Set<number>;
};

/** Every copy of every Title, gathered under whatever any two of them share. */
function gather(
  query: string,
  rows: readonly SourceRow[],
  links: readonly string[][],
): Group[] {
  const groups = new Set<Group>();
  const known = new Map<string, Set<Group>>();
  rows.forEach(({ addon, metas }, row) => {
    metas.forEach((meta, position) => {
      const id = `${meta.type}:${meta.id}`;
      const names = sameByName(meta);
      const same = [
        id,
        ...links.filter((link) => link.includes(id)).flat(),
        ...(names ? [names] : []),
      ];
      const group: Group = {
        same: new Set(same),
        copies: [{ addon, meta }],
        band: nameBand(meta.name, query),
        position,
        rows: new Set([row]),
      };
      for (const other of new Set(same.flatMap((key) => [...(known.get(key) ?? [])]))) {
        if (!groups.has(other) || !sameTitle(group.same, other.same)) {
          continue;
        }
        other.same.forEach((key) => group.same.add(key));
        group.copies.unshift(...other.copies);
        group.band = Math.min(group.band, other.band);
        group.position = Math.min(group.position, other.position);
        other.rows.forEach((index) => group.rows.add(index));
        groups.delete(other);
      }
      groups.add(group);
      group.same.forEach((key) => known.set(key, (known.get(key) ?? new Set()).add(group)));
    });
  });
  return [...groups];
}

/** Films before series where nothing else separates them. */
function kindOrder(type: string): number {
  return type === "movie" ? 0 : type === "series" ? 1 : 2;
}

/**
 * The matching Titles, best first: by how the name matches; then by popularity,
 * which is only each source's own order (the best place in any row, then the
 * number of rows); then films before series.
 */
export function rankBestMatches(
  query: string,
  rows: readonly SourceRow[],
  links: readonly string[][],
): BestCard[] {
  return gather(query, rows, links)
    .flatMap((group) => {
      const copy = group.copies.find(({ addon }) => addon !== null) ?? group.copies[0];
      return group.band === Infinity || !copy ? [] : [{ group, copy }];
    })
    .sort(
      (a, b) =>
        a.group.band - b.group.band ||
        a.group.position - b.group.position ||
        b.group.rows.size - a.group.rows.size ||
        kindOrder(a.copy.meta.type) - kindOrder(b.copy.meta.type),
    )
    .map(({ group, copy }) => ({
      key: `${copy.meta.type}:${copy.meta.id}`,
      meta: copy.meta,
      open: copy,
      same: [...group.same],
    }));
}

/**
 * What the row shows after a new ranking: the shown cards in their places, the
 * new Titles after them up to the limit. A shown TMDB card takes the Addon's
 * copy to open once one answers. Returns `shown` itself when nothing changed.
 */
export function keepShown(
  shown: readonly BestCard[],
  ranked: readonly BestCard[],
): readonly BestCard[] {
  const next = [...shown];
  let changed = false;
  for (const card of ranked) {
    const same = new Set(card.same);
    const at = next.findIndex((held) => sameTitle(new Set(held.same), same));
    const held = next[at];
    if (!held) {
      if (next.length < BEST_MATCH_LIMIT) {
        next.push(card);
        changed = true;
      }
    } else if (held.open.addon === null && card.open.addon !== null) {
      next[at] = { ...held, open: card.open, same: [...new Set([...held.same, ...card.same])] };
      changed = true;
    }
  }
  return changed ? next : shown;
}
