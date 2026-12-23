import { describe, expect, it } from "vitest";

import { languageGroups, streamLanguages } from "./streamLanguages";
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

/** `audio` `subs` `unsaid` and the marks, as read; an empty part is left out. */
function read(parts: Partial<Stream>): string {
  const found = streamLanguages(stream(parts));
  const part = (name: string, tags: string[]) => (tags.length ? `${name} ${tags.join(" ")}` : null);
  return [
    part("audio", found.audio),
    part("subs", found.subtitles),
    part("unsaid", found.unsaid),
    found.audioMark,
    found.multiSubs ? "MultiSubs" : null,
  ]
    .filter(Boolean)
    .join(" | ");
}

describe("streamLanguages reads what is written", () => {
  it.each<[string, Partial<Stream>, string]>([
    ["bare flags", { description: "👤 3 💾 2 GB\n🇬🇧 / 🇧🇷" }, "unsaid en pt-BR"],
    ["American and Australian flags", { description: "🇺🇸 🇦🇺" }, "unsaid en"],
    ["Spain and Mexico apart", { description: "🇪🇸 / 🇲🇽 / 🇵🇹" }, "unsaid es-ES es-419 pt-PT"],
    ["a country with no plain language", { description: "🇮🇳 / 🇨🇭 / 🇧🇪 / 🇫🇷" }, "unsaid fr"],
    ["flags after the provider", { description: "👤 3 ⚙️ Indexer 🇮🇹" }, "unsaid it"],
    ["multi audio beside flags", { description: "Multi Audio / 🇬🇧 / 🇮🇹" }, "unsaid en it | Multi"],
    [
      "labels",
      { description: "Audio: English, Portuguese (Brazil)\nSubs: PT-BR, ES" },
      "audio en pt-BR | subs pt-BR es",
    ],
    ["labels in one line", { name: "1080p | Audio: ENG | Subtitles: POR" }, "audio en | subs pt"],
    [
      "label marks",
      { description: "🔊 Atmos | DD+ 🗣️ English / French 💬 German" },
      "audio en fr | subs de",
    ],
    ["short codes in a labelled list", { description: "🎧 IT, EN 📝 NO" }, "audio it en | subs no"],
    ["a globe's list", { description: "🌎 English | Italian" }, "unsaid en it"],
    ["a separated list of codes", { description: "EN/PT/IT" }, "unsaid en pt it"],
    ["Dublado and Legendado", { description: "Dublado / Legendado" }, "audio pt | subs pt"],
    ["DUBBED alone", { filename: "Film.2020.1080p.DUBBED.mkv" }, ""],
    ["a dual release", { filename: "Film.2020.1080p.WEB-DL.DUAL.H264-GRP.mkv" }, "Dual"],
    ["Dual Audio spelled out", { filename: "Film.2020.1080p.Dual.Audio.MSubs.mkv" }, "Dual | MultiSubs"],
    ["a French multi", { filename: "Film.2020.1080p.MULTi.VFF.BluRay-GRP.mkv" }, "audio fr | Multi"],
    ["Italian and English", { filename: "Film.2020.1080p.BluRay.iTA.ENG.x264-GRP.mkv" }, "unsaid it en"],
    ["Italian subtitles after Sub", { filename: "Film.2020.1080p.iTA.ENG.Sub.iTA.mkv" }, "subs it | unsaid it en"],
    ["Latino", { filename: "Film.2020.1080p.LATINO.mkv" }, "unsaid es-419"],
    ["VOSTFR", { filename: "Show.S01E02.VOSTFR.1080p.WEB.mkv" }, ""],
    ["VOSTFR in the tags", { filename: "Show.S01E02.1080p.VOSTFR.WEB.mkv" }, "subs fr"],
    ["ESub", { filename: "Film.2020.720p.ESub.mkv" }, "subs en"],
    ["one language before SUBS", { filename: "Film.2020.720p.ENG.SUBS.mkv" }, "subs en"],
    ["PT-BR at a release's end", { filename: "Film.2020.1080p.DUAL.PT-BR.mkv" }, "unsaid pt-BR | Dual"],
    ["a badge naming one", { name: "Addon\n4k | Latino" }, "unsaid es-419"],
  ])("%s", (_, parts, expected) => {
    expect(read(parts)).toBe(expected);
  });
});

describe("streamLanguages does not read a Title's words", () => {
  it.each<[string, Partial<Stream>]>([
    ["The Italian Job", { filename: "The.Italian.Job.1969.1080p.BluRay.mkv" }],
    ["French Kiss", { filename: "French.Kiss.1995.720p.mkv" }],
    ["English Patient with no year", { filename: "English.Patient.1080p.mkv" }],
    ["a title line", { description: "The English Patient" }],
    ["a film called It", { description: "IT" }],
    ["a one-word title", { description: "French" }],
    ["a title and year", { description: "The Spanish Prisoner (1997)" }],
    ["an episode called Latino", { filename: "Show.S01E02.Latino.Dual.1080p.WEB-DL.mkv" }],
    ["a titled line", { description: "🎬 English / French" }],
    ["short codes among other words", { description: "It Is In The No" }],
    ["a provider", { description: "👤 3 ⚙️ German" }],
  ])("%s", (_, parts) => {
    expect(read(parts)).toBe("");
  });
});

describe("languageGroups", () => {
  const found = {
    audio: ["en", "fr", "de", "it", "pt-BR"],
    subtitles: ["es", "pt"],
    unsaid: [],
    audioMark: "Multi" as const,
    multiSubs: true,
  };

  it("puts the person's own languages first and ends a long list in a count", () => {
    expect(
      languageGroups(found, { audioLanguages: ["pt-BR"], subtitleLanguages: ["pt-BR"] }),
    ).toEqual([
      { kind: "audio", codes: "PT-BR EN FR +2", spoken: "Audio Portuguese (Brazil), English, French, German, Italian" },
      { kind: "subtitles", codes: "PT ES", spoken: "Subtitles Portuguese, Spanish" },
    ]);
  });

  it("shows a mark only where no language of its kind is named", () => {
    expect(
      languageGroups({ ...found, audio: [], subtitles: [], unsaid: ["es-419"] }),
    ).toEqual([
      { kind: "audio", codes: "Multi", spoken: "Multi audio" },
      { kind: "subtitles", codes: "Multi", spoken: "Multi subtitles" },
      { kind: "unsaid", codes: "ES-LA", spoken: "Languages Spanish (Latin America)" },
    ]);
  });
});
