import { describe, expect, test } from "vitest";

import {
  audioSection,
  chapterName,
  chaptersSection,
  marqueeAudioOptions,
  marqueeChaptersPanel,
  marqueeDetailsPanel,
  marqueeEpisodeRow,
  marqueePicturePanel,
  marqueeSpeedOptions,
  marqueeSubtitleOptions,
  pictureSections,
  speedSection,
  subtitleSections,
  type ChoiceRow,
  type PanelGroup,
  type PanelRow,
} from "./playerPanels";
import type { PlaybackSnapshot, Track } from "./wire";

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

function playback(overrides: Partial<PlaybackSnapshot> = {}): PlaybackSnapshot {
  return {
    state: "playing",
    autoplay: null,
    picture: "in_window",
    failure: null,
    nowPlaying: null,
    episode: null,
    position: 900,
    duration: 3600,
    buffered: null,
    tracks: [],
    chapters: [],
    chapter: null,
    speed: 1,
    volume: 100,
    muted: false,
    subtitleDelay: 0,
    stalled: false,
    torrent: null,
    crop: null,
    aspect: null,
    resolution: { width: 128, height: 72 },
    statistics: { bitrate: 4_000_000, droppedFrames: 0, hardwareDecode: "d3d11va" },
    ...overrides,
  };
}

function rows(groups: PanelGroup[]): PanelRow[] {
  return groups.flatMap((group) => group.rows);
}

function row(groups: PanelGroup[], key: string): PanelRow {
  const found = rows(groups).find((held) => held.key === key);
  if (!found) {
    throw new Error(`no row ${key}`);
  }
  return found;
}

describe("the picture panel", () => {
  test("aspect is a choice per shape, with the one in force pressed", () => {
    const sections = pictureSections(
      playback({ aspect: { kind: "ratio", value: 4 / 3 } }),
      false,
    );
    const aspect = sections.find((group) => group.title === "Aspect")!;

    expect(
      aspect.rows.filter((held): held is ChoiceRow => held.kind === "choice").map((held) => held.label),
    ).toEqual(["Source", "16:9", "4:3", "21:9"]);
    expect(row(sections, "aspect-Source")).toMatchObject({
      kind: "choice",
      pressed: false,
      action: { type: "set_aspect", aspect: { kind: "source" } },
    });
    expect(row(sections, "aspect-4:3")).toMatchObject({
      kind: "choice",
      pressed: true,
      action: { type: "set_aspect", aspect: { kind: "ratio", value: 4 / 3 } },
    });
  });

  test("crop is a choice per computed rectangle, plus Autocrop and its readout", () => {
    const sections = pictureSections(playback(), false);

    expect(rows(sections).filter((held) => held.key.startsWith("crop-"))).toHaveLength(4);
    expect(row(sections, "crop-Full frame")).toMatchObject({
      pressed: true,
      action: { type: "set_crop", crop: { kind: "off" } },
    });
    expect(row(sections, "crop-4:3")).toMatchObject({
      pressed: false,
      action: {
        type: "set_crop",
        crop: { kind: "rectangle", width: 96, height: 72, x: 16, y: 0 },
      },
    });
    expect(row(sections, "autocrop")).toMatchObject({
      kind: "action",
      label: "Autocrop",
      action: { type: "autocrop" },
    });
    expect(row(sections, "autocrop")).not.toHaveProperty("pressed");
    expect(row(sections, "osd-crop-readout")).toMatchObject({
      kind: "readout",
      value: "Autocrop keeps the whole frame.",
    });
  });

  test("a crop set offers to restore the frame and names the rectangle kept", () => {
    const sections = pictureSections(
      playback({ crop: { width: 96, height: 72, x: 16, y: 0 } }),
      false,
    );

    expect(row(sections, "autocrop")).toMatchObject({ label: "Restore full frame" });
    expect(row(sections, "osd-crop-readout")).toMatchObject({
      value: "Autocrop keeps 96×72+16+0.",
    });
  });

  test("statistics is a toggle the client owns, and its lines are the Player's", () => {
    const hidden = pictureSections(playback(), false);
    const shown = pictureSections(playback(), true);

    expect(row(hidden, "toggle-statistics")).toMatchObject({
      kind: "action",
      label: "Show statistics",
      pressed: false,
      action: null,
    });
    expect(rows(hidden).some((held) => held.key === "statistics")).toBe(false);

    expect(row(shown, "toggle-statistics")).toMatchObject({
      label: "Hide statistics",
      pressed: true,
    });
    expect(row(shown, "statistics")).toMatchObject({
      kind: "readout",
      lines: [
        { label: "Bitrate", value: "4.0 Mbps" },
        { label: "Dropped frames", value: "0" },
        { label: "Hardware decode", value: "d3d11va" },
      ],
    });
  });
});

describe("the picture panel's statistics for a torrent", () => {
  test("a torrent adds Peers and Download after the Player's own lines", () => {
    const shown = pictureSections(
      playback({ torrent: { phase: "fetching", peers: 12, rate: 4_200_000 } }),
      true,
    );

    expect(row(shown, "statistics")).toMatchObject({
      kind: "readout",
      lines: [
        { label: "Bitrate", value: "4.0 Mbps" },
        { label: "Dropped frames", value: "0" },
        { label: "Hardware decode", value: "d3d11va" },
        { label: "Peers", value: "12" },
        { label: "Download", value: "4.2 MB/s" },
      ],
    });
  });

  test("a torrent still being found has its peers and a zero rate to show", () => {
    const shown = pictureSections(
      playback({ torrent: { phase: "finding", peers: 0, rate: 0 } }),
      true,
    );

    expect(row(shown, "statistics")).toMatchObject({
      lines: expect.arrayContaining([
        { label: "Peers", value: "0" },
        { label: "Download", value: "0 B/s" },
      ]),
    });
  });

  test("a direct Stream has neither row", () => {
    const shown = pictureSections(playback({ torrent: null }), true);

    const labels = (row(shown, "statistics") as { lines: Array<{ label: string }> }).lines.map(
      (line) => line.label,
    );
    expect(labels).toEqual(["Bitrate", "Dropped frames", "Hardware decode"]);
  });

  test("hidden statistics show no torrent rows either", () => {
    const hidden = pictureSections(
      playback({ torrent: { phase: "fetching", peers: 3, rate: 10 } }),
      false,
    );

    expect(rows(hidden).some((held) => held.key === "statistics")).toBe(false);
  });
});

describe("the audio panel", () => {
  test("lists the audio tracks embedded first, each pressed when selected", () => {
    const section = audioSection(
      playback({
        tracks: [
          track({ id: 1, title: "Commentary", embedded: false }),
          track({ id: 2, title: "English", embedded: true, selected: true }),
        ],
      }),
    );

    expect(section.title).toBe("Tracks");
    expect(section.rows.map((held) => held.key)).toEqual(["track-audio-2", "track-audio-1"]);
    expect(row([section], "track-audio-2")).toMatchObject({
      kind: "choice",
      label: "English",
      pressed: true,
      action: { type: "set_audio_track", track: 2 },
    });
  });

  test("a Stream with no audio track says so verbatim", () => {
    const section = audioSection(playback());

    expect(section.rows).toEqual([
      {
        kind: "note",
        key: "no-audio-tracks",
        text: "This Stream carries no audio track to pick.",
      },
    ]);
  });
});

describe("the subtitles panel", () => {
  test("lists the subtitle tracks embedded first, then Subtitles off", () => {
    const sections = subtitleSections(
      playback({
        tracks: [
          track({ id: 4, kind: "subtitle", title: "Portuguese", embedded: false }),
          track({ id: 3, kind: "subtitle", title: "English", embedded: true, selected: true }),
          track({ id: 1, kind: "audio", title: "English" }),
        ],
      }),
      1,
    );
    const tracks = sections[0]!;

    expect(tracks.title).toBe("Tracks");
    expect(tracks.rows.map((held) => held.key)).toEqual([
      "track-subtitle-3",
      "track-subtitle-4",
      "subtitles-off",
    ]);
    expect(row(sections, "track-subtitle-3")).toMatchObject({
      pressed: true,
      action: { type: "set_subtitle_track", track: 3 },
    });
    expect(row(sections, "subtitles-off")).toMatchObject({
      pressed: false,
      action: { type: "set_subtitle_track", track: null },
    });
  });

  test("Subtitles off is pressed when no subtitle track is on", () => {
    const sections = subtitleSections(
      playback({ tracks: [track({ id: 3, kind: "subtitle", selected: false })] }),
      1,
    );

    expect(row(sections, "subtitles-off")).toMatchObject({ pressed: true });
  });

  test("a Stream with no subtitle track says so verbatim before Subtitles off", () => {
    const sections = subtitleSections(playback(), 1);

    expect(sections[0]!.rows.map((held) => held.key)).toEqual([
      "no-subtitle-tracks",
      "subtitles-off",
    ]);
    expect(sections[0]!.rows[0]).toMatchObject({
      kind: "note",
      text: "This Stream carries no subtitle track to pick.",
    });
  });

  test("the delay steps by a tenth, resets to zero, and is pressed at zero", () => {
    const sections = subtitleSections(playback({ subtitleDelay: 0.1 }), 1);
    const delay = sections.find((group) => group.title === "Delay · +0.1 s")!;

    expect(delay).toBeDefined();
    expect(row(sections, "subtitle-delay")).toMatchObject({
      kind: "readout",
      value: "+0.1 s",
    });
    expect(row(sections, "delay-back")).toMatchObject({
      kind: "action",
      label: "−0.1 s",
      action: { type: "set_subtitle_delay", seconds: 0 },
    });
    expect(row(sections, "delay-back")).not.toHaveProperty("pressed");
    expect(row(sections, "delay-forward")).toMatchObject({
      label: "+0.1 s",
      action: { type: "set_subtitle_delay", seconds: 0.2 },
    });
    expect(row(sections, "delay-reset")).toMatchObject({
      label: "Reset",
      pressed: false,
      action: { type: "set_subtitle_delay", seconds: 0 },
    });

    const atZero = subtitleSections(playback({ subtitleDelay: 0 }), 1);
    expect(atZero.some((group) => group.title === "Delay · 0.0 s")).toBe(true);
    expect(row(atZero, "delay-reset")).toMatchObject({ pressed: true });
    expect(row(atZero, "delay-back")).toMatchObject({
      action: { type: "set_subtitle_delay", seconds: -0.1 },
    });
  });

  test("the size readout is the Host's preference, and its buttons step by 5% within 25%–300%", () => {
    const sections = subtitleSections(playback(), 1.25);

    expect(row(sections, "subtitle-scale")).toMatchObject({
      kind: "readout",
      label: "Subtitle size 125%",
      value: "Subtitle size 125%",
    });
    expect(row(sections, "subtitle-scale-down")).toMatchObject({
      label: "Smaller subtitles",
      text: "−",
      action: { type: "set_subtitle_scale", scale: 1.2 },
      disabled: false,
    });
    expect(row(sections, "subtitle-scale-up")).toMatchObject({
      label: "Larger subtitles",
      text: "+",
      action: { type: "set_subtitle_scale", scale: 1.3 },
      disabled: false,
    });

    const atMin = subtitleSections(playback(), 0.25);
    expect(row(atMin, "subtitle-scale-down")).toMatchObject({
      action: { type: "set_subtitle_scale", scale: 0.25 },
      disabled: true,
    });
    expect(row(atMin, "subtitle-scale-up")).toMatchObject({
      action: { type: "set_subtitle_scale", scale: 0.3 },
      disabled: false,
    });

    const atMax = subtitleSections(playback(), 3);
    expect(row(atMax, "subtitle-scale-down")).toMatchObject({
      action: { type: "set_subtitle_scale", scale: 2.95 },
      disabled: false,
    });
    expect(row(atMax, "subtitle-scale-up")).toMatchObject({
      action: { type: "set_subtitle_scale", scale: 3 },
      disabled: true,
    });
  });
});

describe("the speed panel", () => {
  test("offers every preset with the one in force pressed", () => {
    const section = speedSection(playback({ speed: 1.5 }));

    expect(section.title).toBe("Playback speed");
    expect(
      section.rows.filter((held): held is ChoiceRow => held.kind === "choice").map((held) => held.label),
    ).toEqual(["0.5×", "0.75×", "1×", "1.25×", "1.5×", "2×"]);
    expect(row([section], "speed-1.5")).toMatchObject({
      kind: "choice",
      pressed: true,
      action: { type: "set_speed", rate: 1.5 },
    });
    expect(row([section], "speed-1")).toMatchObject({ pressed: false });
  });
});

describe("the chapters panel", () => {
  test("offers the steps and the container's chapters, with the one playing pressed", () => {
    const section = chaptersSection(
      playback({
        chapters: [
          { index: 0, title: "Opening", time: 0 },
          { index: 1, title: "The Choice", time: 1800 },
        ],
        chapter: 1,
      }),
    );

    expect(section.title).toBe("Chapters");
    expect(section.rows.map((held) => held.key)).toEqual([
      "previous-chapter",
      "next-chapter",
      "chapter-0",
      "chapter-1",
    ]);
    expect(row([section], "previous-chapter")).toMatchObject({
      kind: "action",
      label: "Previous chapter",
      action: { type: "previous_chapter" },
    });
    expect(row([section], "next-chapter")).toMatchObject({
      label: "Next chapter",
      action: { type: "next_chapter" },
    });
    expect(row([section], "chapter-1")).toMatchObject({
      kind: "choice",
      label: "30:00 — The Choice",
      pressed: true,
      action: { type: "set_chapter", index: 1 },
    });
    expect(row([section], "chapter-0")).toMatchObject({ pressed: false });
  });

  test("a Stream with no chapters says so verbatim", () => {
    const section = chaptersSection(playback());

    expect(section.rows).toEqual([
      {
        kind: "action",
        key: "previous-chapter",
        label: "Previous chapter",
        action: { type: "previous_chapter" },
        disabled: true,
      },
      {
        kind: "action",
        key: "next-chapter",
        label: "Next chapter",
        action: { type: "next_chapter" },
        disabled: true,
      },
      {
        kind: "note",
        key: "no-chapters",
        text: "This Stream lists no chapters.",
      },
    ]);
  });
});

describe("Marquee player panels", () => {
  test("audio & subtitles options format titles and details cleanly with Off first", () => {
    const sample = playback({
      tracks: [
        track({ id: 4, kind: "subtitle", title: "Español", codec: "srt", embedded: false }),
        track({
          id: 3,
          kind: "subtitle",
          title: "Português (Brasil)",
          language: "pt-BR",
          codec: "SRT",
          embedded: true,
          selected: true,
        }),
        track({
          id: 1,
          kind: "audio",
          title: "English",
          language: "en",
          codec: "Dolby Digital+ Atmos",
          embedded: true,
          selected: true,
        }),
      ],
    });
    const subs = marqueeSubtitleOptions(sample);
    expect(subs.emptyNote).toBeNull();
    expect(subs.options.map((o) => o.key)).toEqual([
      "subtitles-off",
      "track-subtitle-3",
      "track-subtitle-4",
    ]);
    expect(subs.options[1]).toMatchObject({
      title: "Português (Brasil)",
      detail: null,
      selected: true,
    });

    const audio = marqueeAudioOptions(sample);
    expect(audio.emptyNote).toBeNull();
    expect(audio.options[0]).toMatchObject({
      title: "English",
      detail: null,
      selected: true,
    });
  });

  describe("how a Track is named", () => {
    const named = (...tracks: Array<Partial<Track> & { id: number }>) =>
      marqueeSubtitleOptions(
        playback({ tracks: tracks.map((one) => track({ kind: "subtitle", ...one })) }),
      )
        .options.slice(1)
        .map(({ title, detail }) => [title, detail]);

    test("is led by its language as the interface names it, whatever code the file used", () => {
      expect(
        named(
          { id: 1, language: "eng", title: "Commentary by the director" },
          { id: 2, language: "pob" },
          { id: 4, language: "ger" },
          { id: 5, language: "es-MX" },
          { id: 6, language: "fil" },
        ),
      ).toEqual([
        ["English", "Commentary by the director"],
        ["Português (Brasil)", null],
        ["Deutsch", null],
        ["Español (Latinoamérica)", null],
        ["fil", null],
      ]);
    });

    test("leaves out a title that only repeats the first line", () => {
      expect(
        named(
          { id: 1, language: "eng", title: "English (SDH)" },
          { id: 2, language: "fre", title: "French forced" },
          { id: 3, language: "por-BR", title: "Português (BR)" },
        ),
      ).toEqual([
        ["English · hearing impaired", null],
        ["Français · forced", null],
        ["Português (Brasil)", null],
      ]);
    });

    test("says hearing impaired and forced from the flags", () => {
      expect(
        named(
          { id: 1, language: "en", hearingImpaired: true },
          { id: 2, language: "en", forced: true, title: "Signs & songs" },
        ),
      ).toEqual([
        ["English · hearing impaired", null],
        ["English · forced", "Signs & songs"],
      ]);
    });

    test("says it from the title where no flag does", () => {
      expect(
        named(
          { id: 1, language: "en", title: "Full [CC]" },
          { id: 2, language: "es", title: "Forzados (Forced)" },
          { id: 3, language: "en", title: "For the hard of hearing" },
        ),
      ).toEqual([
        ["English · hearing impaired", "Full [CC]"],
        ["Español · forced", "Forzados (Forced)"],
        ["English · hearing impaired", "For the hard of hearing"],
      ]);
    });

    test("leads with the title where there is no language", () => {
      expect(
        named(
          { id: 1, title: "Signs" },
          { id: 2, language: "und", title: "Full", hearingImpaired: true },
          { id: 3 },
        ),
      ).toEqual([
        ["Signs", null],
        ["Full · hearing impaired", null],
        ["Track 3", null],
      ]);
    });

    test("keeps two Tracks of one language apart", () => {
      expect(
        named(
          { id: 1, language: "por", codec: "subrip" },
          { id: 2, language: "por", codec: "ass" },
          { id: 3, language: "eng", codec: "subrip", embedded: false },
          { id: 4, language: "eng", codec: "subrip", embedded: false },
        ),
      ).toEqual([
        ["Português", "In the file · subrip"],
        ["Português", "In the file · ass"],
        ["English", "External · subrip · Track 3"],
        ["English", "External · subrip · Track 4"],
      ]);
    });
  });

  test("picture panel has Aspect and Crop without Statistics", () => {
    const pic = marqueePicturePanel(playback({ crop: null }));
    expect(pic.aspect[0]).toMatchObject({
      title: "Source",
      detail: "The shape the Stream carries",
      selected: true,
    });
    expect(pic.crop[0]).toMatchObject({ title: "Full frame", selected: true });
    expect(pic.autocropLabel).toBe("Autocrop");
    expect(pic.autocropNote).toBe("Autocrop finds the black bars and keeps the picture inside them.");

    const cropped = marqueePicturePanel(
      playback({ crop: { width: 1920, height: 800, x: 0, y: 140 } }),
    );
    expect(cropped.autocropLabel).toBe("Restore full frame");
    expect(cropped.autocropNote).toBe("Autocrop keeps 1920×800+0+140.");
  });

  test("speed panel labels 1× as Normal and marks selected rate", () => {
    const options = marqueeSpeedOptions(playback({ speed: 1 }));
    expect(options.find((o) => o.key === "speed-1")).toMatchObject({
      title: "1× · Normal",
      selected: true,
    });
    expect(options.find((o) => o.key === "speed-1.25")).toMatchObject({
      title: "1.25×",
      selected: false,
    });
  });

  test("chapters panel numbers chapters and disables Previous/Next at bounds", () => {
    const panel = marqueeChaptersPanel(
      playback({
        chapters: [
          { index: 0, title: "Cold open", time: 0 },
          { index: 1, title: "Lumon", time: 278 },
        ],
        chapter: 0,
      }),
    );
    expect(panel.previousDisabled).toBe(true);
    expect(panel.nextDisabled).toBe(false);
    expect(panel.chapters[0]).toMatchObject({
      title: "1 · Cold open",
      detail: "0:00",
      selected: true,
    });
    expect(panel.chapters[1]).toMatchObject({
      title: "2 · Lumon",
      detail: "4:38",
      selected: false,
    });
  });

  test("details panel carries Torrent status and Playback statistics", () => {
    const details = marqueeDetailsPanel(
      playback({
        stalled: true,
        torrent: { phase: "fetching", peers: 2, rate: 120_000 },
        resolution: { width: 3840, height: 2160 },
        nowPlaying: {
          video: { type: "movie", id: "tt1" },
          addon: "torrentio",
          name: "4K DV",
          description: null,
          filename: null,
          bingeGroup: null,
        },
        buffered: { start: 890, end: 901.4 },
        statistics: { bitrate: 38_400_000, droppedFrames: 0, hardwareDecode: "d3d11va" },
      }),
      900,
    );
    expect(details.torrentRows).toEqual([
      { label: "State", value: "Waiting for data" },
      { label: "Engine", value: "Fetching" },
      { label: "Peers", value: "2 connected" },
      { label: "Speed", value: "120 kB/s" },
    ]);
    expect(details.playbackRows).toEqual([
      { label: "Picture", value: "3840×2160 · 4K DV" },
      { label: "Bitrate", value: "38.4 Mbps" },
      { label: "Decoder", value: "Hardware · d3d11va" },
      { label: "Dropped frames", value: "0" },
      { label: "Buffered", value: "1.4 s ahead" },
    ]);

    const direct = marqueeDetailsPanel(playback({ torrent: null, buffered: null }), 900);
    expect(direct.torrentRows).toBeNull();
  });

  test("marqueeEpisodeRow formats playing vs other episodes", () => {
    const video = {
      id: "tt1:2:3",
      name: "Who Is Alive?",
      season: 2,
      episode: 3,
      thumbnail: "https://images.test/e3.jpg",
      airDate: "2025-01-31",
      description: "Reintegration begins.",
    };
    const today = new Date(Date.UTC(2025, 2, 1));
    expect(marqueeEpisodeRow(video, "tt1:2:3", null, 1072, 2913, today)).toEqual({
      id: "tt1:2:3",
      title: "E3 · Who Is Alive?",
      detail: "Playing now · 17:52 of 48:33",
      still: "https://images.test/e3.jpg",
      playing: true,
      progress: 1072 / 2913,
    });
    expect(marqueeEpisodeRow(video, "tt1:2:4", null, 100, 2913, today)).toEqual({
      id: "tt1:2:3",
      title: "E3 · Who Is Alive?",
      detail: "31 Jan 2025 · Reintegration begins.",
      still: "https://images.test/e3.jpg",
      playing: false,
      progress: null,
    });
  });
});

describe("chapterName", () => {
  test("is the container's title, else the Chapter's place", () => {
    expect(chapterName({ index: 2, title: "Cold open" })).toBe("Cold open");
    expect(chapterName({ index: 2, title: null })).toBe("Chapter 3");
  });
});
