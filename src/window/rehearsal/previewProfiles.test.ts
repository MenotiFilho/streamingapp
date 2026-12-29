import { expect, test } from "vitest";

import { previewProfiles, previewRefusal, REHEARSAL_PIN } from "./previewProfiles";

test("the rehearsal asks the PIN as the Host does", () => {
  const profiles = previewProfiles("4");
  expect(profiles).toHaveLength(4);
  expect(previewProfiles(null)).toEqual([]);
  expect(previewRefusal(profiles, "p1", undefined)).toEqual({ kind: "pin_needed" });
  expect(previewRefusal(profiles, "p1", "9999")).toEqual({ kind: "pin_not_accepted" });
  expect(previewRefusal(profiles, "p1", REHEARSAL_PIN)).toBeNull();
  expect(previewRefusal(profiles, "p2", undefined)).toBeNull();
});
