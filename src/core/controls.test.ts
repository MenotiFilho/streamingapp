import { describe, expect, test } from "vitest";

import {
  ASPECTS,
  AUTOPLAY_CHOICES,
  AUTOPLAY_DEFAULT,
  AUTOPLAY_SETTING_LABEL,
  AUTOPLAY_SWITCH_LABEL,
  CROP_RATIOS,
  DELAY_STEP,
  SPEEDS,
  SUBTITLE_COLORS,
  SUBTITLE_SCALE_DEFAULT,
  SUBTITLE_SCALE_MAX,
  SUBTITLE_SCALE_MIN,
  STREAM_BUFFER_MEGABYTES,
  SUBTITLE_SCALE_STEP,
  bufferAfter,
  bufferMegabytesChoices,
  bufferRequest,
  heldPreferences,
  subtitleColorRequest,
  subtitleScaleRequest,
  TORRENT_CACHE_DEFAULT_MEGABYTES,
  TORRENT_CACHE_MAX_MEGABYTES,
  TORRENT_CACHE_MEGABYTES,
  TORRENT_CACHE_MIN_MEGABYTES,
  torrentCacheChoices,
  TORRENT_FETCH_NOTE,
  UP_NEXT_PLAYBACK_CHOICES,
  UP_NEXT_PLAYBACK_SETTING_LABEL,
  VOLUME_MAX,
  aspectSelected,
  autoplayOn,
  centredCrop,
  chapterLabel,
  colorSelected,
  controllable,
  cropChoices,
  cropSelected,
  formatDelay,
  formatScale,
  formatSpeed,
  formatTorrentCache,
  formatVolume,
  nextEpisodeDisabled,
  orderedTracks,
  upNextRows,
  previousEpisodeDisabled,
  scaleAtBound,
  scaleFromRatio,
  scaleSelected,
  speedSelected,
  statisticsLines,
  stepDelay,
  stepScale,
  subtitlesOn,
  torrentCachePreset,
  torrentCacheRequest,
  trackLabel,
  trackMarks,
  volumeFraction,
  titleRowsOn,
} from "./controls";
import type { Aspect, Crop, CropRectangle, Snapshot, Track, VideoSize } from "./wire";
import appearance from "../subtitle-appearance.json";

function track(overrides: Partial<Track> & { id: number }): Track {
  return {
    kind: "audio",
    language: null,
    title: null,
    codec: null,
    embedded: true,
    selected: false,
    default: false,
    forced: false,
    hearingImpaired: false,
    ...overrides,
  };
}

describe("whether the Host would take a control", () => {
  test("a Stream that is opening, playing or paused is one the Host will control", () => {
    expect(controllable("opening")).toBe(true);
    expect(controllable("playing")).toBe(true);
    expect(controllable("paused")).toBe(true);
  });

  test("a Stream that ended is not one to control, and neither is nothing at all", () => {
    expect(controllable("ended")).toBe(false);
    expect(controllable("idle")).toBe(false);
  });
});

describe("the tracks a Stream carries", () => {
  const tracks: Track[] = [
    track({ id: 1, language: "eng", title: "English stereo", codec: "aac", selected: true }),
    track({ id: 2, kind: "subtitle", language: "por", codec: "subrip", embedded: true }),
    track({ id: 3, kind: "audio", title: "Commentary", embedded: false }),
    track({ id: 4, kind: "subtitle", title: "Added", embedded: false }),
  ];

  test("only the kind asked for is listed", () => {
    expect(orderedTracks(tracks, "audio").map((held) => held.id)).toEqual([1, 3]);
    expect(orderedTracks(tracks, "subtitle").map((held) => held.id)).toEqual([2, 4]);
  });

  test("embedded tracks come first, and mpv's order is kept inside each group", () => {
    const listed = orderedTracks(
      [
        track({ id: 9, embedded: false }),
        track({ id: 7, embedded: true }),
        track({ id: 8, embedded: false }),
      ],
      "audio",
    );
    expect(listed.map((held) => held.id)).toEqual([7, 9, 8]);
  });

  test("subtitles are on only when a subtitle track is the selected one", () => {
    expect(subtitlesOn(tracks)).toBe(false);
    expect(subtitlesOn([...tracks, track({ id: 5, kind: "subtitle", selected: true })])).toBe(true);
  });

  test("a track is named by what the container said, or by the number the Player gave", () => {
    expect(trackLabel(track({ id: 1, language: "eng", title: "English stereo", codec: "aac" }))).toBe(
      "English stereo · eng · aac",
    );
    expect(trackLabel(track({ id: 4 }))).toBe("Track 4");
  });

  test("an embedded, forced or default track is marked as such", () => {
    expect(trackMarks(track({ id: 1, embedded: true, forced: false, default: true }))).toEqual([
      "embedded",
      "default",
    ]);
    expect(trackMarks(track({ id: 2, embedded: false, forced: true }))).toEqual(["forced"]);
    expect(trackMarks(track({ id: 3, embedded: false }))).toEqual([]);
  });
});

describe("subtitle delay", () => {
  test("a step is rounded to the tenth the buttons work in", () => {
    expect(stepDelay(0.1, 0.2)).toBe(0.3);
    expect(stepDelay(0, DELAY_STEP)).toBe(0.1);
    expect(stepDelay(0.3, -DELAY_STEP)).toBe(0.2);
  });

  test("the value reads with its sign, and zero has none", () => {
    expect(formatDelay(0)).toBe("0.0 s");
    expect(formatDelay(0.1)).toBe("+0.1 s");
    expect(formatDelay(-0.2)).toBe("\u22120.2 s");
  });
});

describe("speed", () => {
  test("the speeds offered are the ones a person picks from", () => {
    expect([...SPEEDS]).toEqual([0.5, 0.75, 1, 1.25, 1.5, 2]);
  });

  test("a rate reads as a multiple", () => {
    expect(formatSpeed(1)).toBe("1×");
    expect(formatSpeed(1.5)).toBe("1.5×");
  });

  test("a choice is the selected one only within a rounding of the rate", () => {
    expect(speedSelected(1, 1)).toBe(true);
    expect(speedSelected(1.0000001, 1)).toBe(true);
    expect(speedSelected(1.25, 1)).toBe(false);
    expect(speedSelected(null, 1)).toBe(false);
  });
});

describe("volume", () => {
  test("a level reads as a percentage on the Player's scale", () => {
    expect(formatVolume(100)).toBe("100%");
    expect(formatVolume(0)).toBe("0%");
    expect(formatVolume(42.4)).toBe("42%");
  });

  test("the fader fraction is clamped to the Player's scale", () => {
    expect(VOLUME_MAX).toBe(130);
    expect(volumeFraction(0)).toBe(0);
    expect(volumeFraction(65)).toBe(0.5);
    expect(volumeFraction(100)).toBeCloseTo(100 / 130);
    expect(volumeFraction(200)).toBe(1);
    expect(volumeFraction(-10)).toBe(0);
  });
});

describe("chapters", () => {
  test("a chapter is named by where it starts, and its title where it has one", () => {
    expect(chapterLabel({ index: 0, title: "Intro", time: 0 })).toBe("0:00 — Intro");
    expect(chapterLabel({ index: 1, title: null, time: 300 })).toBe("5:00");
  });
});

describe("crop", () => {
  const wide: VideoSize = { width: 128, height: 72 };

  test("a crop of a ratio the source is wider than trims the sides, centred", () => {
    // The frozen example: a 128×72 source cut to 4:3 is 96×72, 16 to the left.
    expect(centredCrop(wide, 4 / 3)).toEqual({ width: 96, height: 72, x: 16, y: 0 });
  });

  test("a source already at the ratio crops to itself", () => {
    expect(centredCrop(wide, 16 / 9)).toEqual({ width: 128, height: 72, x: 0, y: 0 });
  });

  test("a crop of a ratio the source is taller than trims top and bottom, centred", () => {
    expect(centredCrop(wide, 21 / 9)).toEqual({ width: 128, height: 55, x: 0, y: 8 });
  });

  test("a portrait source is trimmed the other way", () => {
    // 720×1280 cut to 16:9 keeps the width: 405 tall, centred at 437 from the top.
    expect(centredCrop({ width: 720, height: 1280 }, 16 / 9)).toEqual({
      width: 720,
      height: 405,
      x: 0,
      y: 437,
    });
  });

  test("the choices are the whole frame, then one rectangle per ratio", () => {
    const choices = cropChoices(wide);
    expect(choices.map((choice) => choice.label)).toEqual([
      "Full frame",
      ...CROP_RATIOS.map((ratio) => ratio.label),
    ]);
    expect(choices[0]?.crop).toEqual({ kind: "off" });
    expect(choices[1]?.crop).toEqual({ kind: "rectangle", width: 128, height: 72, x: 0, y: 0 });
  });

  test("a picture of unknown size offers only the whole frame", () => {
    expect(cropChoices(null).map((choice) => choice.label)).toEqual(["Full frame"]);
  });

  test("the current rectangle selects its choice, and no rectangle is the whole frame", () => {
    const rectangle: Crop = { kind: "rectangle", width: 96, height: 72, x: 16, y: 0 };
    const current: CropRectangle = { width: 96, height: 72, x: 16, y: 0 };
    expect(cropSelected(current, rectangle)).toBe(true);
    expect(cropSelected(null, rectangle)).toBe(false);
    expect(cropSelected(null, { kind: "off" })).toBe(true);
    expect(cropSelected(current, { kind: "off" })).toBe(false);
  });
});

describe("aspect", () => {
  test("the shapes offered are the Stream's own and the three ratios", () => {
    expect(ASPECTS.map((choice) => choice.label)).toEqual(["Source", "16:9", "4:3", "21:9"]);
  });

  test("the Stream's own shape is selected while no ratio overrides it", () => {
    const source: Aspect = { kind: "source" };
    expect(aspectSelected(null, source)).toBe(true);
    expect(aspectSelected(source, source)).toBe(true);
    expect(aspectSelected({ kind: "ratio", value: 16 / 9 }, source)).toBe(false);
  });

  test("a ratio is selected within a rounding of the value", () => {
    expect(aspectSelected({ kind: "ratio", value: 16 / 9 }, { kind: "ratio", value: 16 / 9 })).toBe(
      true,
    );
    expect(
      aspectSelected({ kind: "ratio", value: 1.7778 }, { kind: "ratio", value: 16 / 9 }),
    ).toBe(true);
    expect(aspectSelected({ kind: "ratio", value: 4 / 3 }, { kind: "ratio", value: 16 / 9 })).toBe(
      false,
    );
    expect(aspectSelected(null, { kind: "ratio", value: 16 / 9 })).toBe(false);
  });
});

describe("statistics", () => {
  test("a report reads as the three numbers a person wants", () => {
    expect(
      statisticsLines({ bitrate: 4_000_000, droppedFrames: 3, hardwareDecode: "d3d11va" }),
    ).toEqual([
      { label: "Bitrate", value: "4.0 Mbps" },
      { label: "Dropped frames", value: "3" },
      { label: "Hardware decode", value: "d3d11va" },
    ]);
  });

  test("a bitrate below a megabit is read in kilobits, and an absent report as unknown", () => {
    expect(statisticsLines({ bitrate: 900_000, droppedFrames: 0, hardwareDecode: null })).toEqual([
      { label: "Bitrate", value: "900 kbps" },
      { label: "Dropped frames", value: "0" },
      { label: "Hardware decode", value: "—" },
    ]);
    expect(statisticsLines(null)).toEqual([
      { label: "Bitrate", value: "—" },
      { label: "Dropped frames", value: "—" },
      { label: "Hardware decode", value: "—" },
    ]);
  });
});

describe("the step to a neighbouring episode", () => {
  test("a film has neither a previous nor a next episode to offer", () => {
    expect(nextEpisodeDisabled(null)).toBe(true);
    expect(previousEpisodeDisabled(null)).toBe(true);
  });

  test("an episode offers a next step, and a previous one everywhere but S1E1", () => {
    expect(nextEpisodeDisabled({ season: 1, episode: 1 })).toBe(false);
    expect(previousEpisodeDisabled({ season: 1, episode: 1 })).toBe(true);
    expect(previousEpisodeDisabled({ season: 1, episode: 2 })).toBe(false);
    expect(previousEpisodeDisabled({ season: 2, episode: 1 })).toBe(false);
  });

  test("a season zero special is not S1E1, so the step back stays live", () => {
    // The Host may still refuse — the Addon's list may begin at it — but a
    // special is not the first episode *of season one*, and the press is what
    // answers (ADR-0021).
    expect(previousEpisodeDisabled({ season: 0, episode: 1 })).toBe(false);
    expect(previousEpisodeDisabled({ season: 0, episode: 0 })).toBe(false);
  });
});

describe("the subtitle appearance a person picks", () => {
  test("the window imports the one JSON file the Remote splices in", () => {
    expect(SUBTITLE_COLORS).toEqual(appearance.colors);
    expect(SUBTITLE_SCALE_MIN).toBe(appearance.minScale);
    expect(SUBTITLE_SCALE_MAX).toBe(appearance.maxScale);
    expect(SUBTITLE_SCALE_STEP).toBe(appearance.step);
    expect([SUBTITLE_SCALE_MIN, SUBTITLE_SCALE_MAX, SUBTITLE_SCALE_STEP, SUBTITLE_SCALE_DEFAULT]).toEqual([
      0.25, 3, 0.05, 1,
    ]);
  });

  test("Settings offers white, yellow, cyan and green, and the white is the default", () => {
    expect(SUBTITLE_COLORS.map((choice) => choice.label)).toEqual([
      "White",
      "Yellow",
      "Cyan",
      "Green",
    ]);
    expect(SUBTITLE_COLORS.map((choice) => choice.color)).toEqual([
      "#FFFFFF",
      "#FFFF00",
      "#00FFFF",
      "#00FF00",
    ]);
    expect(SUBTITLE_COLORS[0]?.color).toBe("#FFFFFF");
  });

  test("one stepper press moves by 5% across 25%–300% without floating-point drift", () => {
    expect(stepScale(1, 1)).toBe(1.05);
    expect(stepScale(1, -1)).toBe(0.95);
    expect(stepScale(1.15, 1)).toBe(1.2);
    expect(stepScale(1.15, -1)).toBe(1.1);
    expect(stepScale(0.25, 1)).toBe(0.3);
    expect(stepScale(3, -1)).toBe(2.95);

    // Walk the entire 25%–300% ladder up and back down in 55 exact 5% steps.
    let current = SUBTITLE_SCALE_MIN;
    for (let pct = 30; pct <= 300; pct += 5) {
      current = stepScale(current, 1);
      expect(current).toBe(pct / 100);
    }
    expect(current).toBe(SUBTITLE_SCALE_MAX);
    for (let pct = 295; pct >= 25; pct -= 5) {
      current = stepScale(current, -1);
      expect(current).toBe(pct / 100);
    }
    expect(current).toBe(SUBTITLE_SCALE_MIN);
  });

  test("the size stepper clamps at 25% and 300%", () => {
    expect(stepScale(0.25, -1)).toBe(0.25);
    expect(stepScale(3, 1)).toBe(3);
    expect(stepScale(0.1, -1)).toBe(0.25);
    expect(stepScale(0.1, 1)).toBe(0.25);
    expect(stepScale(4, 1)).toBe(3);
    expect(stepScale(4, -1)).toBe(3);
    expect(stepScale(Number.NaN, 1)).toBe(SUBTITLE_SCALE_DEFAULT);
  });

  test("a press is spent only at the end it moves towards", () => {
    expect(scaleAtBound(0.25, -1)).toBe(true);
    expect(scaleAtBound(0.25, 1)).toBe(false);
    expect(scaleAtBound(3, 1)).toBe(true);
    expect(scaleAtBound(3, -1)).toBe(false);
    expect(scaleAtBound(1, -1)).toBe(false);
    expect(scaleAtBound(1, 1)).toBe(false);
    // Float noise from another client still counts as the end; so does a value
    // past it.
    expect(scaleAtBound(0.25000000001, -1)).toBe(true);
    expect(scaleAtBound(2.99999999999, 1)).toBe(true);
    expect(scaleAtBound(0.1, -1)).toBe(true);
    expect(scaleAtBound(4, 1)).toBe(true);
  });

  test("an off-grid scale moves to the neighbouring 5% step", () => {
    expect(stepScale(1.03, 1)).toBe(1.05);
    expect(stepScale(1.03, -1)).toBe(1);
    expect(stepScale(0.27, -1)).toBe(0.25);
    expect(stepScale(0.27, 1)).toBe(0.3);
    expect(stepScale(2.98, 1)).toBe(3);
    expect(stepScale(2.98, -1)).toBe(2.95);
  });

  test("a track ratio snaps to the 5% ladder within 25%–300% without float drift", () => {
    expect(scaleFromRatio(0)).toBe(0.25);
    expect(scaleFromRatio(1)).toBe(3);
    expect(scaleFromRatio(-0.4)).toBe(0.25);
    expect(scaleFromRatio(1.4)).toBe(3);
    expect(scaleFromRatio(Number.NEGATIVE_INFINITY)).toBe(0.25);
    expect(scaleFromRatio(Number.POSITIVE_INFINITY)).toBe(3);
    expect(scaleFromRatio(Number.NaN)).toBe(SUBTITLE_SCALE_DEFAULT);

    // 55 five-percent intervals from 25% to 300%.
    expect(scaleFromRatio(15 / 55)).toBe(1);
    expect(scaleFromRatio(18 / 55)).toBe(1.15);
    expect(scaleFromRatio(0.5)).toBe(1.65);
    expect(scaleFromRatio(0.001)).toBe(0.25);
    expect(scaleFromRatio(0.01)).toBe(0.3);
    expect(scaleFromRatio(0.99)).toBe(2.95);
  });

  test("a size reads as a percentage, and the pressed choice is the Host's value", () => {
    expect(formatScale(0.25)).toBe("25%");
    expect(formatScale(1)).toBe("100%");
    expect(formatScale(1.05)).toBe("105%");
    expect(formatScale(3)).toBe("300%");
    expect(scaleSelected(1.25, 1.25)).toBe(true);
    expect(scaleSelected(1.3, 1.25)).toBe(false);
  });

  test("a colour compares whatever case the Host wrote it in", () => {
    expect(colorSelected("#FFFF00", "#FFFF00")).toBe(true);
    expect(colorSelected("#ffcc00", "#FFCC00")).toBe(true);
    expect(colorSelected("#FFFFFF", "#FFFF00")).toBe(false);
  });
});

describe("Up next and Autoplay", () => {
  test("Settings offers both Up next rows and their choices", () => {
    expect(AUTOPLAY_SETTING_LABEL).toBe("When an episode ends");
    expect(AUTOPLAY_CHOICES).toEqual([
      { autoplay: true, label: "Play it after 5 seconds" },
      { autoplay: false, label: "Wait" },
    ]);
    expect(UP_NEXT_PLAYBACK_SETTING_LABEL).toBe("When Play is pressed on it");
    expect(UP_NEXT_PLAYBACK_CHOICES).toEqual([
      { playback: "direct", label: "Play directly" },
      { playback: "picker", label: "Open the Streams picker" },
    ]);
  });

  test("the player switch carries the shared Autoplay label", () => {
    expect(AUTOPLAY_SWITCH_LABEL).toBe("Autoplay the next episode");
  });
});

describe("the Autoplay preference a client reads", () => {
  const held = (autoplay: boolean, upNextPlayback: "direct" | "picker" = "direct") =>
    ({
      preferences: { autoplay, upNextPlayback },
    }) as Pick<Snapshot, "preferences">;

  test("is what the Host last published", () => {
    expect(autoplayOn(held(true))).toBe(true);
    expect(autoplayOn(held(false))).toBe(false);
  });

  test("before any Snapshot it is the Host's own default, on", () => {
    expect(AUTOPLAY_DEFAULT).toBe(true);
    expect(autoplayOn(null)).toBe(true);
  });

  test("the Up next rows mark the held choices and each chip sends its own Action", () => {
    const [autoplayRow, playbackRow] = upNextRows(held(false, "picker"));

    expect(autoplayRow!.id).toBe("autoplay");
    expect(autoplayRow!.choices.map((choice) => [choice.pressed, choice.action])).toEqual([
      [false, { type: "set_autoplay", autoplay: true }],
      [true, { type: "set_autoplay", autoplay: false }],
    ]);
    expect(playbackRow!.id).toBe("playback");
    expect(playbackRow!.choices.map((choice) => [choice.pressed, choice.action])).toEqual([
      [false, { type: "set_up_next_playback", playback: "direct" }],
      [true, { type: "set_up_next_playback", playback: "picker" }],
    ]);
  });

  test("before any Snapshot the rows hold the defaults: Autoplay on, Play directly", () => {
    const [autoplayRow, playbackRow] = upNextRows(null);

    expect(autoplayRow!.choices.filter((choice) => choice.pressed).map((choice) => choice.id)).toEqual([
      "autoplay-true",
    ]);
    expect(playbackRow!.choices.filter((choice) => choice.pressed).map((choice) => choice.id)).toEqual([
      "direct",
    ]);
  });

  test("the rows carry the words Settings uses", () => {
    const rows = upNextRows(null);

    expect(rows.map((row) => row.label)).toEqual([AUTOPLAY_SETTING_LABEL, UP_NEXT_PLAYBACK_SETTING_LABEL]);
    expect(rows[0]!.choices.map((choice) => choice.label)).toEqual(AUTOPLAY_CHOICES.map((choice) => choice.label));
    expect(rows[1]!.choices.map((choice) => choice.label)).toEqual(
      UP_NEXT_PLAYBACK_CHOICES.map((choice) => choice.label),
    );
  });
});

describe("the Torrent cache a person picks", () => {
  test("Settings offers 512 MB, 2 GB, 8 GB and 32 GB, in decimal megabytes", () => {
    expect(TORRENT_CACHE_MEGABYTES.map((choice) => [choice.label, choice.megabytes])).toEqual([
      ["512 MB", 512],
      ["2 GB", 2000],
      ["8 GB", 8000],
      ["32 GB", 32000],
    ]);
  });

  test("every preset is a size the Host takes, and the default is one of them", () => {
    for (const choice of TORRENT_CACHE_MEGABYTES) {
      expect(choice.megabytes).toBeGreaterThanOrEqual(TORRENT_CACHE_MIN_MEGABYTES);
      expect(choice.megabytes).toBeLessThanOrEqual(TORRENT_CACHE_MAX_MEGABYTES);
    }
    expect([TORRENT_CACHE_MIN_MEGABYTES, TORRENT_CACHE_MAX_MEGABYTES]).toEqual([256, 32000]);
    expect(TORRENT_CACHE_DEFAULT_MEGABYTES).toBe(2000);
    expect(torrentCachePreset(TORRENT_CACHE_DEFAULT_MEGABYTES)).toBe(true);
  });

  test("a size the ladder does not hold is its own chip, in megabytes", () => {
    expect(torrentCachePreset(8000)).toBe(true);
    expect(torrentCachePreset(1500)).toBe(false);
    expect(formatTorrentCache(2000)).toBe("2 GB");
    expect(formatTorrentCache(1500)).toBe("1500 MB");
  });

  test("a press sends the one Action, with the megabytes alone", () => {
    expect(torrentCacheRequest(8000)).toEqual({ type: "set_torrent_cache", megabytes: 8000 });
  });

  test("the Stream buffer says a torrent is fetched that far ahead too", () => {
    expect(TORRENT_FETCH_NOTE).toBe("Torrents are fetched this far ahead too.");
  });
});

describe("the Preferences both clients draw", () => {
  test("appearance presses are the Host's own Actions", () => {
    expect(subtitleColorRequest("#FFFF00")).toEqual({
      type: "set_subtitle_color",
      color: "#FFFF00",
    });
    expect(subtitleScaleRequest(1.25)).toEqual({ type: "set_subtitle_scale", scale: 1.25 });
  });

  test("one press moves one half of the buffer pair and keeps the other", () => {
    const held = { seconds: 300, megabytes: 512 };

    expect(bufferAfter(held, { seconds: 600 })).toEqual({ seconds: 600, megabytes: 512 });
    expect(bufferAfter(held, { megabytes: 1024 })).toEqual({ seconds: 300, megabytes: 1024 });
    expect(bufferRequest(bufferAfter(held, { seconds: 60 }))).toEqual({
      type: "set_stream_buffer",
      seconds: 60,
      megabytes: 512,
    });
  });

  test("before a Snapshot the screens draw the Host's defaults", () => {
    expect(heldPreferences(null)).toEqual({
      subtitleColor: "#FFFFFF",
      subtitleScale: SUBTITLE_SCALE_DEFAULT,
      streamBuffer: { seconds: 300, megabytes: 512 },
      torrentCacheMegabytes: TORRENT_CACHE_DEFAULT_MEGABYTES,
      upNextPlayback: "direct",
    });
  });
});

describe("which rows of the Title page are on", () => {
  const held = (showCast: boolean, showMoreLikeThis: boolean) =>
    ({ preferences: { showCast, showMoreLikeThis } }) as never;

  test("each row follows its own switch", () => {
    expect(titleRowsOn(held(false, true))).toEqual({ cast: false, moreLikeThis: true });
    expect(titleRowsOn(held(true, false))).toEqual({ cast: true, moreLikeThis: false });
  });

  test("both are on with no Snapshot, or one from a Host that does not say", () => {
    const on = { cast: true, moreLikeThis: true };
    expect(titleRowsOn(null)).toEqual(on);
    expect(titleRowsOn({ preferences: {} } as never)).toEqual(on);
  });
});

describe("the sizes a device's ceiling leaves", () => {
  const under = (streamBufferMegabytes: number, torrentCacheMegabytes: number) =>
    ({ preferences: { ceilings: { streamBufferMegabytes, torrentCacheMegabytes } } }) as never;
  const sizes = (choices: ReadonlyArray<{ megabytes: number }>) =>
    choices.map((choice) => choice.megabytes);

  test("no step above the ceiling is offered", () => {
    expect(sizes(bufferMegabytesChoices(under(128, 512)))).toEqual([128]);
    expect(sizes(torrentCacheChoices(under(128, 512)))).toEqual([512]);
    expect(sizes(bufferMegabytesChoices(under(64, 256)))).toEqual([]);
  });

  test("a Host that names no ceiling offers every step", () => {
    for (const snapshot of [null, { preferences: {} } as never]) {
      expect(bufferMegabytesChoices(snapshot)).toEqual(STREAM_BUFFER_MEGABYTES);
      expect(torrentCacheChoices(snapshot)).toEqual(TORRENT_CACHE_MEGABYTES);
    }
  });
});
