/**
 * The one copy of the account Library a client holds, and the writes to it
 * (ADR-0061 §1). The Library room, the Title page and the cards' menus all read
 * it, so none of them asks on its own.
 */

import { answeredLibrary, type ActionOutcome } from "./answers";
import { answeredAccount, libraryExpired } from "./accountLibrary";
import type { ActionError } from "./errors";
import {
  isRowOf,
  mayHaveLinked,
  membershipOf,
  writeFailure,
  type LibraryStatus,
  type LibraryWish,
  type TitleRef,
} from "./libraryMembership";
import type { Action, Library, LibraryEntry, Snapshot, TitleStub } from "./wire";

/** A write the Host took, held until a read asked after it lands. */
type Taken = { keys: string[]; saved: boolean; after: number };

export type LibraryState = {
  /** Null before the first Snapshot. */
  held: boolean | null;
  answer: Library | null;
  refused: ActionError | null;
  reading: boolean;
  busy: ReadonlyMap<string, LibraryWish>;
  taken: readonly Taken[];
  failures: ReadonlyMap<string, ActionError>;
};

const EMPTY = {
  answer: null,
  refused: null,
  reading: false,
  busy: new Map<string, LibraryWish>(),
  taken: [],
  failures: new Map<string, ActionError>(),
};

const keyOf = (title: TitleRef) => `${title.type}/${title.id}`;

const rowKeys = (entry: LibraryEntry) =>
  [entry.id, ...(entry.aliases ?? [])].map((id) => keyOf({ type: entry.type, id }));

export class LibraryStore {
  private state: LibraryState = { held: null, ...EMPTY };
  private readonly listeners = new Set<() => void>();
  private revision = 0;
  /** A restarted Host counts `revision` over; this one it seeds from the clock. */
  private accountRevision = 0;
  /** The account moved on: whatever was asked before is another account's. */
  private epoch = 0;
  private reads = 0;
  private stale = false;
  private again = false;
  private running: Promise<ActionOutcome> | null = null;
  private readonly relinked = new Set<string>();

  constructor(private readonly ask: (action: Action) => Promise<ActionOutcome>) {}

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getState = (): LibraryState => this.state;

  /** Follow a Snapshot: only the Library's revisions and the account move anything. */
  sync(snapshot: Snapshot | null): void {
    if (!snapshot) {
      return;
    }
    const held = snapshot.protection.stremioHeld;
    const revision = snapshot.libraryRevision ?? 0;
    const accountRevision = snapshot.accountRevision ?? 0;
    const moved = revision !== this.revision || accountRevision !== this.accountRevision;
    this.accountRevision = accountRevision;
    if (held !== this.state.held) {
      if (this.state.held !== null) {
        this.epoch += 1;
        this.running = null;
        this.relinked.clear();
      }
      this.revision = revision;
      this.stale = false;
      this.set({ held, ...EMPTY });
      return;
    }
    if (!moved) {
      return;
    }
    this.revision = revision;
    if (!held) {
      return;
    }
    this.stale = true;
    if (this.running) {
      this.again = true;
    } else if (this.listeners.size > 0 && this.reads > 0) {
      void this.read();
    }
  }

  /** Ask where nothing good is held. */
  ensure(): void {
    const { held, answer } = this.state;
    if (held && !this.running && (!answer || answer.failure || this.stale)) {
      void this.read();
    }
  }

  /**
   * Ask the account again. `quiet` keeps what is held unless the account
   * answered, for a check of whether a sign-in has happened.
   */
  read(quiet = false): Promise<ActionOutcome> {
    if (this.running) {
      return this.running;
    }
    const epoch = this.epoch;
    const run = (async () => {
      let outcome: ActionOutcome;
      do {
        this.again = false;
        this.stale = false;
        const seq = ++this.reads;
        this.set({ reading: true });
        outcome = await this.ask({ type: "library" });
        if (epoch !== this.epoch) {
          return outcome;
        }
        this.land(outcome, seq, quiet);
      } while (this.again);
      this.running = null;
      this.set({ reading: false });
      return outcome;
    })();
    this.running = run;
    return run;
  }

  /** A Title page has its answer, which may have linked a row to this Title. */
  opened(title: TitleRef): void {
    const { held, answer } = this.state;
    const key = keyOf(title);
    if (
      held &&
      answer &&
      this.status(title) === "not_saved" &&
      !this.relinked.has(key) &&
      mayHaveLinked(answer, title)
    ) {
      this.relinked.add(key);
      void this.read();
      return;
    }
    this.ensure();
  }

  status(title: TitleRef): LibraryStatus {
    if (this.state.held === false) {
      return "signed_out";
    }
    const wish = this.state.busy.get(keyOf(title));
    if (wish) {
      return wish === "save" ? "saving" : "removing";
    }
    const keys = this.keysOf(title);
    const taken = this.state.taken.find((held) => held.keys.some((key) => keys.includes(key)));
    if (taken) {
      return taken.saved ? "saved" : "not_saved";
    }
    return membershipOf(this.state.answer, title);
  }

  /** The room's rows, without the ones just removed. */
  entries(): LibraryEntry[] {
    const removed = new Set(
      this.state.taken.filter((held) => !held.saved).flatMap((held) => held.keys),
    );
    return (this.state.answer?.entries ?? []).filter(
      (entry) => !rowKeys(entry).some((key) => removed.has(key)),
    );
  }

  failure(title: TitleRef): ActionError | null {
    return this.state.failures.get(keyOf(title)) ?? null;
  }

  forgetFailure(title: TitleRef): void {
    this.fail(keyOf(title), null);
  }

  save(title: TitleStub): Promise<ActionError | null> {
    return this.write("save", title, { type: "save_to_library", title });
  }

  remove(title: TitleRef): Promise<ActionError | null> {
    const ref = { type: title.type, id: title.id };
    return this.write("remove", ref, { type: "remove_from_library", title: ref });
  }

  /** Answers why the write was refused, where it was. One at a time per Title. */
  private async write(
    wish: LibraryWish,
    title: TitleRef,
    action: Action,
  ): Promise<ActionError | null> {
    const key = keyOf(title);
    if (!this.state.held || this.state.busy.has(key)) {
      return null;
    }
    const epoch = this.epoch;
    this.set({ busy: new Map(this.state.busy).set(key, wish) });
    this.fail(key, null);
    const { response, error } = await this.ask(action);
    if (epoch !== this.epoch) {
      return null;
    }
    const busy = new Map(this.state.busy);
    busy.delete(key);
    if (error) {
      const failure = writeFailure(error, wish);
      this.set({ busy });
      this.fail(key, failure);
      return failure;
    }
    // No Snapshot: the account changed meanwhile and nothing was done.
    if (!response?.snapshots.length) {
      this.set({ busy });
      return null;
    }
    const keys = this.keysOf(title);
    this.set({
      busy,
      taken: [
        ...this.state.taken.filter((held) => !held.keys.some((other) => keys.includes(other))),
        { keys, saved: wish === "save", after: this.reads },
      ],
    });
    return null;
  }

  private land(outcome: ActionOutcome, seq: number, quiet: boolean): void {
    const good = answeredAccount(outcome);
    if (good) {
      const failures = new Map(this.state.failures);
      for (const [key, failure] of failures) {
        if (libraryExpired(failure)) {
          failures.delete(key);
        }
      }
      this.set({
        answer: good,
        refused: null,
        failures,
        taken: this.state.taken.filter((held) => held.after >= seq),
      });
    } else if (!quiet) {
      this.set(
        outcome.error
          ? { answer: null, refused: outcome.error }
          : { answer: answeredLibrary(outcome.response), refused: null },
      );
    }
  }

  /** The Title's own key and those of the row that is it. */
  private keysOf(title: TitleRef): string[] {
    const row = this.state.answer?.entries.find((entry) => isRowOf(entry, title));
    return [keyOf(title), ...(row ? rowKeys(row) : [])];
  }

  private fail(key: string, failure: ActionError | null): void {
    if (!failure && !this.state.failures.has(key)) {
      return;
    }
    const failures = new Map(this.state.failures);
    if (failure) {
      failures.set(key, failure);
    } else {
      failures.delete(key);
    }
    this.set({ failures });
  }

  private set(patch: Partial<LibraryState>): void {
    this.state = { ...this.state, ...patch };
    for (const listener of [...this.listeners]) {
      listener();
    }
  }
}
