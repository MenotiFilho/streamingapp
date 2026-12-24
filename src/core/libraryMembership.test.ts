import { describe, expect, it } from "vitest";

import { explain } from "./errors";
import {
  libraryControl,
  membershipOf,
  mayHaveLinked,
  titleStub,
  writeFailure,
} from "./libraryMembership";
import type { Library, LibraryEntry } from "./wire";

function entry(overrides: Partial<LibraryEntry> = {}): LibraryEntry {
  return {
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
    ...overrides,
  };
}

const answer = (entries: LibraryEntry[], failed = false): Library => ({
  entries,
  failure: failed ? { kind: "library", detail: "offline" } : null,
});

const title = { type: "movie", id: "tt1" };

describe("whether a Title is in the Library", () => {
  it("matches by type and id, or an alias", () => {
    expect(membershipOf(answer([entry()]), title)).toBe("saved");
    expect(
      membershipOf(answer([entry({ id: "tmdb:9", aliases: ["tt1"] })]), title),
    ).toBe("saved");
    expect(membershipOf(answer([entry({ type: "series" })]), title)).toBe("not_saved");
  });

  it("is unknown with no answer, or a failed one without the Title", () => {
    expect(membershipOf(null, title)).toBe("unknown");
    expect(membershipOf(answer([], true), title)).toBe("unknown");
    expect(membershipOf(answer([entry()], true), title)).toBe("saved");
  });
});

describe("the Library control", () => {
  it("offers Remove only where the Title is known to be saved", () => {
    expect(libraryControl("saved", null)).toMatchObject({
      label: "Remove from Library",
      press: "remove",
      state: "In your Library",
    });
    expect(libraryControl("not_saved", null)).toMatchObject({
      label: "Save to Library",
      press: "save",
      state: "Not in your Library",
    });
    // Saving twice is harmless in the Host, so not knowing offers it.
    expect(libraryControl("unknown", null)).toMatchObject({ press: "save", state: null });
  });

  it("leads to the sign-in with no account", () => {
    expect(libraryControl("signed_out", null).press).toBe("sign_in");
  });

  it("waits, and takes no press, while the Host writes", () => {
    expect(libraryControl("saving", null)).toMatchObject({
      label: "Saving…",
      pending: true,
      press: null,
    });
    expect(libraryControl("removing", null)).toMatchObject({
      label: "Removing…",
      pending: true,
      press: null,
    });
  });

  it("says why a write failed, and leads to the sign-in after an expired session", () => {
    const offline = writeFailure({ kind: "library", detail: "no network" }, "save");
    expect(libraryControl("not_saved", offline)).toMatchObject({
      label: "Save to Library",
      press: "save",
      line: "The Host could not save to the Stremio Library: no network.",
    });
    expect(explain(writeFailure({ kind: "library", detail: "x" }, "remove"))).toBe(
      "The Host could not remove from the Stremio Library: x.",
    );
    const expired = writeFailure(
      { kind: "library", detail: "Session does not exist" },
      "save",
    );
    expect(libraryControl("unknown", expired)).toMatchObject({
      label: "Save to Library",
      press: "sign_in",
      line: "The Stremio session has expired. Press again to sign in.",
    });
    expect(writeFailure({ kind: "unsaveable_title" }, "save").kind).toBe("unsaveable_title");
  });
});

describe("asking again after a Title was opened", () => {
  const tmdbHeld = answer([entry({ id: "tmdb:9" })]);

  it("is worth it only where a held item may be this Title under the other id", () => {
    expect(mayHaveLinked(tmdbHeld, title)).toBe(true);
    expect(mayHaveLinked(answer([entry({ id: "tt2" })]), title)).toBe(false);
    expect(mayHaveLinked(answer([entry({ id: "tmdb:9", aliases: ["tt5"] })]), title)).toBe(false);
    expect(mayHaveLinked(tmdbHeld, { type: "movie", id: "own-9" })).toBe(false);
  });
});

describe("what a save sends", () => {
  it("is the least of the Title", () => {
    expect(
      titleStub({ addon: "a", id: "tt1", type: "movie", name: "", poster: null }, "Fallback"),
    ).toEqual({ addon: "a", id: "tt1", type: "movie", name: "Fallback", poster: null });
  });
});
