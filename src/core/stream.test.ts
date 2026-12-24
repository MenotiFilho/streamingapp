import { describe, expect, test } from "vitest";

import type { Stream, Title, Video } from "./wire";
import { playStreamAction, streamsSubject, theFilm } from "./stream";
import { titleStubOf } from "./title";
import { NO_TITLE_FACTS } from "./testing/titleFacts";

function film(overrides: Partial<Title> = {}): Title {
  return {
    addon: "community.stremboxd",
    id: "tt0133093",
    ...NO_TITLE_FACTS,
    key: { kind: "addon", addon: "community.stremboxd", id: "tt0133093" },
    type: "movie",
    name: "The Matrix",
    poster: null,
    background: null,
    logo: null,
    description: null,
    releaseInfo: null,
    runtime: null,
    imdbRating: null,
    genres: [],
    videos: [],
    ...overrides,
  };
}

describe("the Video a film is watched as", () => {
  test("an Addon's own Title is played by the id its Addon indexes", () => {
    expect(theFilm(film()).id).toBe("tt0133093");
  });

  test("a Title TMDB met is played in TMDB's spelling, so progress unifies", () => {
    expect(
      theFilm(
        film({
          key: { kind: "tmdb", id: 603 },
        }),
      ).id,
    ).toBe("tmdb:603");
  });
});

describe("what the Streams are Streams of", () => {
  const video: Video = {
    id: "tt0903747:1:2",
    name: "Cat's in the Bag...",
    season: 1,
    episode: 2,
    thumbnail: null,
    airDate: null,
  };
  const series = film({ id: "tt0903747", type: "series", name: "Breaking Bad" });

  test("a series' episode is named by its number and the name the Addon gave", () => {
    expect(streamsSubject(series, null, video)).toBe("S1E2 — Cat's in the Bag...");
  });

  test("a film is named by its Title, with the card standing in for a sparse answer", () => {
    const sparse = film({ id: "tt0133093", name: "tt0133093" });

    expect(
      streamsSubject(
        sparse,
        { id: "tt0133093", type: "movie", name: "The Matrix", poster: null },
        {
          id: "tt0133093",
          name: null,
          season: null,
          episode: null,
          thumbnail: null,
          airDate: null,
        },
      ),
    ).toBe("The Matrix");
  });

  test("a Video with no number is named by its name, and by its id when it has none", () => {
    expect(streamsSubject(series, null, { ...video, season: null, episode: null })).toBe(
      "Cat's in the Bag...",
    );
    expect(
      streamsSubject(series, null, { ...video, season: null, episode: null, name: null }),
    ).toBe("tt0903747:1:2");
  });
});

describe("the Action a chosen Stream is", () => {
  const video: Video = {
    id: "tt0133093",
    name: null,
    season: null,
    episode: null,
    thumbnail: null,
    airDate: null,
  };
  const stream: Stream = {
    name: "4k DV\nHDR",
    description: "A release, in the Addon's words.",
    playback: { kind: "direct", url: "https://example.test/film.mkv" },
    filename: "film.mkv",
    bingeGroup: null,
  };

  test("the Video, the Addon, the candidate and the Title card travel exactly as sent", () => {
    expect(playStreamAction(film(), video, "torrentio", stream)).toEqual({
      type: "play_stream",
      video: { type: "movie", id: video.id },
      addon: "torrentio",
      stream,
      title: titleStubOf(film()),
    });
  });

  test("a torrent goes back whole: infoHash, file, sources", () => {
    const torrent: Stream = {
      name: "Torrentio\n1080p",
      description: null,
      playback: {
        kind: "torrent",
        infoHash: "c12fe1c06bba254a9dc9f519b335aa7c1367a88a",
        fileIdx: 3,
        sources: ["tracker:udp://tracker.example.org:1337", "dht:c12fe1c06bba254a9dc9f519b335aa7c1367a88a"],
      },
      filename: "Show.S01E03.mkv",
      bingeGroup: "torrentio|1080p",
    };

    const action = playStreamAction(film(), video, "torrentio", torrent);

    expect(action.stream).toEqual(torrent);
    expect(JSON.parse(JSON.stringify(action)).stream.playback).toEqual(torrent.playback);
  });

  test("the card stands in for what a sparse meta answer left out", () => {
    const sparse = film({ name: "tt0133093", poster: null });

    const action = playStreamAction(sparse, video, "torrentio", stream, {
      name: "The Matrix",
      poster: "https://images.test/matrix.jpg",
      background: "https://images.test/matrix-backdrop.jpg",
    });

    expect(action.title).toEqual({
      addon: "community.stremboxd",
      id: "tt0133093",
      type: "movie",
      name: "The Matrix",
      poster: "https://images.test/matrix.jpg",
      background: "https://images.test/matrix-backdrop.jpg",
    });
  });

  test("a Title with no backdrop carries no background key at all", () => {
    const action = playStreamAction(film(), video, "torrentio", stream, {
      name: "The Matrix",
      poster: null,
    });

    expect(action.title).not.toHaveProperty("background");
    expect(action.title).not.toHaveProperty("logo");
  });

  test("carries the Title's wordmark logo on play_stream when present", () => {
    const action = playStreamAction(
      film({ logo: "https://images.test/matrix-logo.png" }),
      video,
      "torrentio",
      stream,
    );

    expect(action.title.logo).toBe("https://images.test/matrix-logo.png");
  });
});
