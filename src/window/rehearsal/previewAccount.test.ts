import { describe, expect, it } from "vitest";

import { previewAccount } from "./previewAccount";

describe("previewAccount", () => {
  it("is a named person with a picture unless told otherwise", () => {
    const { answer, afterMs } = previewAccount(null, false);
    expect(answer).toMatchObject({ account: { name: "Ada Example", email: null } });
    expect(afterMs).toBe(0);
  });

  it("gives the e-mail only with no name", () => {
    expect(previewAccount("noname", false).answer).toMatchObject({
      account: { name: null, email: "someone@example.org" },
    });
  });

  it("has a switch for no picture and for one that does not load", () => {
    expect(previewAccount("noavatar", false).answer).toMatchObject({ account: { avatar: null } });
    expect(previewAccount("broken", false).answer).toMatchObject({
      account: { avatar: "https://example.invalid/avatar.png" },
    });
  });

  it("can be slow, failing or expired", () => {
    expect(previewAccount("slow", false).afterMs).toBeGreaterThan(0);
    expect(previewAccount("failing", false).answer).toHaveProperty("error");
    expect(previewAccount(null, true).answer).toMatchObject({
      error: { detail: "Session does not exist" },
    });
  });
});
