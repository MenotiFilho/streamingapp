import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Opening } from "./Opening";
import { PhoneWideCard } from "./phone/PhoneWideCard";
import { Poster } from "./Poster";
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
  it("is fetched with the poster of its card, once", () => {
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
    expect(screen.getByText("Dune")).toBeInTheDocument();
    expect(drawn(container, logo)).toBeNull();
  });
});
