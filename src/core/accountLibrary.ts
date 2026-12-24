/**
 * The account Library's pure front-end readings.
 *
 * The Host's answer already carries the name, poster and order, so the window
 * only has to decide which Addon a card's press asks. The rule mirrors the
 * Host's `Manifest::answers` for the `meta` resource: the resource's types, else
 * the manifest's, and its own id prefixes where it declares any.
 */

import { answeredLibrary, type ActionOutcome } from "./answers";
import type { Action, AddonManifest, Library, LibraryEntry, MetaPreview } from "./wire";
import type { ActionError } from "./errors";

/**
 * The Addon a Library press asks: the first enabled one whose `meta` resource
 * answers for this item, else the first enabled one at all, because the Host
 * opens a Title through an Addon it is told. No card is refused for want of an
 * Addon that answers — the Host's own answer or refusal is what the press
 * shows — so this is null only where no Addon is enabled.
 */
export function libraryAddon(
  addons: readonly AddonManifest[],
  entry: Pick<LibraryEntry, "id" | "type">,
): AddonManifest | null {
  const enabled = addons.filter((addon) => addon.enabled);
  return enabled.find((addon) => answersMeta(addon, entry)) ?? enabled[0] ?? null;
}

function answersMeta(addon: AddonManifest, entry: Pick<LibraryEntry, "id" | "type">): boolean {
  const resource = addon.resources.find((held) => held.name === "meta");
  if (!resource) {
    return false;
  }
  const types = resource.types ?? addon.types;
  if (!types.includes(entry.type)) {
    return false;
  }
  const prefixes = resource.idPrefixes;
  return (
    prefixes === null ||
    prefixes.length === 0 ||
    prefixes.some((prefix) => entry.id.startsWith(prefix))
  );
}

/** The preview a Library card carries into the Title screen and `open_title`. */
export function libraryPreview(entry: LibraryEntry): MetaPreview {
  return {
    id: entry.id,
    type: entry.type,
    name: entry.name,
    poster: entry.poster,
    posterShape: entry.posterShape,
    background: null,
    releaseInfo: null,
    imdbRating: null,
    genres: [],
    description: null,
  };
}

/**
 * Whether a read failed because the Stremio session is gone. The Host names
 * that refusal in its own words; the room's answer is the sign-in form again,
 * never an empty Library (ADR-0029).
 */
export function libraryExpired(failure: ActionError | null): boolean {
  return (
    (failure?.kind === "library" || failure?.kind === "library_write") &&
    (failure.detail ?? "").includes("Session does not exist")
  );
}

/** Both clients trim the address; the password goes as typed, spaces and all. */
export function stremioSignIn(email: string, password: string): Action {
  return { type: "sign_in_stremio", email: email.trim(), password };
}

/**
 * The failure a read is answered with, whether the link refused the ask or the
 * answer carried its own: both are the Host's words, and neither is an empty
 * account (ADR-0029).
 */
export function libraryFailure(
  answer: Library | null,
  refused: ActionError | null,
): ActionError | null {
  return refused ?? answer?.failure ?? null;
}

/** The Library where the account answered: what tells an expired session ended. */
export function answeredAccount(outcome: ActionOutcome): Library | null {
  const answer = answeredLibrary(outcome.response);
  return libraryFailure(answer, outcome.error) ? null : answer;
}
