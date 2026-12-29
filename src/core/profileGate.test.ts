import { describe, expect, test } from "vitest";

import { NOTHING } from "./testing/snapshot";
import {
  choiceRefusal,
  entryIndex,
  mayManageAddons,
  personChanged,
  playingNow,
  profileGate,
  profileLabel,
  switchable,
} from "./profileGate";
import type { Profile, Snapshot } from "./wire";

const ana: Profile = { id: "a", name: "Ana", hasPin: false, canManageAddons: true };
const beto: Profile = { id: "b", name: "Beto", hasPin: true, canManageAddons: false };

const signedIn = (over: Partial<Snapshot> = {}): Snapshot => ({
  ...NOTHING,
  protection: { ...NOTHING.protection, stremioHeld: true },
  profiles: [ana, beto],
  openProfile: null,
  ...over,
});

describe("profileGate", () => {
  test("asks with two or more profiles and none open, signed in", () => {
    expect(profileGate(signedIn())).toBe(true);
  });

  test("never asks with fewer than two, with one open, or signed out", () => {
    expect(profileGate(null)).toBe(false);
    expect(profileGate(signedIn({ profiles: [ana] }))).toBe(false);
    expect(profileGate(signedIn({ profiles: [] }))).toBe(false);
    expect(profileGate(signedIn({ openProfile: "a" }))).toBe(false);
    expect(profileGate({ ...NOTHING, profiles: [ana, beto] })).toBe(false);
  });

  test("an older Host that sends no profiles asks nothing", () => {
    const { profiles: _, openProfile: __, ...old } = signedIn();
    expect(profileGate(old as Snapshot)).toBe(false);
    expect(switchable(old as Snapshot)).toBe(false);
  });

  test("offers a switch only where one is open among several", () => {
    expect(switchable(signedIn({ openProfile: "a" }))).toBe(true);
    expect(switchable(signedIn())).toBe(false);
    expect(switchable(signedIn({ profiles: [ana], openProfile: "a" }))).toBe(false);
  });
});

describe("personChanged", () => {
  test("a switch, a close and a sign-out that hides the data are another person", () => {
    const open = signedIn({ openProfile: "a" });
    expect(personChanged(open, signedIn({ openProfile: "b" }))).toBe(true);
    expect(personChanged(open, signedIn())).toBe(true);
    expect(personChanged(open, { ...NOTHING })).toBe(true);
    expect(personChanged(signedIn(), signedIn({ openProfile: "b" }))).toBe(true);
    expect(personChanged(signedIn({ profiles: [] }), signedIn())).toBe(true);
  });

  test("the same profile, or a first sign-in that keeps the data, is not", () => {
    const open = signedIn({ openProfile: "a" });
    expect(personChanged(open, { ...open, revision: 9 })).toBe(false);
    expect(personChanged(NOTHING, signedIn({ profiles: [ana], openProfile: "a" }))).toBe(false);
    expect(personChanged(signedIn(), signedIn())).toBe(false);
  });
});

describe("what a profile may do", () => {
  test("playing, paused, starting and a counting Autoplay hold the switch", () => {
    const at = (state: Snapshot["playback"]["state"]) =>
      playingNow({ ...NOTHING.playback, state });
    expect([at("opening"), at("playing"), at("paused")]).toEqual([true, true, true]);
    expect([at("idle"), at("ended")]).toEqual([false, false]);
    expect(
      playingNow({ ...NOTHING.playback, state: "ended", autoplay: { remaining: 5 } as never }),
    ).toBe(true);
  });

  test("only the open profile's refusal to manage takes the Addon controls away", () => {
    expect(mayManageAddons(null)).toBe(true);
    expect(mayManageAddons(NOTHING)).toBe(true);
    expect(mayManageAddons(signedIn({ openProfile: "a" }))).toBe(true);
    expect(mayManageAddons(signedIn({ openProfile: "b" }))).toBe(false);
  });

  test("a profile with no name still has one to draw", () => {
    expect(profileLabel(ana)).toBe("Ana");
    expect(profileLabel({ ...ana, name: "  " })).toBe("Main profile");
  });

  test("focus starts on the open profile, else the first", () => {
    expect(entryIndex([ana, beto], "b")).toBe(1);
    expect(entryIndex([ana, beto], null)).toBe(0);
    expect(entryIndex([ana, beto], "gone")).toBe(0);
  });
});

describe("what is said of a refused choice", () => {
  test("another client's choice and a try already running are not", () => {
    expect(choiceRefusal(null)).toBeNull();
    expect(choiceRefusal({ kind: "profile_changed" })).toBeNull();
    expect(choiceRefusal({ kind: "profile_check_running" })).toBeNull();
    expect(choiceRefusal({ kind: "pin_not_accepted" })).toBe("PIN not accepted.");
  });
});
