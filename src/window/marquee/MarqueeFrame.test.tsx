import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionConfig } from "motion/react";
import { useContext, useState } from "react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import { markNavigation, markPointer } from "../../core/inputModality";
import { FADE_FALLBACK } from "../../kit/motion";
import { ScreenCovered } from "../context";
import type { Destination, ShellLevel } from "../navigation";
import { CHROME_CLEARANCE } from "../reveal";
import {
  DESTINATION_FADE_SECONDS,
  FOLLOWING_ROWS_TOP_U,
  HERO_ROWS_SHIFT_U,
  LEVEL_PUSH_PX,
  MARQUEE_RULES,
  POPOVER_RISE_PX,
  ROTATING_ROWS_TOP_U,
  clampRowsScrollTop,
  destinationTransition,
  followingRowsViewportHeight,
  isSettingsLeaf,
  levelPushed,
  levelRises,
  marqueeUnitPx,
  navigationRowsShiftFromPage,
  navigationScrollTopFromPage,
  pageScrollTopFromNavigation,
  rootBack,
  rowOpacity,
  rowFades,
} from "./frame";
import { MarqueeFrame } from "./MarqueeFrame";
import marqueeCss from "./marquee.css?raw";

function declarationsOf(selector: string, css = marqueeCss): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return css.match(new RegExp(`${escaped}\\s*\\{([^}]*)\\}`))?.[1] ?? "";
}

function lengthInPx(value: string | undefined): number {
  const match = /^([\d.]+)(rem|px)$/.exec(value?.trim() ?? "");
  if (!match) {
    return Number.NaN;
  }
  return Number(match[1]) * (match[2] === "rem" ? 16 : 1);
}

function FrameHarness() {
  const [destination, setDestination] = useState<Destination>("home");
  const [levels, setLevels] = useState<ShellLevel[]>([]);

  const choose = (next: Destination) => {
    setDestination(next);
    setLevels([]);
  };

  const back = () => {
    if (levels.length > 0) {
      setLevels((held) => held.slice(0, -1));
      return;
    }
    setDestination("home");
  };

  return (
    <MarqueeFrame
      destination={destination}
      onChooseDestination={choose}
      levels={levels}
      onBack={back}
      screen={
        <section
          data-testid={`content-${destination}`}
          data-region={`screen:${destination}`}
          data-kind="branch"
          data-label={destination}
        >
          <button type="button" data-focusable>
            Content
          </button>
        </section>
      }
    />
  );
}

/** A mouse move as the page hears it; `buttons` is what is held down. */
function moveTo(clientX: number, buttons = 0) {
  act(() => {
    const move = new Event("pointermove", { bubbles: true });
    Object.assign(move, { clientX, buttons, pointerType: "mouse" });
    document.dispatchEvent(move);
  });
}

function rail() {
  return screen.getByRole("navigation", { name: "Destinations" });
}

beforeEach(() => {
  markNavigation();
});

afterEach(() => {
  cleanup();
  markPointer();
});

describe("Marquee frame decisions (ADR-0032)", () => {
  test("cross-fades destinations in 240ms and snaps movement under reduced motion", () => {
    expect(DESTINATION_FADE_SECONDS).toBe(0.24);
    expect(destinationTransition()).toMatchObject({ duration: 0.24 });
    expect(FADE_FALLBACK).toBe(0.14);
  });

  test("tells the base screen when a level covers it", () => {
    function Probe() {
      return <output data-testid="covered">{String(useContext(ScreenCovered))}</output>;
    }
    const frame = (levels: ShellLevel[]) => (
      <MarqueeFrame
        destination="search"
        onChooseDestination={() => {}}
        levels={levels}
        onBack={() => {}}
        screen={<Probe />}
      />
    );
    const view = render(frame([]));
    expect(screen.getByTestId("covered").textContent).toBe("false");

    view.rerender(
      frame([{ id: "title", name: "Title", kind: "overlay", payload: { render: () => <div /> } }]),
    );
    expect(screen.getByTestId("covered").textContent).toBe("true");
  });

  test("distinguishes pushed overlays, popovers, player takeovers and Settings leaves", () => {
    expect(levelPushed("overlay")).toBe(true);
    expect(levelPushed("player")).toBe(false);
    expect(levelPushed("popover")).toBe(false);
    expect(levelRises("popover")).toBe(true);
    expect(levelRises("overlay")).toBe(false);
    expect(LEVEL_PUSH_PX).toBe(24);
    expect(POPOVER_RISE_PX).toBeGreaterThanOrEqual(12);
    expect(POPOVER_RISE_PX).toBeLessThanOrEqual(16);
    expect(isSettingsLeaf({ id: "settings-credentials" })).toBe(true);
    expect(isSettingsLeaf({ id: "title" })).toBe(false);
    expect(isSettingsLeaf(null)).toBe(false);
    expect(MARQUEE_RULES).toMatchObject({
      railExit: "last",
      chromeExit: "hero",
      rowEntry: "first",
    });
  });

  test("fades a Home row out as it rises past its rest, gone at the end of the band", () => {
    expect(rowOpacity(-375, 128)).toBe(1);
    expect(rowOpacity(0, 128)).toBe(1);
    expect(rowOpacity(32, 128)).toBe(0.75);
    expect(rowOpacity(128, 128)).toBe(0);
    expect(rowOpacity(408, 128)).toBe(0);
    // No band, no fade.
    expect(rowOpacity(408, 0)).toBe(1);
  });

  test("the row fade writes only the rows whose opacity changes", () => {
    const rows = [
      { top: 0, said: "0" },
      { top: 408, said: "" },
      { top: 500, said: "0.5" },
      { top: 900, said: "" },
    ];
    // Scrolled to the second row under a 128px band.
    expect(rowFades(280, 128, rows)).toEqual([{ index: 2, opacity: "" }]);
    expect(rowFades(312, 128, rows)).toEqual([
      { index: 1, opacity: "0.75" },
      { index: 2, opacity: "" },
    ]);
  });

  test("clamps Home rows scroll against the settled 600u following viewport height", () => {
    expect(FOLLOWING_ROWS_TOP_U).toBe(480);
    expect(marqueeUnitPx(1920, 1080)).toBe(1);
    expect(marqueeUnitPx(1280, 720)).toBeCloseTo(2 / 3, 5);
    expect(marqueeUnitPx(800, 600)).toBe(0.5);

    // During rotating -> following, port.clientHeight is still 444u while the
    // settled following viewport is 1080 - 480 = 600u.
    const viewportHeight = followingRowsViewportHeight({
      hasHeroStage: true,
      homeHeight: 1080,
      portClientHeight: 444,
      unitPx: 1,
    });
    expect(viewportHeight).toBe(600);
    expect(
      clampRowsScrollTop({
        focusedRowId: "home-row:cinemeta:movie:top",
        rowOffsetTop: 367,
        scrollHeight: 840,
        viewportHeight,
      }),
    ).toBe(240);

    // Without a hero stage (or before layout), falls back to portClientHeight.
    expect(
      followingRowsViewportHeight({
        hasHeroStage: false,
        homeHeight: 1080,
        portClientHeight: 1080,
        unitPx: 1,
      }),
    ).toBe(1080);

    // Returning to rotating hero resets scrollTop to 0.
    expect(
      clampRowsScrollTop({
        focusedRowId: null,
        rowOffsetTop: 367,
        scrollHeight: 840,
        viewportHeight: 600,
      }),
    ).toBe(0);

    // Returning to pointer page layout from navigation preserves row position.
    expect(ROTATING_ROWS_TOP_U).toBe(636);
    expect(HERO_ROWS_SHIFT_U).toBe(156);
    expect(
      pageScrollTopFromNavigation({
        hasHeroStage: true,
        rowsScrollTop: 500,
        rowsShift: 0,
        unitPx: 1,
      }),
    ).toBe(656);
    expect(
      pageScrollTopFromNavigation({
        hasHeroStage: true,
        rowsScrollTop: 0,
        rowsShift: 1,
        unitPx: 1,
      }),
    ).toBe(0);
    expect(
      pageScrollTopFromNavigation({
        hasHeroStage: false,
        rowsScrollTop: 320,
        rowsShift: 0,
        unitPx: 1,
      }),
    ).toBe(320);

    // Entering navigation following mode from page layout subtracts the 156u hero shift.
    expect(
      navigationScrollTopFromPage({
        hasHeroStage: true,
        homeScrollTop: 963,
        following: true,
        unitPx: 1,
      }),
    ).toBe(807);
    expect(
      navigationScrollTopFromPage({
        hasHeroStage: true,
        homeScrollTop: 100,
        following: true,
        unitPx: 1,
      }),
    ).toBe(0);
    expect(
      navigationScrollTopFromPage({
        hasHeroStage: true,
        homeScrollTop: 963,
        following: false,
        unitPx: 1,
      }),
    ).toBe(963);
    expect(
      navigationScrollTopFromPage({
        hasHeroStage: false,
        homeScrollTop: 320,
        following: true,
        unitPx: 1,
      }),
    ).toBe(320);

    // Round-trip between settled following and page layout across viewport scales.
    for (const unitPx of [1, 0.75]) {
      const pageTop = pageScrollTopFromNavigation({
        hasHeroStage: true,
        rowsScrollTop: 807,
        rowsShift: 0,
        unitPx,
      });
      expect(
        navigationScrollTopFromPage({
          hasHeroStage: true,
          homeScrollTop: pageTop,
          following: true,
          unitPx,
        }),
      ).toBeCloseTo(807, 5);
    }

    // Initial rows shift matches the page scroll so frame 0 aligns without jumping.
    expect(
      navigationRowsShiftFromPage({
        hasHeroStage: true,
        homeScrollTop: 963,
        following: true,
        unitPx: 1,
      }),
    ).toBe(0);
    expect(
      navigationRowsShiftFromPage({
        hasHeroStage: true,
        homeScrollTop: 0,
        following: true,
        unitPx: 1,
      }),
    ).toBe(1);
    expect(
      navigationRowsShiftFromPage({
        hasHeroStage: true,
        homeScrollTop: 78,
        following: true,
        unitPx: 1,
      }),
    ).toBeCloseTo(0.5, 5);
  });
});

describe("Marquee frame and collapsible rail", () => {
  test("renders the six destinations in order with Home marked current", () => {
    render(<FrameHarness />);
    const nav = rail();
    const buttons = within(nav).getAllByRole("button");

    expect(buttons.map((button) => button.getAttribute("data-destination"))).toEqual([
      "home",
      "discover",
      "search",
      "library",
      "addons",
      "settings",
    ]);
    expect(within(nav).getByRole("button", { name: "Home" })).toHaveAttribute(
      "aria-current",
      "page",
    );
  });

  test("choosing a destination switches the base, marks it current, and focuses the page", async () => {
    render(<FrameHarness />);
    const discover = within(rail()).getByRole("button", { name: "Discover" });

    fireEvent.click(discover);

    expect(await screen.findByTestId("content-discover")).toBeInTheDocument();
    expect(discover).toHaveAttribute("aria-current", "page");
    expect(within(rail()).getByRole("button", { name: "Home" })).not.toHaveAttribute(
      "aria-current",
    );
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole("button", { name: "Content" })),
    );
  });

  test("pointer focus keeps the rail collapsed; hover and navigation focus expand it", async () => {
    markPointer();
    render(<FrameHarness />);
    const nav = rail();
    const home = within(nav).getByRole("button", { name: "Home" });

    act(() => home.focus());
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "false"));

    // The rail's region is 120px wide shut; the pointer is tracked on the page.
    const region = nav.closest<HTMLElement>("[data-region=rail]")!;
    vi.spyOn(region, "getBoundingClientRect").mockReturnValue({ width: 120 } as DOMRect);

    moveTo(250);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "false"));
    // A drag that started on the content does not open it.
    moveTo(60, 1);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "false"));
    moveTo(60);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "true"));
    moveTo(250);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "true"));
    moveTo(500);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "false"));

    act(() => markNavigation());
    act(() => screen.getByRole("button", { name: "Content" }).focus());
    act(() => home.focus());
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "true"));

    act(() => screen.getByRole("button", { name: "Content" }).focus());
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "false"));
  });

  test("keyboard Tab into the rail expands it in pointer modality without switching to navigation", async () => {
    markPointer();
    render(<FrameHarness />);
    const nav = rail();
    const home = within(nav).getByRole("button", { name: "Home" });
    const content = screen.getByRole("button", { name: "Content" });

    act(() => content.focus());
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "false"));

    fireEvent.keyDown(document, { key: "Tab" });
    act(() => home.focus());
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "true"));

    // A pointer press inside the rail clears keyboard-focus expansion.
    fireEvent.pointerDown(home);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "false"));
  });
});

/** A page of two controls; `ready` false is the page still reading its content. */
function EntryHarness({ ready = true }: { ready?: boolean }) {
  const [destination, setDestination] = useState<Destination>("home");
  return (
    <MarqueeFrame
      destination={destination}
      onChooseDestination={setDestination}
      levels={[]}
      onBack={() => setDestination("home")}
      screen={
        <section
          key={destination}
          data-testid={`page-${destination}`}
          data-region={`page:${destination}`}
          data-kind="row"
        >
          {ready ? (
            <>
              <button type="button" data-focusable>
                {destination} first
              </button>
              <button type="button" data-focusable>
                {destination} second
              </button>
            </>
          ) : (
            <p role="status">Reading</p>
          )}
        </section>
      }
    />
  );
}

/** A on a rail item: focus it, then press it. */
function chooseWithPad(name: string) {
  const item = within(rail()).getByRole("button", { name });
  act(() => item.focus());
  fireEvent.click(item);
  return item;
}

const control = (name: string) => screen.getByRole("button", { name });

describe("choosing a destination goes into its page (#447)", () => {
  test("focus moves to the page's first control and the rail closes", async () => {
    render(<EntryHarness />);
    chooseWithPad("Discover");

    await waitFor(() => expect(document.activeElement).toBe(control("discover first")));
    expect(rail()).toHaveAttribute("data-expanded", "false");
  });

  test("a page visited before is entered at the control it was left on", async () => {
    render(<EntryHarness />);
    chooseWithPad("Discover");
    await waitFor(() => expect(document.activeElement).toBe(control("discover first")));
    act(() => control("discover second").focus());

    chooseWithPad("Library");
    await waitFor(() => expect(document.activeElement).toBe(control("library first")));
    chooseWithPad("Discover");

    await waitFor(() => expect(document.activeElement).toBe(control("discover second")));
  });

  test("choosing the destination already open also goes into the page", async () => {
    render(<EntryHarness />);
    act(() => control("home second").focus());
    chooseWithPad("Home");

    await waitFor(() => expect(document.activeElement).toBe(control("home second")));
    expect(rail()).toHaveAttribute("data-expanded", "false");
  });

  test("a page still loading leaves focus on the chosen item, rail shut, until it arrives", async () => {
    const view = render(<EntryHarness ready={false} />);
    const item = chooseWithPad("Discover");

    await screen.findByTestId("page-discover");
    expect(document.activeElement).toBe(item);
    await waitFor(() => expect(rail()).toHaveAttribute("data-expanded", "false"));

    view.rerender(<EntryHarness />);
    await waitFor(() => expect(document.activeElement).toBe(control("discover first")));
  });

  test("content that arrives after the person moved does not take focus", async () => {
    const view = render(<EntryHarness ready={false} />);
    chooseWithPad("Discover");
    await screen.findByTestId("page-discover");

    fireEvent.keyDown(document, { key: "ArrowDown" });
    const moved = document.activeElement;
    act(() => within(rail()).getByRole("button", { name: "Search" }).focus());
    expect(document.activeElement).not.toBe(moved);
    await waitFor(() => expect(rail()).toHaveAttribute("data-expanded", "true"));
    const held = document.activeElement;

    view.rerender(<EntryHarness />);
    await screen.findByRole("button", { name: "discover first" });
    expect(document.activeElement).toBe(held);
  });

  test("a click closes the rail under a resting pointer until it leaves and returns", async () => {
    markPointer();
    render(<EntryHarness />);
    const nav = rail();
    const region = nav.closest<HTMLElement>("[data-region=rail]")!;
    vi.spyOn(region, "getBoundingClientRect").mockReturnValue({ width: 120 } as DOMRect);

    moveTo(60);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "true"));
    fireEvent.click(within(nav).getByRole("button", { name: "Discover" }));
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "false"));
    await waitFor(() => expect(document.activeElement).toBe(control("discover first")));
    moveTo(70);
    expect(nav).toHaveAttribute("data-expanded", "false");
    moveTo(500);
    moveTo(60);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "true"));
  });

  test("Tab still walks the rail after a choice", async () => {
    markPointer();
    render(<EntryHarness ready={false} />);
    const item = chooseWithPad("Discover");

    fireEvent.keyDown(item, { key: "Tab" });
    const next = within(rail()).getByRole("button", { name: "Search" });
    act(() => next.focus());

    expect(document.activeElement).toBe(next);
    await waitFor(() => expect(rail()).toHaveAttribute("data-expanded", "true"));
  });
});

const item = (name: string) => within(rail()).getByRole("button", { name });

/** Back as the person presses it: on whatever holds focus. */
const press = (key: string, init: KeyboardEventInit = {}) =>
  fireEvent.keyDown(document.activeElement ?? document.body, { key, ...init });

/** A standard-mapping pad `useGamepad` can poll; returns how to hold its B. */
function fakePadB() {
  const buttons = [{ pressed: false }, { pressed: false }];
  Object.defineProperty(navigator, "getGamepads", {
    configurable: true,
    value: () => [{ connected: true, mapping: "standard", buttons, axes: [] }],
  });
  return async (pressed: boolean, ms = 60) => {
    buttons[1]!.pressed = pressed;
    await act(() => new Promise<void>((done) => setTimeout(done, ms)));
  };
}

async function openFromRail(name: string) {
  chooseWithPad(name);
  const first = `${name.toLowerCase()} first`;
  await waitFor(() => expect(document.activeElement).toBe(control(first)));
}

describe("Back at a page's root (#491)", () => {
  afterEach(() => {
    Reflect.deleteProperty(navigator, "getGamepads");
    vi.restoreAllMocks();
  });

  test("decides the step from where the focus is and which page is open", () => {
    const at = (destination: Destination, onRail: boolean, focusShown = true) =>
      rootBack({ destination, onRail, focusShown });
    expect(at("home", false)).toBe("rail");
    expect(at("library", false)).toBe("rail");
    expect(at("library", true)).toBe("home");
    expect(at("home", true)).toBe("stay");
    // A pointer shows no focus to move, so the rail is not a step for it.
    expect(at("library", false, false)).toBe("home");
    expect(at("home", false, false)).toBe("stay");
  });

  test.each(["Escape", "Backspace", "GoBack"])(
    "%s goes to the rail on the open destination, then to Home's content",
    async (key) => {
      render(<EntryHarness />);
      await openFromRail("Library");
      act(() => control("library second").focus());

      press(key);
      expect(document.activeElement).toBe(item("Library"));
      await waitFor(() => expect(rail()).toHaveAttribute("data-expanded", "true"));

      press(key);
      await waitFor(() => expect(document.activeElement).toBe(control("home first")));
      expect(item("Home")).toHaveAttribute("aria-current", "page");
      expect(rail()).toHaveAttribute("data-expanded", "false");
    },
  );

  test("the pad's B takes the same two steps, one a press", async () => {
    const holdB = fakePadB();
    render(<EntryHarness />);
    await openFromRail("Library");

    await holdB(true, 700);
    expect(document.activeElement).toBe(item("Library"));
    await holdB(false);
    await holdB(true);
    await holdB(false);

    await waitFor(() => expect(document.activeElement).toBe(control("home first")));
  });

  test("a held key takes one step", async () => {
    let now = 0;
    vi.spyOn(performance, "now").mockImplementation(() => now);
    render(<EntryHarness />);
    await openFromRail("Library");

    press("Escape");
    now = 2000;
    press("Escape", { repeat: true });

    expect(document.activeElement).toBe(item("Library"));
  });

  test("on Home, Back stops at the rail and does nothing more", async () => {
    const onBack = vi.fn();
    const onChoose = vi.fn();
    render(
      <MarqueeFrame
        destination="home"
        onChooseDestination={onChoose}
        levels={[]}
        onBack={onBack}
        screen={
          <section data-region="page:home" data-kind="row">
            <button type="button" data-focusable>
              only
            </button>
          </section>
        }
      />,
    );
    act(() => control("only").focus());

    press("Escape");
    expect(document.activeElement).toBe(item("Home"));
    press("Escape");

    expect(document.activeElement).toBe(item("Home"));
    expect(onChoose).not.toHaveBeenCalled();
    expect(onBack).not.toHaveBeenCalled();
  });

  test("Right from the rail returns to the control the page was left on", async () => {
    render(<EntryHarness />);
    await openFromRail("Library");
    act(() => control("library second").focus());

    press("Backspace");
    press("ArrowRight");

    expect(document.activeElement).toBe(control("library second"));
  });

  test("a page with nothing to focus counts as on the rail", async () => {
    render(<EntryHarness ready={false} />);
    chooseWithPad("Library");
    await screen.findByTestId("page-library");

    press("Escape");

    await waitFor(() => expect(item("Home")).toHaveAttribute("aria-current", "page"));
  });

  test("the page's own step comes first", async () => {
    let open = true;
    render(
      <MarqueeFrame
        destination="discover"
        onChooseDestination={() => {}}
        levels={[]}
        onBack={() => {}}
        onBaseIntent={(intent) => {
          const taken = intent === "back" && open;
          open = false;
          return taken;
        }}
        screen={
          <section data-region="page:discover" data-kind="row">
            <button type="button" data-focusable>
              filter
            </button>
          </section>
        }
      />,
    );
    act(() => control("filter").focus());

    press("Escape");
    expect(document.activeElement).toBe(control("filter"));
    press("Escape");
    expect(document.activeElement).toBe(item("Discover"));
  });

  test("a Level closes before any of it", () => {
    const onBack = vi.fn();
    render(
      <MarqueeFrame
        destination="library"
        onChooseDestination={() => {}}
        levels={[
          {
            id: "pushed",
            name: "Pushed",
            kind: "overlay",
            payload: {
              render: () => (
                <button type="button" data-focusable>
                  inside
                </button>
              ),
            },
          },
        ]}
        onBack={onBack}
        screen={<p>page</p>}
      />,
    );
    act(() => control("inside").focus());

    press("Escape");

    expect(onBack).toHaveBeenCalledOnce();
    expect(document.activeElement).toBe(control("inside"));
  });

  test("Backspace in a text field stays in it; Escape there goes to the rail", () => {
    render(
      <MarqueeFrame
        destination="search"
        onChooseDestination={() => {}}
        levels={[]}
        onBack={() => {}}
        screen={
          <section data-region="page:search" data-kind="row">
            <input aria-label="query" data-focusable />
          </section>
        }
      />,
    );
    const field = screen.getByRole("textbox", { name: "query" });
    act(() => field.focus());

    expect(press("Backspace")).toBe(true);
    expect(document.activeElement).toBe(field);

    press("Escape");
    expect(document.activeElement).toBe(item("Search"));
  });

  test("Escape after a mouse click goes straight to Home: there is no focus to move", async () => {
    render(<EntryHarness />);
    await openFromRail("Library");
    markPointer();

    press("Escape");

    await waitFor(() => expect(item("Home")).toHaveAttribute("aria-current", "page"));
    await waitFor(() => expect(document.activeElement).toBe(control("home first")));
  });
});

function PushHarness() {
  const [levels, setLevels] = useState<ShellLevel[]>([]);
  return (
    <MarqueeFrame
      destination="home"
      onChooseDestination={() => {}}
      levels={levels}
      onBack={() => setLevels([])}
      screen={
        <button
          type="button"
          data-focusable
          onClick={() =>
            setLevels([
              {
                id: "pushed",
                name: "Pushed",
                kind: "overlay",
                payload: { render: () => <p>Inside</p> },
              },
            ])
          }
        >
          Open
        </button>
      }
    />
  );
}

function PlayerHarness() {
  const [levels, setLevels] = useState<ShellLevel[]>([]);
  return (
    <MarqueeFrame
      destination="home"
      onChooseDestination={() => {}}
      levels={levels}
      onBack={() => setLevels([])}
      screen={
        <button
          type="button"
          data-focusable
          onClick={() =>
            setLevels([
              {
                id: "selection",
                name: "Selection",
                kind: "overlay",
                payload: { render: () => <p>Selection</p> },
              },
              {
                id: "player",
                name: "Playing",
                kind: "player",
                payload: { render: () => <p>Player</p> },
              },
            ])
          }
        >
          Open
        </button>
      }
    />
  );
}

describe("Marquee levels and player takeover", () => {
  test("a pointer over the rail's strip opens nothing while a level is up", async () => {
    markPointer();
    render(<PushHarness />);
    const nav = rail();
    const region = nav.closest<HTMLElement>("[data-region=rail]")!;
    vi.spyOn(region, "getBoundingClientRect").mockReturnValue({ width: 120 } as DOMRect);

    moveTo(60);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "true"));
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    await screen.findByText("Inside");
    moveTo(61);
    await waitFor(() => expect(nav).toHaveAttribute("data-expanded", "false"));
  });

  test("under reduced motion a pushed level arrives with a fade and no horizontal shift", async () => {
    render(
      <MotionConfig reducedMotion="always">
        <PushHarness />
      </MotionConfig>,
    );

    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    const inside = await screen.findByText("Inside");
    const level = inside.closest("[data-level-id]");
    if (!(level instanceof HTMLElement)) {
      throw new Error("the pushed level did not mount");
    }

    await waitFor(() => expect(level.style.opacity).toBe("1"));
    expect(level.style.transform).not.toContain("translateX");
  });

  test("the level under the player stays mounted for Back and paints nothing", async () => {
    render(<PlayerHarness />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));

    const selection = await screen.findByText("Selection");
    const level = selection.closest("[data-level-id]");
    if (!(level instanceof HTMLElement)) {
      throw new Error("the browsing level did not mount");
    }

    await waitFor(() => expect(level.style.opacity).toBe("0"));
    expect(level).toHaveAttribute("data-under-player", "true");
    expect(level).toHaveAttribute("aria-hidden", "true");
  });
});

describe("Marquee WindowChrome band lock (ADR-0032)", () => {
  test("keeps the 56px band and 4rem clearance that the D-pad geometry measures", () => {
    const root =
      marqueeCss.match(/\.mq-frame\s*\{[^}]*--window-chrome-height[^}]*\}/)?.[0] ?? "";
    const strip = declarationsOf(".mq-frame .shell-window-chrome");

    expect(strip).toMatch(/top:\s*0/);
    expect(strip).toMatch(/left:\s*0/);
    expect(strip).toMatch(/right:\s*0/);
    expect(strip).toMatch(/height:\s*var\(--window-chrome-height\)/);
    expect(strip).toMatch(/padding:\s*0\.5rem/);
    expect(root).toMatch(/--window-chrome-height:\s*56px/);
    expect(lengthInPx(root.match(/--window-chrome-height:\s*([^;]+)/)?.[1])).toBe(56);
    expect(root).toMatch(/--window-chrome-clearance:\s*4rem/);
    expect(lengthInPx(root.match(/--window-chrome-clearance:\s*([^;]+)/)?.[1])).toBe(
      CHROME_CLEARANCE,
    );
  });

  test("leaves the pointer through the strip to its button", () => {
    const strip = declarationsOf(".mq-frame .shell-window-chrome");
    const button = declarationsOf(".mq-frame .shell-window-chrome-button");

    expect(strip).toMatch(/pointer-events:\s*none/);
    expect(button).toMatch(/pointer-events:\s*auto/);
  });
});
