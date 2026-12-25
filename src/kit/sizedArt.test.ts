import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

import { useSizedArt } from "./sizedArt";

const tmdb = (size: string) => `https://image.tmdb.org/t/p/${size}/abc.jpg`;

function resizeTo(width: number) {
  vi.stubGlobal("innerWidth", width);
  act(() => void window.dispatchEvent(new Event("resize")));
}

const wholeWindow = () => window.innerWidth;

afterEach(() => vi.unstubAllGlobals());

it("asks for a larger file once the window has grown past the one it has", () => {
  vi.stubGlobal("innerWidth", 1100);
  const art = renderHook(() => useSizedArt(tmdb("original"), "backdrop", wholeWindow));
  expect(art.result.current).toBe(tmdb("w1280"));

  resizeTo(2560);
  expect(art.result.current).toBe(tmdb("original"));
});

it("keeps the file it has when the window shrinks", () => {
  vi.stubGlobal("innerWidth", 2560);
  const art = renderHook(() => useSizedArt(tmdb("original"), "backdrop", wholeWindow));

  resizeTo(700);
  expect(art.result.current).toBe(tmdb("original"));
});
