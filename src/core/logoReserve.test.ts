import { describe, expect, it } from "vitest";

import { logoReserve } from "./logoReserve";

const at = (id: string) => `https://images.metahub.space/logo/medium/${id}/img`;

describe("the logo in reserve", () => {
  it("is named by the first IMDb id, a Video's among them", () => {
    expect(logoReserve("tt0133093")).toBe(at("tt0133093"));
    expect(logoReserve("tmdb:1396", "tt0903747:1:2")).toBe(at("tt0903747"));
  });

  it("is none without one", () => {
    expect(logoReserve("tmdb:603", undefined, null, "kitsu:12", "ttx", "tt12/../x")).toBeNull();
  });
});
