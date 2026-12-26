/**
 * How a carousel's row answers a focus (#487): the least movement along x that
 * shows the card with the row's own room, gliding when a person walked there
 * and at once when the row is being placed.
 */
import { act, fireEvent, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

const glides = vi.hoisted(
  () => [] as { from: number; to: number; stopped: boolean; step: (value: number) => void }[],
);
vi.mock("motion/react", async (original) => ({
  ...(await original<typeof import("motion/react")>()),
  animate: (from: number, to: number, options: { onUpdate: (value: number) => void }) => {
    const glide = { from, to, stopped: false, step: options.onUpdate };
    glides.push(glide);
    return { stop: () => void (glide.stopped = true) };
  },
}));

import { markNavigation, markPointer } from "../../core/inputModality";
import { measureRect } from "../layout";
import { focusAndReveal, REVEAL_MARGIN, reveal } from "../reveal";
import { Carousel } from "./Carousel";

/** A 1000px row with 100px of room at each end; 20 cards of 200px, 220px apart. */
const ROOM = 100;
const PITCH = 220;
const CARD = 200;

function row() {
  const view = render(
    <Carousel style={{ overflowX: "auto", paddingLeft: ROOM, paddingRight: ROOM }}>
      {Array.from({ length: 20 }, (_, index) => (
        <button key={index} type="button" data-focusable />
      ))}
    </Carousel>,
  );
  const track = view.container.querySelector<HTMLElement>(".mq-carousel-track")!;
  Object.defineProperty(track, "clientWidth", { value: 1000 });
  Object.defineProperty(track, "clientHeight", { value: 300 });
  Object.defineProperty(track, "scrollWidth", { value: 2 * ROOM + 20 * PITCH - 20 });
  track.getBoundingClientRect = () => box(0, 1000);
  const cards = [...track.querySelectorAll("button")];
  cards.forEach((card, index) => {
    card.getBoundingClientRect = () => box(ROOM + index * PITCH - track.scrollLeft, CARD);
  });
  return { track, cards };
}

function box(left: number, width: number) {
  return { x: left, y: 0, left, top: 0, width, height: 300, right: left + width, bottom: 300 } as DOMRect;
}

/** A D-pad step: the key, the focus it moves, the engine's reveal. */
function step(card: HTMLElement) {
  act(() => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
    card.focus();
    reveal(card, { axis: "x" });
  });
}

beforeEach(() => {
  glides.length = 0;
  markNavigation();
});
afterEach(() => {
  cleanup();
  markPointer();
});

describe("a carousel's reveal", () => {
  test("with no arrows to place, a scroll measures no card", () => {
    const { track, cards } = row();
    const measured = vi.fn(() => box(0, CARD));
    cards[0]!.getBoundingClientRect = measured;
    fireEvent.scroll(track);
    expect(measured).not.toHaveBeenCalled();
  });

  test("a card inside the row's room scrolls nothing", () => {
    const { track, cards } = row();
    for (const card of cards.slice(0, 3)) {
      step(card);
    }
    expect(track.scrollLeft).toBe(0);
    expect(glides).toHaveLength(0);
  });

  test("a card past the end glides the least that shows it whole, with the room", () => {
    const { cards } = row();
    // The fourth card ends at 960; the row keeps 100 clear, so 60.
    step(cards[3]!);
    expect(glides.map((glide) => glide.to)).toEqual([60]);
  });

  test("a card past the start glides the least back", () => {
    const { track, cards } = row();
    track.scrollLeft = 1000;
    // The fifth card starts at 980 in the track; 100 clear puts it at 880.
    step(cards[4]!);
    expect(glides.map((glide) => glide.to)).toEqual([880]);
  });

  test("a second press goes on from where the row is going", () => {
    const { track, cards } = row();
    step(cards[3]!);
    act(() => glides[0]!.step(20));
    step(cards[4]!);
    expect(glides[1]).toMatchObject({ from: track.scrollLeft, to: 280 });
    expect(glides[0]!.stopped).toBe(true);
  });

  test("presses faster than the glide never leave the row the card past the row's edge", () => {
    const { track, cards } = row();
    for (const card of cards.slice(3, 9)) {
      step(card);
    }
    const going = glides.at(-1)!.to;
    expect(going - track.scrollLeft).toBeLessThanOrEqual(CARD + ROOM - REVEAL_MARGIN);
  });

  test("a key that moves no focus leaves the row gliding", () => {
    const { cards } = row();
    step(cards[3]!);
    act(() => void window.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" })));
    expect(glides[0]!.stopped).toBe(false);
  });

  test("the wheel and a press take the row from the glide", () => {
    const { cards } = row();
    step(cards[3]!);
    act(() => void window.dispatchEvent(new Event("pointerdown")));
    expect(glides[0]!.stopped).toBe(true);
  });

  test("a card is measured where the row will rest it", () => {
    const { cards } = row();
    step(cards[3]!);
    expect(measureRect(cards[3]!).x).toBe(ROOM + 3 * PITCH - 60);
  });

  test("a row just drawn is placed at once, as when Back returns to a page", () => {
    const { track, cards } = row();
    act(() => focusAndReveal(cards[12]));
    expect(glides).toHaveLength(0);
    // Card 13 ends at 2940; the least that shows it with the room.
    expect(track.scrollLeft).toBe(2040);
  });

  test("after More the first new card is shown without centring the row", () => {
    const { track, cards } = row();
    step(cards[3]!);
    act(() => glides[0]!.step(60));
    act(() => focusAndReveal(cards[4], { force: true }));
    expect(document.activeElement).toBe(cards[4]);
    expect(glides.at(-1)!.to).toBe(280);
    expect(track.scrollLeft).toBe(60);
  });

  test("a mouse's cut-off press keeps its own small move", () => {
    markPointer();
    const { track, cards } = row();
    act(() => focusAndReveal(cards[4], { mode: "nearest", force: true }));
    // The card ends at 1180 and the press asks only for the reveal's 24.
    expect(track.scrollLeft).toBe(204);
    expect(glides).toHaveLength(0);
  });
});
