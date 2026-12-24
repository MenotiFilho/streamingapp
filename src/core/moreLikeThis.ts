/**
 * *More like this* on a Title page (#534): the source Addon's Catalog asked for
 * Titles like this one. Both clients decide with this.
 */

import { actionKey } from "./actionKey";
import { answeredCatalogs } from "./answers";
import { titleRowsOn } from "./controls";
import { discoverAddonOf } from "./marqueeDiscover";
import type { Ask } from "./store";
import type { Action, AddonCatalog, MetaPreview, Snapshot, Title } from "./wire";

const SIMILAR = "similar";

/** How many Titles' rows are kept, so a long session does not pile them up. */
const KEPT = 20;

export type MoreLikeThisQuestion = {
  key: string;
  /** The Addon asked, which also opens the cards. */
  addon: string;
  action: Action;
  /** The Title asked about, to leave it out of its own row. */
  title: Pick<Title, "id" | "type">;
};

/** A Catalog that needs `similar` and nothing else. */
function answersSimilar(catalog: AddonCatalog): boolean {
  const required = catalog.extra.filter((prop) => prop.isRequired);
  return required.length === 1 && required[0]!.name === SIMILAR;
}

/**
 * What to ask for this Title's row, or `null` for no row and no request. It is
 * the one place that decides whether to ask at all.
 */
export function moreLikeThisQuestion(
  title: Title,
  snapshot: Snapshot | null,
): MoreLikeThisQuestion | null {
  const source = discoverAddonOf(snapshot);
  if (!source || title.key.kind !== "tmdb" || !titleRowsOn(snapshot).moreLikeThis) {
    return null;
  }
  const catalog = source.catalogs.find(
    (held) => held.type === title.type && answersSimilar(held),
  );
  if (!catalog) {
    return null;
  }
  const action: Action = {
    type: "browse_catalog",
    addon: source.id,
    catalog: { type: catalog.type, id: catalog.id },
    extra: [{ name: SIMILAR, value: `tmdb:${title.key.id}` }],
  };
  return {
    key: actionKey(action),
    addon: source.id,
    action,
    title: { id: `tmdb:${title.key.id}`, type: title.type },
  };
}

/** The Addon's cards without the Title itself and without repeats. */
export function moreLikeThisCards(
  title: Pick<Title, "id" | "type">,
  metas: readonly MetaPreview[],
): MetaPreview[] {
  const seen = new Set([`${title.type}:${title.id}`]);
  return metas.filter((meta) => {
    const key = `${meta.type}:${meta.id}`;
    if (seen.has(key)) {
      return false;
    }
    seen.add(key);
    return true;
  });
}

/**
 * The rows the Session has been answered, so a Title is asked once. A failure is
 * not kept: opening the Title again is the retry.
 */
export class MoreLikeThisStore {
  private readonly answers = new Map<string, MetaPreview[]>();

  constructor(private readonly ask: Ask) {}

  held(question: MoreLikeThisQuestion): MetaPreview[] | undefined {
    return this.answers.get(question.key);
  }

  async read(question: MoreLikeThisQuestion): Promise<MetaPreview[]> {
    const held = this.held(question);
    if (held) {
      return held;
    }
    // `ask` joins an ask still on its way and raises no alert: nobody pressed.
    const { response } = await this.ask(question.action);
    const row = answeredCatalogs(response)[0];
    if (!row || row.failure) {
      return [];
    }
    const cards = moreLikeThisCards(question.title, row.metas);
    this.answers.delete(question.key);
    this.answers.set(question.key, cards);
    for (const old of this.answers.keys()) {
      if (this.answers.size <= KEPT) {
        break;
      }
      this.answers.delete(old);
    }
    return cards;
  }
}
