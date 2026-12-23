/**
 * When what is typed into Search is asked (#439): after a pause, or at once on
 * Enter. One rule for both clients; it only moves `SearchView.query`, which a
 * screen reads its rows by, so an older query's answer has nowhere to land.
 */

import { queryOf } from "./search";
import type { Selection } from "./selection";
import type { SearchView } from "./session";

/** How long the field rests before what it holds is asked. */
export const SEARCH_PAUSE_MS = 400;

/**
 * A lone Latin letter or digit matches nearly everything and costs one ask per
 * searchable Catalog besides TMDB's, so it waits for Enter. One CJK character
 * is a word of its own.
 */
function waitsForEnter(query: string): boolean {
  return /^[\p{Script=Latin}\p{N}]$/u.test(query.normalize("NFC"));
}

export class SearchTyping {
  private timer: ReturnType<typeof setTimeout> | null = null;
  private composing: string | null = null;

  constructor(
    private readonly view: Selection<SearchView>,
    /** Ask again whatever failed for a query whose rows are already drawn. */
    private readonly retry: (query: string) => void,
  ) {}

  /** The field's text changed. */
  type = (draft: string): void => {
    const blank = queryOf(draft) === null;
    this.view.set({ draft, query: blank ? null : this.view.get().query });
    this.wait();
  };

  /** What the input method is composing, or null once it has ended. */
  compose = (composing: string | null): void => {
    this.composing = composing;
    if (this.held()) {
      this.cancel();
    }
  };

  /** Enter. */
  submit = (): void => {
    if (this.held()) {
      return;
    }
    this.cancel();
    const query = queryOf(this.view.get().draft);
    if (query === null) {
      return;
    }
    if (query === this.view.get().query) {
      this.retry(query);
    } else {
      this.ask(query);
    }
  };

  /** The field is no longer seen: nothing is asked for it. */
  leave = (): void => {
    this.cancel();
    this.composing = null;
  };

  /** The screen is drawn anew, perhaps with words that were never asked. */
  resume = (): void => {
    this.wait();
  };

  /**
   * Phone keyboards keep a composition open over every Latin word, and holding
   * for those would leave nothing searched until a space. Only other text — kana,
   * hangul, a dead key's accent — is unfinished enough to wait for.
   */
  private held(): boolean {
    return (
      this.composing !== null && !/^[\p{Script=Latin}\p{M}\p{N}]*$/u.test(this.composing)
    );
  }

  private wait(): void {
    this.cancel();
    const query = queryOf(this.view.get().draft);
    if (
      query === null ||
      query === this.view.get().query ||
      waitsForEnter(query) ||
      this.held()
    ) {
      return;
    }
    this.timer = setTimeout(() => {
      this.timer = null;
      this.ask(query);
    }, SEARCH_PAUSE_MS);
  }

  private ask(query: string): void {
    this.view.set({ draft: this.view.get().draft, query });
  }

  private cancel(): void {
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
  }
}
