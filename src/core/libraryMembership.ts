/**
 * Whether a Title is in the Library, what the control that changes it says and
 * does, and what a failed write says (ADR-0061 §1). Both clients draw from here.
 */

import { libraryExpired } from "./accountLibrary";
import { explain, type ActionError } from "./errors";
import type { Library, LibraryEntry, TitleStub } from "./wire";

export type TitleRef = { type: string; id: string };

export type LibraryWish = "save" | "remove";

/** `unknown` is never "not saved": no answer, or a failed one without the Title. */
export type Membership = "saved" | "not_saved" | "unknown";

export type LibraryStatus = Membership | "saving" | "removing" | "signed_out";

export function isRowOf(entry: LibraryEntry, title: TitleRef): boolean {
  return (
    entry.type === title.type &&
    (entry.id === title.id || (entry.aliases ?? []).includes(title.id))
  );
}

export function membershipOf(answer: Library | null, title: TitleRef): Membership {
  if (answer?.entries.some((entry) => isRowOf(entry, title))) {
    return "saved";
  }
  return answer && !answer.failure ? "not_saved" : "unknown";
}

function namespace(id: string): "imdb" | "tmdb" | null {
  return id.startsWith("tmdb:") ? "tmdb" : /^tt\d+$/.test(id) ? "imdb" : null;
}

/**
 * Whether opening this Title may have told the Host that a row under its other
 * id is it: only then is the Library worth asking for again.
 */
export function mayHaveLinked(answer: Library, title: TitleRef): boolean {
  const own = namespace(title.id);
  if (own === null) {
    return false;
  }
  return answer.entries.some(
    (entry) =>
      entry.type === title.type &&
      namespace(entry.id) !== null &&
      namespace(entry.id) !== own &&
      !(entry.aliases ?? []).some((alias) => namespace(alias) === own),
  );
}

/** A refused write in words about writing: the Host's `library` speaks of reading. */
export function writeFailure(error: ActionError, wish: LibraryWish): ActionError {
  if (error.kind === "library") {
    return { kind: "library_write", value: wish, detail: error.detail };
  }
  if (error.kind === "sync_unavailable") {
    return { kind: "library_write", value: wish, detail: "no Stremio account is available on it" };
  }
  return error;
}

/** Every label the control takes, so that it can keep the room of the longest. */
export const LIBRARY_LABELS = [
  "Save to Library",
  "Remove from Library",
  "Saving…",
  "Removing…",
] as const;

export type LibraryControl = {
  label: (typeof LIBRARY_LABELS)[number];
  /** Null while it takes no press. */
  press: LibraryWish | "sign_in" | null;
  pending: boolean;
  /** Whether the mark is drawn filled. */
  saved: boolean;
  /** What a screen reader is told beside the label; null where it is not known. */
  state: string | null;
  /** Why the last write failed. */
  line: string | null;
};

export function libraryControl(
  status: LibraryStatus,
  failure: ActionError | null,
): LibraryControl {
  const saved = status === "saved" || status === "removing";
  const state =
    status === "saved"
      ? "In your Library"
      : status === "not_saved"
        ? "Not in your Library"
        : null;
  if (status === "saving" || status === "removing") {
    const label = status === "saving" ? "Saving…" : "Removing…";
    return { label, press: null, pending: true, saved, state: label, line: null };
  }
  const expired = libraryExpired(failure);
  return {
    label: saved ? "Remove from Library" : "Save to Library",
    press: status === "signed_out" || expired ? "sign_in" : saved ? "remove" : "save",
    pending: false,
    saved,
    state,
    line: expired
      ? "The Stremio session has expired. Press again to sign in."
      : failure && status !== "signed_out"
        ? explain(failure)
        : null,
  };
}

/** The least of a Title a save sends. */
export function titleStub(
  title: Pick<TitleStub, "addon" | "id" | "type" | "name" | "poster">,
  fallbackName: string,
  fallbackPoster: string | null = null,
): TitleStub {
  return {
    addon: title.addon,
    id: title.id,
    type: title.type,
    name: title.name || fallbackName,
    poster: title.poster ?? fallbackPoster,
  };
}
