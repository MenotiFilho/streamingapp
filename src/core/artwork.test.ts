import { describe, expect, test } from "vitest";

import { sizedArt } from "./artwork";

const tmdb = (size: string) => `https://image.tmdb.org/t/p/${size}/abc.jpg`;

describe("the artwork address asked for", () => {
  test.each([
    [208, 1, "w342"],
    [104, 1.5, "w185"],
    [208, 2, "w500"],
    [416, 1, "w500"],
    [416, 2, "w780"],
    [900, 2, "w780"],
  ] as const)("a poster drawn %s wide at %s asks for %s", (width, ratio, size) => {
    expect(sizedArt(tmdb("original"), "poster", width, ratio)).toBe(tmdb(size));
  });

  test.each([
    [640, 1, "w780"],
    [1280, 1, "w1280"],
    [1920, 1, "original"],
    [960, 2, "original"],
    [1920, 2, "original"],
  ] as const)("a backdrop drawn %s wide at %s asks for %s", (width, ratio, size) => {
    expect(sizedArt(tmdb("original"), "backdrop", width, ratio)).toBe(tmdb(size));
  });

  test.each([
    [1920, 1, "w1280"],
    [960, 2, "w1280"],
    [2560, 1, "original"],
  ] as const)("on a small device a backdrop drawn %s wide at %s asks for %s", (width, ratio, size) => {
    expect(sizedArt(tmdb("original"), "backdrop", width, ratio, true)).toBe(tmdb(size));
  });

  test("a small device's posters are read as anywhere else", () => {
    expect(sizedArt(tmdb("original"), "poster", 208, 2, true)).toBe(tmdb("w500"));
  });

  test("a size TMDB crops to is a size like any other", () => {
    expect(sizedArt(tmdb("w600_and_h900_bestv2"), "poster", 208, 1)).toBe(tmdb("w342"));
    expect(sizedArt(tmdb("w220_and_h330_face"), "poster", 208, 1)).toBe(tmdb("w220_and_h330_face"));
  });

  test.each([
    [1280, false, "w1280"],
    [2560, false, "original"],
    [1920, true, "w1280"],
  ] as const)("a w780 backdrop drawn %s wide is asked for larger", (width, small, size) => {
    expect(sizedArt(tmdb("w780"), "backdrop", width, 1, small)).toBe(tmdb(size));
  });

  test("a poster is never asked for larger than the address gave", () => {
    expect(sizedArt(tmdb("w342"), "poster", 416, 2)).toBe(tmdb("w342"));
    expect(sizedArt(tmdb("w500"), "poster", 208, 1)).toBe(tmdb("w342"));
  });

  test.each([
    "https://images.test/t/p/original/abc.jpg",
    "https://image.tmdb.org/t/p/h632/abc.jpg",
    "https://image.tmdb.org/other/abc.jpg",
    "not an address",
  ])("leaves %s as it was", (url) => {
    expect(sizedArt(url, "poster", 208, 1)).toBe(url);
  });

  test("keeps nothing as nothing", () => {
    expect(sizedArt(null, "poster", 208, 1)).toBeNull();
    expect(sizedArt(undefined, "poster", 208, 1)).toBeUndefined();
  });
});
