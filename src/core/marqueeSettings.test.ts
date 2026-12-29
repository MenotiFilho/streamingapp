import { describe, expect, test } from "vitest";

import {
  PREFERENCE_SUB_LEVELS,
  activeFeaturedKey,
  clampPreviewScale,
  previewCue,
  featuredCatalogAction,
  featuredCatalogChoices,
  featuredCatalogSummary,
  formatDeviceDetail,
  formatPairedDetail,
  revokeConsequence,
  languagesSummary,
  metadataSourceAction,
  metadataSourceChoices,
  metadataSourceNotes,
  metadataSourceSummary,
  modeAction,
  modeChoices,
  preferenceListEntries,
  preferenceSwitchAction,
  streamBufferSummary,
  subtitleAppearanceSummary,
  upNextPlaybackLabel,
} from "./marqueeSettings";
import { SETTINGS_LEVEL_PREFIX } from "./settingsRegister";
import { NOTHING } from "./testing/snapshot";
import type { AddonManifest, Snapshot } from "./wire";

const CINEMETA: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [{ name: "catalog", types: ["movie"], idPrefixes: null }],
  types: ["movie"],
  catalogs: [
    { type: "movie", id: "top", name: "Popular", extra: [] },
    { type: "series", id: "top", name: "Popular Series", extra: [] },
  ],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

const BASE_SNAPSHOT: Snapshot = {
  revision: 1,
  profiles: [],
  openProfile: null,
  signInAgainToSwitch: false,
  playback: {
    state: "idle",
    autoplay: null,
    picture: "in_window",
    failure: null,
    nowPlaying: null,
    episode: null,
    position: null,
    duration: null,
    buffered: null,
    tracks: [],
    chapters: [],
    chapter: null,
    speed: null,
    volume: null,
    muted: null,
    subtitleDelay: null,
    stalled: false,
    torrent: null,
    crop: null,
    aspect: null,
    resolution: null,
    statistics: null,
  },
  preferences: {
    subtitleLanguages: ["pt-BR", "en"],
    audioLanguages: [],
    subtitleColor: "#FFFFFF",
    subtitleScale: 1,
    streamBuffer: { seconds: 300, megabytes: 512 },
    torrentCache: { megabytes: 2000 },
    upNextPlayback: "direct",
    autoplay: true,
    armEnabled: true,
    showAddonText: false,
    showCast: true,
    showMoreLikeThis: true,
  },
  addons: [CINEMETA],
  featuredCatalog: { addon: "cinemeta", catalog: { type: "movie", id: "top" } },
  metadataSource: { chosen: null, inEffect: null, choices: [] },
  addonSync: {
    on: false,
    choiceOwed: false,
    running: false,
    failure: null,
    lastSynced: null,
    notices: [],
  },
  protection: { backend: "keyring", tmdbHeld: true, stremioHeld: true },
  continueWatching: [],
  watchProgress: [],
  devices: [],
  pairingCode: "K7QX4M",
  address: "http://192.168.0.12:7878",
};

describe("Marquee Settings decisions (ADR-0032)", () => {
  test("every Preferences sub-level id starts with SETTINGS_LEVEL_PREFIX so the nav rail stays live", () => {
    for (const meta of Object.values(PREFERENCE_SUB_LEVELS)) {
      expect(meta.levelId.startsWith(SETTINGS_LEVEL_PREFIX)).toBe(true);
    }
  });

  test("summarizes language lists, subtitle appearance, stream buffer, up next, and featured catalog", () => {
    expect(languagesSummary([])).toBe("Follow the file");
    expect(languagesSummary(["pt-BR", "en"])).toBe("Português (Brasil), English");
    expect(languagesSummary(["fr-CA"])).toBe("fr-CA");

    expect(subtitleAppearanceSummary("#ffffff", 1)).toBe("White · Default");
    expect(subtitleAppearanceSummary("#FFFF00", 1.15)).toBe("Yellow · 115%");
    expect(subtitleAppearanceSummary("#123abc", 2.5)).toBe("#123ABC · 250%");

    expect(upNextPlaybackLabel("direct")).toBe("Play directly");
    expect(upNextPlaybackLabel("picker")).toBe("Open the Streams picker");

    expect(streamBufferSummary({ seconds: 300, megabytes: 512 })).toBe("5 min · 512 MB");
    expect(streamBufferSummary({ seconds: 600, megabytes: 1024 })).toBe("10 min · 1 GB");
    expect(streamBufferSummary({ seconds: 90, megabytes: 384 })).toBe("90 s · 384 MB");

    expect(featuredCatalogSummary(BASE_SNAPSHOT)).toBe("Popular · Cinemeta");
    expect(featuredCatalogSummary({ ...BASE_SNAPSHOT, featuredCatalog: null })).toBe("None");
  });

  test("builds the thirteen Preferences rows with its five switches inline and sub-levels on the rest", () => {
    const entries = preferenceListEntries(BASE_SNAPSHOT);
    expect(entries.map((entry) => entry.id)).toEqual([
      "subtitle-languages",
      "audio-languages",
      "subtitle-appearance",
      "autoplay",
      "up-next-playback",
      "featured-catalog",
      "metadata-source",
      "stream-buffer",
      "torrent-cache",
      "arm-enabled",
      "addon-text",
      "cast",
      "more-like-this",
    ]);
    expect(entries.slice(11)).toMatchObject([
      { kind: "switch", label: "Cast", description: "Actors on a Title page", checked: true },
      { kind: "switch", label: "More like this", checked: true },
    ]);
    expect(entries[10]).toEqual({
      kind: "switch",
      id: "addon-text",
      icon: "info",
      label: "Show the Addon's own text",
      checked: false,
    });
    expect(entries[3]).toEqual({
      kind: "switch",
      id: "autoplay",
      icon: "skip-forward",
      label: "Autoplay the next episode",
      checked: true,
    });
    expect(entries[9]).toEqual({
      kind: "switch",
      id: "arm-enabled",
      icon: "globe",
      label: "Link anime through ARM",
      checked: true,
    });
    expect(entries[2]).toMatchObject({
      kind: "sublevel",
      value: "White · Default",
      subLevel: "subtitle-appearance",
    });
    expect(entries[8]).toMatchObject({
      kind: "sublevel",
      value: "2 GB",
      subLevel: "stream-buffer",
    });
  });

  test("each inline switch sends its own Action", () => {
    expect(preferenceSwitchAction("autoplay", false)).toEqual({
      type: "set_autoplay",
      autoplay: false,
    });
    expect(preferenceSwitchAction("arm-enabled", false)).toEqual({
      type: "set_arm_enabled",
      enabled: false,
    });
    expect(preferenceSwitchAction("cast", false)).toEqual({
      type: "set_show_cast",
      show: false,
    });
    expect(preferenceSwitchAction("more-like-this", false)).toEqual({
      type: "set_show_more_like_this",
      show: false,
    });
    expect(preferenceSwitchAction("addon-text", true)).toEqual({
      type: "set_show_addon_text",
      show: true,
    });
  });

  test("featured catalog actions and choices skip disabled Addons", () => {
    expect(featuredCatalogAction(null)).toEqual({ type: "clear_featured_catalog" });
    expect(
      featuredCatalogAction({
        addon: "cinemeta",
        catalog: { type: "movie", id: "top", name: "Popular", extra: [] },
      }),
    ).toEqual({
      type: "set_featured_catalog",
      addon: "cinemeta",
      catalog: { type: "movie", id: "top" },
    });
    expect(activeFeaturedKey(BASE_SNAPSHOT)).toBe("cinemeta/movie/top");
    expect(featuredCatalogChoices(BASE_SNAPSHOT)).toHaveLength(2);
    expect(
      featuredCatalogChoices({
        ...BASE_SNAPSHOT,
        addons: [{ ...CINEMETA, enabled: false }],
      }),
    ).toEqual([]);
  });

  describe("Metadata source (ADR-0054)", () => {
    const FILMS: AddonManifest = { ...CINEMETA, id: "films", name: "Films" };
    const held = (
      chosen: string | null,
      inEffect: string | null,
      choices: string[],
      addons: AddonManifest[] = [FILMS],
    ): Snapshot => ({
      ...BASE_SNAPSHOT,
      addons,
      metadataSource: { chosen, inEffect, choices },
    });
    const NONE_ELIGIBLE =
      "An Addon that describes movies and series by TMDB id would appear here.";

    test("offers TMDB, then the Addons the Host names, disabled ones included", () => {
      const snapshot = held("films", null, ["films"], [CINEMETA, { ...FILMS, enabled: false }]);
      expect(metadataSourceChoices(snapshot)).toEqual([
        { addon: null, label: "TMDB", selected: false },
        { addon: "films", label: "Films", selected: true },
      ]);
      expect(metadataSourceChoices(null)).toEqual([
        { addon: null, label: "TMDB", selected: true },
      ]);
    });

    test("a choice sends its Addon id, and TMDB sends null", () => {
      expect(metadataSourceAction("films")).toEqual({
        type: "set_metadata_source",
        addon: "films",
      });
      expect(metadataSourceAction(null)).toEqual({ type: "set_metadata_source", addon: null });
    });

    test.each([
      ["TMDB chosen", held(null, null, ["films"]), [], "TMDB"],
      ["an Addon in effect", held("films", "films", ["films"]), [], "Films"],
      [
        "the chosen Addon disabled",
        held("films", null, ["films"], [{ ...FILMS, enabled: false }]),
        ["Films is disabled. TMDB is being used until it is enabled."],
        "TMDB for now",
      ],
      [
        "the chosen Addon removed",
        held("gone", null, ["films"]),
        ["The chosen Addon was removed. TMDB is being used."],
        "TMDB for now",
      ],
      [
        "the chosen Addon no longer eligible",
        held("films", null, [], [FILMS]),
        [
          "Films no longer describes movies and series by TMDB id. TMDB is being used.",
          NONE_ELIGIBLE,
        ],
        "TMDB for now",
      ],
      [
        "disabled and no longer eligible, so enabling it would not help",
        held("films", null, [], [{ ...FILMS, enabled: false }]),
        [
          "Films no longer describes movies and series by TMDB id. TMDB is being used.",
          NONE_ELIGIBLE,
        ],
        "TMDB for now",
      ],
      ["no eligible Addon", held(null, null, []), [NONE_ELIGIBLE], "TMDB"],
    ])("%s", (_state, snapshot, notes, summary) => {
      expect(metadataSourceNotes(snapshot)).toEqual(notes);
      expect(metadataSourceSummary(snapshot)).toBe(summary);
    });
  });

  test("formats paired dates and clamps subtitle preview scales to Host bounds", () => {
    expect(formatPairedDetail(Date.UTC(2026, 10, 12, 12, 0))).toMatch(/^Paired 12 Nov 2026$/);
    expect(clampPreviewScale(0.1)).toBe(0.25);
    expect(clampPreviewScale(4)).toBe(3);
    expect(clampPreviewScale(Number.NaN)).toBe(1);
    expect(clampPreviewScale(1.15)).toBe(1.15);
  });
});

test("the preview's line is sized as mpv draws it on a window 1080 units high", () => {
  // 38 at 720 high, as a cell height; Arial's em is 0.895 of it.
  expect(previewCue(1)).toEqual({ fontSize: 51, outline: 2.47 });
  expect(previewCue(2)).toEqual({ fontSize: 102, outline: 4.95 });
});

describe("when a Device last connected", () => {
  const NOW = new Date(2026, 11, 23, 0, 30).getTime();
  const device = (lastConnectedAt: number | null) => ({
    pairedAt: new Date(2026, 10, 12, 12, 0).getTime(),
    lastConnectedAt,
  });

  test.each([
    [new Date(2026, 11, 23, 0, 5), "today"],
    [new Date(2026, 11, 22, 23, 55), "yesterday"],
    [new Date(2026, 11, 21, 23, 55), "21 Dec 2026"],
  ])("is said by the calendar day (%s)", (at, said) => {
    expect(formatDeviceDetail(device(at.getTime()), NOW)).toBe(
      `Paired 12 Nov 2026 · Last connected ${said}`,
    );
  });

  test("is not mentioned where there is none", () => {
    expect(formatDeviceDetail(device(null), NOW)).toBe("Paired 12 Nov 2026");
  });

  test("is repeated by the revoke question", () => {
    expect(revokeConsequence(device(NOW), NOW)).toBe(
      "Paired 12 Nov 2026 · Last connected today. The device's token stops working immediately. Every other paired device keeps working.",
    );
  });
});

describe("a TV's mode (ADR-0056)", () => {
  const offering = (mode: Snapshot["mode"]) => ({ ...NOTHING, mode });
  const row = (snapshot: Snapshot) =>
    preferenceListEntries(snapshot).find((entry) => entry.id === "mode");

  test("is offered only where the Host has more than one", () => {
    expect(row(offering(null))).toBeUndefined();
    expect(row(offering({ offered: ["receiver"], chosen: "receiver" }))).toBeUndefined();
    expect(row(offering({ offered: ["full", "receiver"], chosen: "full" }))).toMatchObject({
      kind: "sublevel",
      value: "Full mode",
      subLevel: "mode",
    });
  });

  test("its choices are the offered ones, and picking one sends set_mode", () => {
    expect(modeChoices(offering({ offered: ["full", "receiver"], chosen: "receiver" }))).toEqual([
      { mode: "full", label: "Full mode", selected: false },
      { mode: "receiver", label: "Receiver mode", selected: true },
    ]);
    expect(modeChoices(offering(null))).toEqual([]);
    expect(modeAction("full")).toEqual({ type: "set_mode", mode: "full" });
  });
});
