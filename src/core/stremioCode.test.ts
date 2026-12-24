import { describe, expect, test } from "vitest";

import type { ActionOutcome } from "./answers";
import {
  IDLE,
  announcement,
  codeHint,
  answeredStart,
  atTime,
  codeControl,
  holdsWait,
  mayHaveSignedIn,
  openableLink,
  secondsLeft,
  timeLeft,
  type CodeSignIn,
} from "./stremioCode";

const LINK = "https://example.org/login?code=AB12";

function answered(link = LINK): ActionOutcome {
  return {
    response: { snapshots: [], answer: { stremio_code: { code: "AB12", link, waitSeconds: 300 } } },
    error: null,
  };
}

const waiting = () => answeredStart(answered(), 1_000, 7);

describe("the answer to a start", () => {
  test("a code is waited on until its time, from the answer's arrival", () => {
    expect(waiting()).toEqual({ kind: "waiting", code: "AB12", link: LINK, endsAt: 301_000, since: 7 });
  });

  test("an overtaken start offers to try again, never a code", () => {
    const state = answeredStart({ response: { snapshots: [], answer: null }, error: null }, 0, 1);

    expect(state).toEqual({ kind: "noCode" });
    expect(codeControl(state)).toEqual({ label: "Try again", press: "start" });
  });

  test("a refusal keeps the Host's reason", () => {
    const error = { kind: "sync_unavailable" } as const;

    expect(answeredStart({ response: null, error }, 0, 1)).toEqual({ kind: "failed", error });
  });

  test("a dropped connection shows nothing", () => {
    expect(answeredStart({ response: null, error: null, interrupted: true }, 0, 1)).toEqual(IDLE);
  });
});

describe("the time left", () => {
  test("is read off the clock, so a phone that slept is right on return", () => {
    expect(secondsLeft(waiting(), 1_000)).toBe(300);
    expect(secondsLeft(waiting(), 201_500)).toBe(100);
    expect(timeLeft(100)).toBe("1:40");
    expect(timeLeft(5)).toBe("0:05");
  });

  test("ends the code, which leaves memory", () => {
    expect(atTime(waiting(), 300_999)).toEqual(waiting());
    expect(atTime(waiting(), 301_000)).toEqual({ kind: "ended", since: 7 });
    expect(codeControl(atTime(waiting(), 999_999))).toEqual({ label: "Get a new code", press: "start" });
  });

  test("claims neither expired nor refused", () => {
    expect(announcement({ kind: "ended", since: 7 })).not.toMatch(/expired|refused|denied/i);
  });
});

describe("the control", () => {
  test.each<[CodeSignIn["kind"], CodeSignIn, string]>([
    ["idle", IDLE, "start"],
    ["asking", { kind: "asking" }, "cancel"],
    ["waiting", waiting(), "cancel"],
  ])("when %s", (_kind, state, press) => {
    expect(codeControl(state).press).toBe(press);
  });

  test("only a wait the Host may still hold is cancelled on leaving", () => {
    expect(holdsWait({ kind: "asking" })).toBe(true);
    expect(holdsWait(waiting())).toBe(true);
    expect(holdsWait(IDLE)).toBe(false);
    // Cancel is global: after our time it could end another client's wait.
    expect(holdsWait({ kind: "ended", since: 1 })).toBe(false);
  });
});

describe("the link", () => {
  test("is drawn only over https", () => {
    expect(openableLink(LINK)).toBe(LINK);
    expect(openableLink("http://example.org/login")).toBeNull();
    expect(openableLink("javascript:alert(1)")).toBeNull();
    expect(openableLink("example.org")).toBeNull();
  });

  test("an unusable one keeps the code and offers to try again", () => {
    const state = answeredStart(answered("http://example.org/x"), 0, 1);

    expect(state).toMatchObject({ kind: "waiting", code: "AB12", link: null });
    expect(codeControl(state)).toEqual({ label: "Try again", press: "start" });
    expect(announcement(state)).toMatch(/try again/i);
  });
});

describe("an expired session, where stremioHeld is already true", () => {
  test("is checked only once a newer Snapshot arrives after the code", () => {
    expect(mayHaveSignedIn(waiting(), 7)).toBe(false);
    expect(mayHaveSignedIn(waiting(), 8)).toBe(true);
    expect(mayHaveSignedIn({ kind: "ended", since: 7 }, 8)).toBe(true);
    expect(mayHaveSignedIn(IDLE, 8)).toBe(false);
    expect(mayHaveSignedIn({ kind: "signedIn" }, 8)).toBe(false);
  });
});

describe("where to open the page", () => {
  test("on the phone itself, it is here or on another device, never 'on the phone'", () => {
    expect(codeHint("remote")).toMatch(/button.*another device/i);
    expect(codeHint("remote")).not.toMatch(/on the phone/i);
    expect(codeHint("window")).toMatch(/on the phone/i);
  });
});
