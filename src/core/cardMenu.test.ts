import { describe, expect, test } from "vitest";

import { cardMenuAction, landingKey } from "./cardMenu";

const TITLE = { type: "series", id: "tt1" };

describe("the Continue watching card's menu", () => {
  test("Remove and Mark are Actions about the Title the card stands for", () => {
    expect(cardMenuAction("remove", TITLE)).toEqual({
      type: "remove_from_continue_watching",
      title: TITLE,
    });
    expect(cardMenuAction("watched", TITLE)).toEqual({ type: "mark_watched", title: TITLE });
  });

  test("focus lands on the next card, else the previous one, else nowhere in the row", () => {
    expect(landingKey(["a", "b", "c"], "b")).toBe("c");
    expect(landingKey(["a", "b", "c"], "c")).toBe("b");
    expect(landingKey(["a"], "a")).toBeNull();
  });
});
