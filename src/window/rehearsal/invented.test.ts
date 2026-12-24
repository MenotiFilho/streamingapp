import { describe, expect, it } from "vitest";

import { inventedAnswer } from "./invented";

type Metas = { metas: Array<{ logo?: string; background: string }> };

describe("the rehearsal's invented Titles", () => {
  const page = inventedAnswer("https://addon.test/catalog/movie/top.json") as Metas;

  it("hold one with a logo, one with none and one whose logo fails", () => {
    expect(page.metas.map((meta) => meta.logo?.slice(0, 14))).toEqual([
      "data:image/svg",
      undefined,
      "data:image/png",
    ]);
  });

  it("need no network", () => {
    expect(page.metas.every((meta) => meta.background.startsWith("data:"))).toBe(true);
  });
});
