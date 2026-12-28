import { describe, expect, it } from "vitest";

import type { ActionOutcome } from "./answers";
import { LibraryStore } from "./libraryStore";
import type { Action, LibraryEntry, Snapshot, TitleStub } from "./wire";

const STUB: TitleStub = {
  addon: "a",
  id: "tt1",
  type: "movie",
  name: "The Paper Lantern",
  poster: null,
};

const HELD_ENTRY: LibraryEntry = {
  id: "tt1",
  name: "The Paper Lantern",
  type: "movie",
  poster: null,
  posterShape: null,
  mtime: 1,
  videoId: null,
  position: null,
  duration: null,
  continueWatching: false,
};

const snapshot = (held: boolean, libraryRevision = 0) =>
  ({ protection: { stremioHeld: held }, libraryRevision }) as Snapshot;

const wrote: ActionOutcome = {
  response: { snapshots: [snapshot(true, 1)], answer: null },
  error: null,
};

/** A Host holding `entries`; writes are answered by `write` when the test says. */
function host(entries: LibraryEntry[] = []) {
  const sent: Action[] = [];
  let answerWrite: (outcome: ActionOutcome) => void = () => {};
  const store = new LibraryStore((action) => {
    sent.push(action);
    if (action.type === "library") {
      return Promise.resolve({
        response: {
          snapshots: [],
          answer: { library: { entries: [...entries], failure: null } },
        },
        error: null,
      });
    }
    return new Promise<ActionOutcome>((resolve) => {
      answerWrite = resolve;
    });
  });
  const reads = () => sent.filter((action) => action.type === "library").length;
  return { store, sent, reads, entries, write: (outcome: ActionOutcome) => answerWrite(outcome) };
}

const settled = () => new Promise((resolve) => setTimeout(resolve));

describe("the one held Library", () => {
  it("asks nothing with no account", async () => {
    const { store, sent } = host();
    store.sync(snapshot(false));
    store.ensure();
    await settled();
    expect(sent).toEqual([]);
    expect(store.status(STUB)).toBe("signed_out");
  });

  it("asks once for every reader, and again only when libraryRevision moves", async () => {
    const { store, reads } = host();
    store.subscribe(() => {});
    store.sync(snapshot(true));
    store.ensure();
    store.ensure();
    await settled();
    store.sync(snapshot(true));
    store.ensure();
    expect(reads()).toBe(1);

    store.sync(snapshot(true, 1));
    await settled();
    expect(reads()).toBe(2);
  });

  it("reads again when a restarted Host repeats the libraryRevision", async () => {
    const { store, reads } = host();
    store.subscribe(() => {});
    store.sync({ ...snapshot(true), accountRevision: 100 });
    store.ensure();
    await settled();

    store.sync({ ...snapshot(true), accountRevision: 200 });
    await settled();
    expect(reads()).toBe(2);
    expect(store.getState().answer).not.toBeNull();
  });

  it("waits for a reader before asking again", async () => {
    const { store, reads } = host();
    store.sync(snapshot(true));
    store.ensure();
    await settled();
    store.sync(snapshot(true, 1));
    expect(reads()).toBe(1);
    store.ensure();
    expect(reads()).toBe(2);
  });

  it("lets the account's rows go on a sign-out", async () => {
    const { store } = host([HELD_ENTRY]);
    store.sync(snapshot(true));
    store.ensure();
    await settled();
    store.sync(snapshot(false));
    expect(store.getState().answer).toBeNull();
  });
});

describe("a write", () => {
  async function ready(entries: LibraryEntry[] = []) {
    const made = host(entries);
    made.store.sync(snapshot(true));
    made.store.ensure();
    await settled();
    return made;
  }

  it("is busy at once, takes no second press, and is saved as soon as the Host took it", async () => {
    const { store, sent, write } = await ready();
    const first = store.save(STUB);
    expect(store.status(STUB)).toBe("saving");
    void store.save(STUB);
    expect(sent.filter((action) => action.type === "save_to_library")).toEqual([
      { type: "save_to_library", title: STUB },
    ]);

    write(wrote);
    expect(await first).toBeNull();
    expect(store.status(STUB)).toBe("saved");
  });

  it("drops a removed row at once, by whichever id named it", async () => {
    const { store, write } = await ready([{ ...HELD_ENTRY, id: "tmdb:9", aliases: ["tt1"] }]);
    const done = store.remove({ type: "movie", id: "tt1" });
    write(wrote);
    await done;
    expect(store.entries()).toEqual([]);
    expect(store.status(STUB)).toBe("not_saved");
  });

  it("returns to what it was on a refusal, and keeps why until the next press", async () => {
    const { store, write } = await ready();
    const done = store.save(STUB);
    write({ response: null, error: { kind: "library", detail: "no network" } });
    expect(await done).toMatchObject({ kind: "library_write", value: "save" });
    expect(store.status(STUB)).toBe("not_saved");
    expect(store.failure(STUB)).toMatchObject({ kind: "library_write" });
    void store.save(STUB);
    expect(store.failure(STUB)).toBeNull();
  });

  it("treats an answer with no Snapshot as nothing done", async () => {
    const { store, write } = await ready();
    const done = store.save(STUB);
    write({ response: { snapshots: [], answer: null }, error: null });
    await done;
    expect(store.status(STUB)).toBe("not_saved");
  });

  it("is not sent with no account", async () => {
    const { store, sent } = host();
    store.sync(snapshot(false));
    await store.save(STUB);
    expect(sent).toEqual([]);
  });
});

describe("a Title page that has its answer", () => {
  it("asks once more where the open may have linked a held item", async () => {
    const { store, reads } = host([{ ...HELD_ENTRY, id: "tmdb:9" }]);
    store.sync(snapshot(true));
    store.ensure();
    await settled();
    store.opened(STUB);
    await settled();
    store.opened(STUB);
    expect(reads()).toBe(2);
  });
});
