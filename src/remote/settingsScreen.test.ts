import { describe, expect, test } from "vitest";

import {
  SETTINGS_CATEGORIES,
  settingsLevelId,
  settingsLevelName,
} from "../core/settingsRegister";
import { PHONE } from "./fakeSocket.testing";
import {
  LANGUAGE_GROUP_HEADS,
  preferenceSubLevel,
  revokeLevel,
  settingsCategoryOf,
  settingsLevel,
  signInRequest,
  signOutLevel,
  tmdbKeyRequest,
} from "./settingsScreen";

/**
 * The Settings screen's own decisions (#211, ADR-0032).
 *
 * The register's categories, their level ids and names, the ledger and the
 * About copy are the core's `settingsRegister` and are tested there. What this
 * suite asks is what the screen decides on its own: which level a press pushes,
 * what each form sends, and what the destructive controls ask before anything
 * leaves.
 */

describe("the Settings register's levels", () => {
  test("every category is pushed with the register's own id and name", () => {
    for (const category of SETTINGS_CATEGORIES) {
      expect(settingsLevel(category)).toEqual({
        id: settingsLevelId(category),
        name: settingsLevelName(category),
        kind: "overlay",
        payload: { kind: "settings", category: category.id },
      });
    }
  });

  test("a level's category id reads back as the category it names", () => {
    for (const category of SETTINGS_CATEGORIES) {
      expect(settingsCategoryOf(category.id)).toBe(category);
    }
  });
});

describe("the Credentials leaf's forms", () => {
  test("an empty field is not a key, and a pasted one is sent trimmed", () => {
    expect(tmdbKeyRequest("   \n\t ")).toBeNull();
    expect(tmdbKeyRequest("  the-key  ")).toEqual({
      type: "set_tmdb_key",
      key: "the-key",
    });
  });

  test("sign-in trims the address, sends the password as typed, and waits for both", () => {
    expect(signInRequest("  owner@example.com ", " hunter2 ")).toEqual({
      type: "sign_in_stremio",
      email: "owner@example.com",
      password: " hunter2 ",
    });
    expect(signInRequest(" ", "hunter2")).toBeNull();
    expect(signInRequest("owner@example.com", "")).toBeNull();
  });

  test("signing out is a question that carries sign_out_stremio", () => {
    const level = signOutLevel();

    expect(level.kind).toBe("overlay");
    expect(level.payload).toMatchObject({
      kind: "confirm",
      confirm: {
        id: "confirm-sign-out-stremio",
        action: { type: "sign_out_stremio" },
      },
    });
  });
});

describe("the Preferences leaf's Actions", () => {
  test("the two language groups are named as the Host's lists are", () => {
    expect(LANGUAGE_GROUP_HEADS).toEqual({
      subtitle: "Subtitle languages",
      audio: "Audio languages",
    });
  });

});

describe("revoking a device", () => {
  test("is a question named for the device, carrying revoke_device", () => {
    const level = revokeLevel(PHONE, PHONE.pairedAt);

    expect(level.id).toBe(`confirm-revoke-${PHONE.id}`);
    expect(level.name).toBe(`Revoke ${PHONE.name}?`);
    expect(level.payload).toMatchObject({
      kind: "confirm",
      confirm: {
        confirmLabel: "Revoke",
        action: { type: "revoke_device", id: PHONE.id },
      },
    });
  });
});

describe("preference sub-levels opened from Preferences", () => {
  test("each sub-level has its own stable id and payload", () => {
    const subtitle = preferenceSubLevel("subtitle-languages");
    const audio = preferenceSubLevel("audio-languages");
    expect(subtitle.id).not.toBe(audio.id);
    expect(preferenceSubLevel("subtitle-languages").id).toBe(subtitle.id);
    expect(subtitle.payload).toEqual({
      kind: "settings-pref",
      subLevel: "subtitle-languages",
    });
    expect(audio.payload).toEqual({
      kind: "settings-pref",
      subLevel: "audio-languages",
    });
  });
});
