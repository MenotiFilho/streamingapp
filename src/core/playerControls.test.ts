import { describe, expect, it } from "vitest";

import { explain } from "./errors";
import { hasControl, menuOffered, type MenuName } from "./playerControls";
import type { PlayerControl } from "./wire";

const lacking = (...lacks: PlayerControl[]) => ({ lacks });
const offered = (playback: { lacks?: PlayerControl[] }) =>
  (["picture", "audio-subtitles", "streams", "episodes", "speed", "chapters", "details"] as MenuName[])
    .filter((menu) => menuOffered(playback, menu));

describe("the controls a Player says it lacks", () => {
  it("has every control where the Host says nothing, as an older one does", () => {
    expect(hasControl({}, "autocrop")).toBe(true);
    expect(offered({})).toHaveLength(7);
  });

  it("does not have a control named as lacking", () => {
    expect(hasControl(lacking("autocrop"), "autocrop")).toBe(false);
    expect(hasControl(lacking("autocrop"), "crop")).toBe(true);
  });

  it("offers no menu whose every control is lacking", () => {
    expect(offered(lacking("speed", "chapters", "crop", "autocrop", "aspect"))).toEqual([
      "audio-subtitles",
      "streams",
      "episodes",
      "details",
    ]);
  });

  it("keeps the Picture menu while one of its controls is left", () => {
    expect(menuOffered(lacking("crop", "autocrop"), "picture")).toBe(true);
    expect(menuOffered(lacking("aspect", "autocrop"), "picture")).toBe(true);
  });

  it("says in words what a refused Action asked for", () => {
    expect(explain({ kind: "missing_control", control: "seek_preview" })).toBe(
      "The Player on this Host has no seek preview.",
    );
    expect(explain({ kind: "missing_control", control: "subtitle_delay" })).toBe(
      "The Player on this Host has no subtitle delay.",
    );
  });
});
