import { describe, expect, it } from "vitest";

import { releaseName, streamFacts, streamFactsRow } from "./streamFacts";
import type { Stream } from "./wire";

function stream(parts: Partial<Stream> = {}): Stream {
  return {
    name: null,
    description: null,
    playback: { kind: "direct", url: "https://example.org/v.mkv" },
    filename: null,
    bingeGroup: null,
    ...parts,
  };
}

/** The facts as a row prints them, in its order; an unread one is left out. */
function read(parts: Partial<Stream>): string {
  const facts = streamFacts(stream(parts));
  return [facts.resolution, facts.source, ...facts.hdr, facts.audio, facts.size]
    .filter(Boolean)
    .join(" | ");
}

describe("streamFacts over the shapes Addons write", () => {
  it.each<[string, Partial<Stream>, string]>([
    [
      "a scene name in the filename",
      { filename: "Night.of.the.Living.Dead.1968.2160p.UHD.BluRay.REMUX.DV.HDR10.HEVC.TrueHD.7.1.Atmos-GRP.mkv" },
      "4K | BluRay REMUX | Dolby Vision | HDR10 | TrueHD Atmos 7.1",
    ],
    [
      "underscores and lower case",
      { filename: "his_girl_friday_1940_720p_web_dl_aac2.0_h264-grp.mp4" },
      "720p | WEB-DL | AAC 2.0",
    ],
    [
      "a Torrentio-shaped answer",
      {
        name: "[RD+] Torrentio\n4k DV | HDR",
        description:
          "Metropolis.1927.2160p.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-GRP\n👤 214 💾 18.4 GB ⚙️ ThePirateBay\n🇬🇧 / 🇫🇷",
      },
      "4K | WEB-DL | Dolby Vision | HDR | DD+ Atmos 5.1 | 18.4 GB",
    ],
    [
      "a Comet-shaped answer with marked lines",
      {
        name: "[TB⚡] Comet 1080p",
        description:
          "📄 Charade.1963.1080p.BluRay.x265.mkv\n📹 hevc • HDR10+ | 🔊 DTS-HD MA • 5.1\n💾 8.4 GB 👤 12 🔎 Indexer",
      },
      "1080p | BluRay | HDR10+ | DTS-HD MA 5.1 | 8.4 GB",
    ],
    [
      "an AIOStreams-shaped answer",
      {
        name: "[RD⏳] 4K",
        description:
          "🎬 Nosferatu (1922)\n🎥 BluRay REMUX 📺 HDR10 | DV\n🎧 TrueHD | Atmos 🔊 7.1\n📦 62.1 GB 🔍 Comet",
      },
      "4K | BluRay REMUX | Dolby Vision | HDR10 | TrueHD Atmos 7.1 | 62.1 GB",
    ],
    [
      "brackets and an anime group",
      { filename: "[Group] Some Show - 05 (1080p) [ABCD1234].mkv" },
      "1080p",
    ],
    [
      "a camera recording",
      { name: "Torrentio\nCAM", description: "The.General.1926.HDCAM.x264\n👤 3 💾 1.2 GB" },
      "CAM | 1.2 GB",
    ],
    ["a telesync", { filename: "The.Kid.1921.1080p.HDTS.x264-GRP.mkv" }, "1080p | TS"],
    ["a broadcast capture", { filename: "Some.Show.S02E03.HDTV.x264-GRP.mkv" }, "HDTV"],
    [
      "a web rip in HLG",
      { filename: "Sunrise.1927.2160p.WEBRip.HLG.EAC3.5.1.mkv" },
      "4K | WEBRip | HLG | DD+ 5.1",
    ],
    [
      "only the size the Addon gave in bytes",
      { filename: "Some.Film.2001.480p.DVDRip.AC3.avi", videoSize: 1454085325 },
      "480p | DVD | DD | 1.35 GB",
    ],
    ["a direct server with nothing to read", { name: "Server 1" }, ""],
    ["a title with no technical part", { filename: "Some Home Video.mp4" }, ""],
    ["a screener", { filename: "Safety.Last.1923.DVDScr.XviD.avi" }, "SCR"],
    ["a bare WEB", { filename: "Faust.1926.1080p.WEB.h264-GRP.mkv" }, "1080p | WEB"],
    ["DTS before a codec", { filename: "Faust.1926.1080p.BluRay.DTS.x264-GRP.mkv" }, "1080p | BluRay | DTS"],
    ["DTS:X", { filename: "Faust.1926.2160p.BluRay.DTS-X.7.1-GRP.mkv" }, "4K | BluRay | DTS:X 7.1"],
  ])("reads %s", (_, parts, expected) => {
    expect(read(parts)).toBe(expected);
  });
});

describe("streamFacts never reads a Title's words as attributes", () => {
  it.each<[string, Partial<Stream>, string]>([
    ["CAM, TS and WEB before the year", { filename: "Cam.TS.Web.of.HDR.MA.2018.1080p.mkv" }, "1080p"],
    ["a film called Cam with no tags", { filename: "Cam.mkv" }, ""],
    ["a plain title line", { description: "The Cam in the Web" }, ""],
    ["a title and its year", { description: "Cam (2018)" }, ""],
    ["a year that looks like a resolution", { filename: "Space.Year.2160.2021.720p.WEB-DL.mkv" }, "720p | WEB-DL"],
    ["a year in the Title before the release year", { filename: "Blade.City.2049.2017.1080p.BluRay.mkv" }, "1080p | BluRay"],
    ["a film called by a year", { filename: "1917.1080p.BluRay.mkv" }, "1080p | BluRay"],
    ["an episode named with tags' words", { filename: "Some.Show.S01E02.Web.of.TS.Cam.1080p.WEB-DL.mkv" }, "1080p | WEB-DL"],
    ["an episode number", { filename: "Some.Show.S10E80.mkv" }, ""],
    ["a release group called CAM", { filename: "Some.Film.2020.1080p.BluRay.x264-CAM.mkv" }, "1080p | BluRay"],
    ["a release group called HDR", { filename: "Some.Film.2020.1080p.WEB-DL.x264-HDR[tracker].mkv" }, "1080p | WEB-DL"],
    ["a .ts file extension", { filename: "Some.Film.2020.1080p.ts" }, "1080p"],
    ["a WEB-DL at the very end", { filename: "Some.Film.2020.1080p.WEB-DL.mkv" }, "1080p | WEB-DL"],
    ["a provider's name", { description: "👤 3 💾 2 GB ⚙️ HDR-CAM-Web" }, "2 GB"],
  ])("leaves out %s", (_, parts, expected) => {
    expect(read(parts)).toBe(expected);
  });
});

describe("streamFacts when the places disagree", () => {
  it("takes the file's own name over the Addon's badge and description", () => {
    expect(
      read({
        filename: "Some.Film.2020.1080p.WEB-DL.mkv",
        name: "Torrentio\n4k BluRay",
        description: "Some.Film.2020.2160p.BluRay",
      }),
    ).toBe("1080p | WEB-DL");
  });

  it("takes the file line of a season pack over the pack's name", () => {
    expect(
      read({
        description: "Some.Show.S01.2160p.BluRay\nSome.Show.S01E01.1080p.WEB-DL.mkv\n👤 3",
      }),
    ).toBe("1080p | WEB-DL");
  });

  it("fills what the filename leaves unsaid from the badge", () => {
    expect(read({ filename: "Some.Film.2020.WEB-DL.mkv", name: "Torrentio\n4k HDR" })).toBe(
      "4K | WEB-DL | HDR",
    );
  });

  it("leaves out an attribute a single place says two ways", () => {
    expect(read({ description: "Some.Film.2020.2160p.1080p.WEB-DL.BluRay" })).toBe("");
  });
});

describe("streamFacts and the debrid state", () => {
  it.each<[string, boolean | null]>([
    ["[RD+] Torrentio\n1080p", true],
    ["[TB⚡] Comet 1080p", true],
    ["[RD download] Torrentio\n1080p", false],
    ["[AD⏳] 1080p", false],
    ["Torrentio\n1080p", null],
  ])("reads %j as %s", (name, cached) => {
    expect(streamFacts(stream({ name })).cached).toBe(cached);
  });
});

describe("streamFacts over a long list", () => {
  it("reads each Stream once", () => {
    const one = stream({ filename: "Some.Film.2020.1080p.WEB-DL.mkv" });
    expect(streamFacts(one)).toBe(streamFacts(one));
  });
});

describe("streamFactsRow", () => {
  const full = stream({
    name: "[RD+] Torrentio\n4k DV",
    description:
      "Metropolis.1927.2160p.BluRay.REMUX.DV.TrueHD.7.1.Atmos-GRP\n👤 214 💾 62.1 GB ⚙️ Indexer",
  });

  it("names the row by the facts in order, then the Addon", () => {
    expect(streamFactsRow(full, { ownText: false, addon: "Torrentio" })).toMatchObject({
      tier: "4K",
      headline: "BluRay REMUX · Dolby Vision",
      details: "TrueHD Atmos 7.1 · 62.1 GB",
      cached: "Cached",
      label: "4K, BluRay REMUX, Dolby Vision, TrueHD Atmos 7.1, 62.1 GB, Cached, Torrentio",
    });
  });

  it("keeps everything the Addon wrote one step away", () => {
    const row = streamFactsRow(full, { ownText: false, addon: "Torrentio" });
    for (const words of ["[RD+] Torrentio", "Metropolis.1927", "👤 214", "Indexer"]) {
      expect(row?.fullText).toContain(words);
    }
  });

  it("adds a filename the description does not carry to the full text", () => {
    const row = streamFactsRow(
      stream({ filename: "Some.Film.2020.1080p.mkv", description: "👤 3" }),
      { ownText: false, addon: "Addon" },
    );
    expect(row?.fullText).toContain("Some.Film.2020.1080p.mkv");
  });

  it("does not repeat a release the filename only adds an extension to", () => {
    const row = streamFactsRow(
      stream({
        filename: "Some.Film.2020.1080p-GRP.mkv",
        description: "Some.Film.2020.1080p-GRP\n👤 3",
      }),
      { ownText: false, addon: "Addon" },
    );
    expect(row?.fullText).not.toContain("mkv");
  });

  it("is a standard row on a resolution or a source alone", () => {
    for (const filename of ["A.2020.1080p.mkv", "A.2020.BluRay.mkv"]) {
      expect(streamFactsRow(stream({ filename }), { ownText: false, addon: "A" })).not.toBeNull();
    }
  });

  it("falls back to the Addon's text with neither, whatever else was read", () => {
    expect(
      streamFactsRow(stream({ name: "Server 1", description: "🔊 Atmos 💾 2 GB" }), {
        ownText: false,
        addon: "A",
      }),
    ).toBeNull();
  });

  it("falls back for every Stream when the owner asks for the Addon's own text", () => {
    expect(streamFactsRow(full, { ownText: true, addon: "Torrentio" })).toBeNull();
  });
});

describe("the release name of a standard row", () => {
  it("drops the icon an Addon puts before it and nothing of the name", () => {
    expect(releaseName("📄 The.General.1926.1080p.BluRay")).toBe("The.General.1926.1080p.BluRay");
    expect(releaseName("[Group] Show - 05 (1080p)")).toBe("[Group] Show - 05 (1080p)");
    expect(releaseName("1917 (2019) 1080p")).toBe("1917 (2019) 1080p");
    expect(releaseName("🎬")).toBe("🎬");
  });
});

describe("a badge that says only HDR", () => {
  const hdr = (name: string, description: string) =>
    streamFacts(stream({ name, description })).hdr;

  it("takes the kind another place names, and nothing the badge denies", () => {
    expect(hdr("Addon\n4k DV | HDR", "The.General.1926.2160p.DV.HDR10.TrueHD-GRP")).toEqual([
      "Dolby Vision",
      "HDR10",
    ]);
    expect(hdr("Addon\n4k HDR", "The.General.1926.2160p.HDR10+.TrueHD-GRP")).toEqual(["HDR10+"]);
    expect(hdr("Addon\n4k HDR", "The.General.1926.2160p.WEB-DL-GRP")).toEqual(["HDR"]);
    expect(hdr("Addon\n4k DV", "The.General.1926.2160p.HDR10-GRP")).toEqual(["Dolby Vision"]);
  });
});
