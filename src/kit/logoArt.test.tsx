import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Opening } from "./Opening";
import { PhoneWideCard } from "./phone/PhoneWideCard";
import { Poster } from "./Poster";
import { lookOfLogo } from "./logoArt";
import { WideCard } from "./WideCard";

/** Every image asked for, none of them in until a test says so. */
let asked: { src: string; image: EventTarget }[] = [];

beforeEach(() => {
  asked = [];
  vi.stubGlobal(
    "Image",
    class extends EventTarget {
      complete = false;
      naturalWidth = 0;
      set src(value: string) {
        asked.push({ src: value, image: this });
      }
    },
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
});

const tell = (src: string, event: "load" | "error") =>
  act(() => {
    asked.find((each) => each.src === src)?.image.dispatchEvent(new Event(event));
  });
const drawn = (container: HTMLElement, src: string) => container.querySelector(`img[src="${src}"]`);

describe("a logo on its way", () => {
  it("is fetched after the poster of its card, once, when the page is idle", () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { container } = render(
      <>
        <Poster name="Dune" poster="https://art.test/p.jpg" logo="https://art.test/warm.png" />
        <Poster name="Plain" poster="https://art.test/q.jpg" />
      </>,
    );
    expect(asked).toEqual([]);

    const posters = [...container.querySelectorAll("img")];
    posters.forEach((art) => fireEvent.load(art));
    posters.forEach((art) => fireEvent.load(art));
    expect(asked).toEqual([]);
    act(() => vi.runAllTimers());
    vi.useRealTimers();
    expect(asked.map(({ src }) => src)).toEqual(["https://art.test/warm.png"]);
  });

  it.each([
    [
      "a wide card",
      (logo: string) => <WideCard name="Dune" backdrop="https://art.test/b.jpg" logo={logo} />,
    ],
    [
      "the phone's wide card",
      (logo: string) => (
        <PhoneWideCard name="Dune" art="https://art.test/b.jpg" logo={logo} onPress={vi.fn()} />
      ),
    ],
    ["the opening", (logo: string) => <Opening title="Dune" logo={logo} phase="opening" />],
  ])("leaves the name on %s until it has loaded", (where, draw) => {
    const logo = `https://art.test/${encodeURIComponent(where)}.png`;
    const { container } = render(draw(logo));
    expect(screen.getByText("Dune")).toBeInTheDocument();
    expect(drawn(container, logo)).toBeNull();

    tell(logo, "load");
    expect(screen.queryByText("Dune")).toBeNull();
    expect(drawn(container, logo)).not.toBeNull();
  });

  it("is drawn at once where it was already in", () => {
    const logo = "https://art.test/seen.png";
    const first = render(<WideCard name="Dune" backdrop="https://art.test/b.jpg" logo={logo} />);
    tell(logo, "load");
    first.unmount();

    render(<WideCard name="Dune" backdrop="https://art.test/b.jpg" logo={logo} />);
    expect(screen.queryByText("Dune")).toBeNull();
    expect(asked).toHaveLength(1);
  });

  it("that never comes leaves the name", () => {
    const logo = "https://art.test/gone.png";
    const { container } = render(
      <WideCard name="Dune" backdrop="https://art.test/b.jpg" logo={logo} />,
    );
    tell(logo, "error");
    tell(logo, "error");
    expect(screen.getByText("Dune")).toBeInTheDocument();
    expect(drawn(container, logo)).toBeNull();
  });
});

describe("what a logo turned out to be", () => {
  const filled = (...colour: number[]) =>
    Array.from({ length: 40 }, (_, at) => (at < 30 ? colour : [0, 0, 0, 0])).flat();

  it("is told from its pixels", () => {
    expect(lookOfLogo(filled(255, 255, 255, 255))).toBe("drawn");
    expect(lookOfLogo(filled(20, 0, 40, 255))).toBe("dark");
    expect(lookOfLogo(filled(160, 12, 12, 255))).toBe("drawn");
    expect(lookOfLogo(filled(255, 255, 255, 0))).toBe("blank");
  });

  it("leaves the name where nothing is drawn in it, on the next screen too", () => {
    const logo = "https://art.test/blank.svg";
    const pixels = vi
      .spyOn(HTMLCanvasElement.prototype, "getContext")
      .mockReturnValue({
        drawImage: () => undefined,
        getImageData: () => ({ data: new Uint8ClampedArray(64) }),
      } as unknown as RenderingContext);
    const card = <WideCard name="Dune" backdrop="https://art.test/b.jpg" logo={logo} />;
    const first = render(card);
    tell(logo, "load");
    expect(screen.getByText("Dune")).toBeInTheDocument();
    first.unmount();

    render(card);
    expect(screen.getByText("Dune")).toBeInTheDocument();
    pixels.mockRestore();
  });

  it("gives way to the one in reserve", () => {
    const [own, reserve] = ["https://art.test/lost.png", "https://art.test/reserve.png"];
    const { container } = render(
      <WideCard name="Dune" backdrop="https://art.test/b.jpg" logo={own} logoReserve={reserve} />,
    );
    expect(asked.map(({ src }) => src)).toEqual([own]);
    tell(own, "error");
    tell(own, "error");
    expect(screen.getByText("Dune")).toBeInTheDocument();
    tell(reserve, "load");
    expect(drawn(container, reserve)).not.toBeNull();
  });

  it("is asked for again plainly where its host allows no reading", () => {
    const logo = "https://art.test/plain.png";
    const { container } = render(
      <WideCard name="Dune" backdrop="https://art.test/b.jpg" logo={logo} />,
    );
    tell(logo, "error");
    expect(asked.map(({ src }) => src)).toEqual([logo, logo]);
    tell(logo, "load");
    expect(drawn(container, logo)).not.toHaveAttribute("crossorigin");
    expect(drawn(container, logo)).not.toBeNull();
  });
});
