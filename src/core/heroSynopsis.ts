/**
 * The synopsis the hero asks the Host for, where the Catalog sends none (#445).
 *
 * The answer is a whole Title, served through the Title cache (ADR-0038). Each
 * Title is asked once per Session, whatever came of it, so a turn of the hero or
 * a Back to Home asks nothing again. Answers are held by Title, so a late one is
 * only ever drawn under its own.
 */

import { answeredTitle } from "./answers";
import { heroSlideTitle, synopsisKey, synopsisOf, type HeroSlideItem } from "./homeHero";
import { continueOpening } from "./rowGrid";
import { SnapshotStore, sameMap, type Ask } from "./store";
import { discoveredKeyOf, openTitleAction } from "./title";
import type { Action } from "./wire";

/** The question a slide's Title is opened with, or null where it names none. */
function titleQuestion(slide: HeroSlideItem): Action | null {
  if (slide.kind === "catalog") {
    const { type, id } = slide.meta;
    return openTitleAction(slide.addon, { type, id }, slide.meta);
  }
  const { addon, preview } = continueOpening(slide.entry);
  if (addon) {
    return openTitleAction(addon, { type: preview.type, id: preview.id });
  }
  const key = discoveredKeyOf(preview.id);
  return key && { type: "open_discovered_title", key, kind: preview.type };
}

export class HeroSynopsisStore extends SnapshotStore<ReadonlyMap<string, string>> {
  private readonly asked = new Set<string>();

  constructor(private readonly ask: Ask) {
    super(new Map());
  }

  /** The hero is showing `slide` with `synopsis`: ask for one where it has none. */
  want(slide: HeroSlideItem, synopsis: string | null): void {
    const key = synopsisKey(heroSlideTitle(slide));
    if (synopsis !== null || this.asked.has(key)) {
      return;
    }
    const question = titleQuestion(slide);
    if (question) {
      this.asked.add(key);
      void this.keep(key, question);
    }
  }

  private async keep(key: string, question: Action): Promise<void> {
    // `ask` raises no alert: nobody pressed anything.
    const { response } = await this.ask(question);
    const found = synopsisOf(answeredTitle(response)?.description);
    if (found !== null) {
      const next = new Map(this.getSnapshot()).set(key, found);
      this.publishSnapshot(next, (previous) => sameMap(previous, next));
    }
  }
}
