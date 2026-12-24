/**
 * What Settings says of the Stremio account (ADR-0059 §4): the line each client
 * draws, and the initials that stand in for a picture.
 */

import type { ActionError } from "./errors";
import type { StremioAccount } from "./wire";

/** A read of the account, as far as it has got. */
export type AccountRead =
  | { kind: "reading" }
  | { kind: "read"; account: StremioAccount }
  | { kind: "failed"; error: ActionError | null };

export type AccountView = {
  /** The name, the e-mail where there is none, or only that it is signed in. */
  title: string;
  note: string;
  initials: string;
  avatar: string | null;
};

const SIGNED_IN = "Signed in";

export function accountView(read: AccountRead): AccountView {
  if (read.kind !== "read") {
    return { title: SIGNED_IN, note: quietly(read), initials: "", avatar: null };
  }
  const { name, email, avatar, additionalProfile } = read.account;
  const who = name ?? email;
  return {
    title: who ?? SIGNED_IN,
    note: additionalProfile ? `${SIGNED_IN} · additional profile` : who ? SIGNED_IN : "",
    initials: accountInitials(who ?? ""),
    avatar,
  };
}

function quietly(read: Exclude<AccountRead, { kind: "read" }>): string {
  if (read.kind === "reading") {
    return "Reading the account…";
  }
  const detail = read.error && "detail" in read.error ? String(read.error.detail) : "";
  return detail.includes("Session does not exist")
    ? "Session ended: sign out, then sign in"
    : "Could not read the account";
}

const segmenter = new Intl.Segmenter();

/**
 * The first letter of the first and of the last word, whole characters as they
 * are read. Words with no letter or number are passed over; a text of nothing
 * else, an emoji's, gives its first character.
 */
export function accountInitials(text: string): string {
  const trimmed = text.trim();
  const words = /^\S+@\S+$/.test(trimmed)
    ? trimmed.slice(0, trimmed.indexOf("@")).split(/[._+-]+/)
    : trimmed.split(/\s+/);
  const letters = words.flatMap((word) => {
    const letter = characters(word).find((held) => /^[\p{L}\p{N}]/u.test(held));
    return letter ? [letter] : [];
  });
  if (letters.length === 0) {
    return characters(trimmed)[0] ?? "";
  }
  const ends = letters.length > 1 ? [letters[0], letters[letters.length - 1]] : letters;
  return ends.join("").toLocaleUpperCase();
}

function characters(text: string): string[] {
  return Array.from(segmenter.segment(text), (part) => part.segment);
}
