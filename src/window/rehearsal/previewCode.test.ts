import { describe, expect, it } from "vitest";

import { openableLink } from "../../core/stremioCode";
import { previewCode } from "./previewCode";

describe("the rehearsal's sign-in by code", () => {
  it("approves after some seconds by default", () => {
    const script = previewCode(null);

    expect(script.approveAfterMs).toBeGreaterThan(0);
    expect(script.approveAfterMs!).toBeLessThan(script.answer.waitSeconds * 1_000);
    expect(openableLink(script.answer.link)).not.toBeNull();
  });

  it("reaches the ended state, approving nothing", () => {
    const script = previewCode("ends");

    expect(script.approveAfterMs).toBeNull();
    expect(script.answer.waitSeconds).toBeLessThan(30);
  });

  it("can answer a link no client may open", () => {
    expect(openableLink(previewCode("nolink").answer.link)).toBeNull();
  });
});
