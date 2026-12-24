import { describe, expect, it } from "vitest";

import { accountInitials, accountView, type AccountRead } from "./stremioAccount";
import type { StremioAccount } from "./wire";

const account = (held: Partial<StremioAccount>): StremioAccount => ({
  name: null,
  email: null,
  avatar: null,
  additionalProfile: false,
  ...held,
});

const read = (held: Partial<StremioAccount>): AccountRead => ({
  kind: "read",
  account: account(held),
});

describe("accountInitials", () => {
  it.each([
    ["Ada Lovelace", "AL"],
    ["ada", "A"],
    ["  Maria das Dores Silva ", "MS"],
    ["grace.hopper@example.org", "GH"],
    ["grace_brewster-hopper@example.org", "GH"],
    ["ada@example.org", "A"],
    ["élodie żak", "ÉŻ"],
    ["Ελένη Παππά", "ΕΠ"],
    ["王小明", "王"],
    ["محمد علي", "مع"],
    ["अमित शर्मा", "अश"],
    ["🦊 Robin", "R"],
    ["🦊", "🦊"],
    ["👩‍👩‍👧 🦊", "👩‍👩‍👧"],
    ["(Ada) [Lovelace]", "AL"],
    ["   ", ""],
  ])("takes %j as %j", (text, initials) => {
    expect(accountInitials(text)).toBe(initials);
  });
});

describe("accountView", () => {
  it("names a named account, and says it is signed in", () => {
    expect(accountView(read({ name: "Ada Lovelace" }))).toEqual({
      title: "Ada Lovelace",
      note: "Signed in",
      initials: "AL",
      avatar: null,
    });
  });

  it("shows the e-mail only where there is no name", () => {
    expect(accountView(read({ email: "ada@example.org" })).title).toBe("ada@example.org");
    expect(accountView(read({ name: "Ada", email: "ada@example.org" })).title).toBe("Ada");
  });

  it("says so when the profile is an additional one", () => {
    expect(accountView(read({ name: "Kid", additionalProfile: true })).note).toBe(
      "Signed in · additional profile",
    );
  });

  it("has nothing but the sign-in where the account says nothing", () => {
    expect(accountView(read({}))).toMatchObject({ title: "Signed in", note: "", initials: "" });
  });

  it("says quietly that it is being read, or could not be", () => {
    expect(accountView({ kind: "reading" })).toMatchObject({
      title: "Signed in",
      note: "Reading the account…",
    });
    expect(
      accountView({
        kind: "failed",
        error: { kind: "sync", detail: "Stremio could not be reached" },
      }).note,
    ).toBe("Could not read the account");
  });

  it("tells an ended session apart", () => {
    expect(
      accountView({ kind: "failed", error: { kind: "sync", detail: "Session does not exist" } })
        .note,
    ).toBe("Session ended: sign out, then sign in");
  });
});
