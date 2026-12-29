import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { useRef, useState, type ReactNode } from "react";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, test, vi } from "vitest";

import type { ActionError } from "../../core/errors";
import { HomeStore } from "../../core/homeStore";
import { markNavigation, markPointer } from "../../core/inputModality";
import type { Intent } from "../../core/input";
import { THREE_CHOSEN_NOTE } from "../../core/languageList";
import { WINDOW_SETTINGS_CATEGORIES } from "../../core/dataFile";
import type { Action, AddonManifest, DeviceSummary, Response, Snapshot } from "../../core/wire";
import { ShellContext, type ActionOutcome, type NewShellLevel, type ShellContextValue } from "../context";
import { readLevel } from "../layout";
import type { ShellLevel } from "../navigation";
import { quietSession } from "../session.testing";
import { MarqueeFrame } from "./MarqueeFrame";
import { MarqueeSettings, marqueeCredentialsLevel } from "./MarqueeSettings";

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});

beforeEach(() => {
  markNavigation();
});

afterEach(() => {
  cleanup();
  markPointer();
  vi.restoreAllMocks();
});

const CINEMETA: AddonManifest = {
  id: "cinemeta",
  name: "Cinemeta",
  version: "3.0.14",
  resources: [{ name: "catalog", types: ["movie"], idPrefixes: null }],
  types: ["movie"],
  catalogs: [
    { type: "movie", id: "top", name: "Popular", extra: [] },
  ],
  idPrefixes: ["tt"],
  behaviorHints: { configurable: false, configurationRequired: false },
  enabled: true,
};

const LIVING_ROOM: DeviceSummary = {
  id: "device-living-room",
  name: "Living-room phone",
  pairedAt: Date.UTC(2026, 10, 12, 12, 0),
  lastConnectedAt: null,
};

const TABLET: DeviceSummary = {
  id: "device-tablet",
  name: "Tablet",
  pairedAt: Date.UTC(2026, 9, 3, 12, 0),
  lastConnectedAt: Date.UTC(2026, 9, 5, 12, 0),
};

const BASE_SNAPSHOT: Snapshot = {
  revision: 1,
  profiles: [],
  openProfile: null,
  signInAgainToSwitch: false,
  playback: {
    state: "idle",
    autoplay: null,
    picture: "in_window",
    failure: null,
    nowPlaying: null,
    episode: null,
    position: null,
    duration: null,
    buffered: null,
    tracks: [],
    chapters: [],
    chapter: null,
    speed: null,
    volume: null,
    muted: null,
    subtitleDelay: null,
    stalled: false,
    torrent: null,
    crop: null,
    aspect: null,
    resolution: null,
    statistics: null,
  },
  preferences: {
    subtitleLanguages: ["en"],
    audioLanguages: [],
    subtitleColor: "#FFFFFF",
    subtitleScale: 1,
    streamBuffer: { seconds: 300, megabytes: 512 },
    torrentCache: { megabytes: 2000 },
    upNextPlayback: "direct",
    autoplay: true,
    armEnabled: true,
    showAddonText: false,
    showCast: true,
    showMoreLikeThis: true,
  },
  addons: [CINEMETA],
  featuredCatalog: { addon: "cinemeta", catalog: { type: "movie", id: "top" } },
  metadataSource: { chosen: null, inEffect: null, choices: [] },
  addonSync: {
    on: false,
    choiceOwed: false,
    running: false,
    failure: null,
    lastSynced: null,
    notices: [],
  },
  protection: { backend: "keyring", tmdbHeld: true, stremioHeld: false },
  continueWatching: [],
  watchProgress: [],
  devices: [LIVING_ROOM, TABLET],
  pairingCode: "K7QX4M",
  address: "http://192.168.0.12:7878",
};

function ok(response: Response | null = null): ActionOutcome {
  return { response, error: null };
}

function refusal(error: ActionError): ActionOutcome {
  return { response: null, error };
}

function harness(snapshot: Snapshot | null = BASE_SNAPSHOT) {
  const pushed: NewShellLevel[] = [];
  const ask = vi.fn(async (_action: Action): Promise<ActionOutcome> => ok());
  const pop = vi.fn();

  const value: ShellContextValue = {
    session: quietSession(),
    snapshot,
    error: null,
    destination: "settings",
    chosenDestination: true,
    popover: null,
    pending: new Set<string>(),
    choose: vi.fn(),
    push: vi.fn((level: NewShellLevel) => {
      pushed.push(level);
      return level.id ?? `level-${pushed.length}`;
    }),
    remove: vi.fn(),
    levelExists: vi.fn(() => true),
    pop,
    back: vi.fn(),
    ask,
    take: vi.fn(async (_action: Action) => null),
    hint: vi.fn(),
    home: new HomeStore(ask),
    setIntentHandler: vi.fn(),
    setBaseIntentHandler: vi.fn(() => () => {}),
  };

  return { value, pushed, ask, pop };
}

function withShell(value: ShellContextValue, children: ReactNode) {
  return <ShellContext.Provider value={value}>{children}</ShellContext.Provider>;
}

function actions(ask: ReturnType<typeof harness>["ask"]): Action[] {
  return ask.mock.calls.map(([action]) => action);
}

/** Integrated frame harness so level push/pop, Back, and focus restore run end-to-end. */
function SettingsFrameHarness({
  snapshot = BASE_SNAPSHOT,
  ask: customAsk,
}: {
  snapshot?: Snapshot | null;
  ask?: (action: Action) => Promise<ActionOutcome>;
}) {
  const [levels, setLevels] = useState<ShellLevel[]>([]);
  const [destination, setDestination] = useState<"settings" | "home">("settings");
  const ask = customAsk ?? vi.fn(async () => ok());

  const baseIntent = useRef<((intent: Intent) => boolean) | null>(null);
  const push = (level: NewShellLevel) => {
    const id = level.id ?? `level-${levels.length + 1}`;
    const full: ShellLevel = { ...level, id };
    setLevels((held) => [...held.filter((item) => item.id !== id), full]);
    return id;
  };
  const pop = () => setLevels((held) => held.slice(0, -1));
  const back = () => {
    if (levels.length > 0) {
      pop();
    } else if (!baseIntent.current?.("back")) {
      setDestination("home");
    }
  };

  const value: ShellContextValue = {
    session: quietSession(),
    snapshot,
    error: null,
    destination,
    chosenDestination: true,
    popover: null,
    pending: new Set<string>(),
    choose: (next) => {
      setDestination(next === "home" ? "home" : "settings");
      setLevels([]);
    },
    push,
    remove: (id) => setLevels((held) => held.filter((item) => item.id !== id)),
    levelExists: (id) => levels.some((item) => item.id === id),
    pop,
    back,
    ask,
    take: vi.fn(async () => null),
    hint: vi.fn(),
    home: new HomeStore(ask),
    setIntentHandler: vi.fn(),
    setBaseIntentHandler: (handler) => {
      baseIntent.current = handler;
      return () => {
        if (baseIntent.current === handler) {
          baseIntent.current = null;
        }
      };
    },
  };

  return (
    <ShellContext.Provider value={value}>
      <MarqueeFrame
        destination={destination}
        onChooseDestination={(next) => {
          setDestination(next === "home" ? "home" : "settings");
          setLevels([]);
        }}
        levels={levels}
        onBack={back}
        onBaseIntent={(intent) => baseIntent.current?.(intent) ?? false}
        screen={
          destination === "settings" ? (
            <MarqueeSettings />
          ) : (
            <div data-testid="home-base">Home</div>
          )
        }
      />
    </ShellContext.Provider>
  );
}

describe("Marquee Settings categories, sub-level stack, and Back behaviour (ADR-0032)", () => {
  test("lists the five categories and switches between them", () => {
    const { value } = harness();
    render(withShell(value, <MarqueeSettings />));

    const nav = screen.getByTestId("settings-categories");
    for (const cat of WINDOW_SETTINGS_CATEGORIES) {
      expect(within(nav).getByRole("button", { name: cat.title })).toBeInTheDocument();
    }
    expect(screen.getByTestId("settings-pane-preferences")).toBeInTheDocument();

    fireEvent.click(within(nav).getByRole("button", { name: "Credentials" }));
    expect(screen.getByTestId("settings-pane-credentials")).toBeInTheDocument();

    fireEvent.click(within(nav).getByRole("button", { name: "Remote devices" }));
    expect(screen.getByTestId("settings-pane-remote-devices")).toBeInTheDocument();

    fireEvent.click(within(nav).getByRole("button", { name: "About/Credits" }));
    expect(screen.getByTestId("settings-pane-about")).toBeInTheDocument();
  });

  test("inline Autoplay switch in Preferences dispatches set_autoplay", async () => {
    const { value, ask } = harness();
    render(withShell(value, <MarqueeSettings />));

    const toggle = screen.getByRole("switch", { name: "Autoplay the next episode" });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    fireEvent.click(toggle);

    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_autoplay", autoplay: false }),
    );
  });

  test("a TV that offers two modes changes its mode from here", async () => {
    const { value, ask, pushed } = harness({
      ...BASE_SNAPSHOT,
      mode: { offered: ["full", "receiver"], chosen: "full" },
    });
    render(withShell(value, <MarqueeSettings />));

    fireEvent.click(screen.getByRole("button", { name: /^Mode/ }));
    render(withShell(value, pushed.at(-1)!.payload.render()));
    fireEvent.click(await screen.findByRole("button", { name: "Receiver mode" }));

    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_mode", mode: "receiver" }),
    );
  });

  test("inline ARM switch in Preferences dispatches set_arm_enabled", async () => {
    const { value, ask } = harness();
    render(withShell(value, <MarqueeSettings />));

    const toggle = screen.getByRole("switch", { name: "Link anime through ARM" });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    fireEvent.click(toggle);

    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_arm_enabled", enabled: false }),
    );
  });

  test.each([
    ["Cast", "set_show_cast"],
    ["More like this", "set_show_more_like_this"],
  ])("the %s switch is on, a stop for the D-pad, and turns off through the Host", async (name, type) => {
    const { value, ask } = harness();
    render(withShell(value, <MarqueeSettings />));

    const toggle = screen.getByRole("switch", { name });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    expect(toggle).toHaveAttribute("data-focusable");
    fireEvent.click(toggle);

    await waitFor(() => expect(actions(ask)).toContainEqual({ type, show: false }));
  });

  test("the Addon's own text switch is off and turns on through the Host", async () => {
    const { value, ask } = harness();
    render(withShell(value, <MarqueeSettings />));

    const toggle = screen.getByRole("switch", { name: "Show the Addon's own text" });
    expect(toggle).toHaveAttribute("aria-checked", "false");
    fireEvent.click(toggle);

    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_show_addon_text", show: true }),
    );
  });

  test("opening a Preferences sub-level pushes onto the stack and Back pops to Preferences keeping focus on the opener", async () => {
    render(<SettingsFrameHarness />);

    const opener = screen.getByRole("button", { name: /Subtitle appearance/ });
    act(() => opener.focus());
    fireEvent.click(opener);

    expect(await screen.findByTestId("settings-sublevel-subtitle-appearance")).toBeInTheDocument();

    // Pressing Escape pops the sub-level back to Preferences (does not jump to Home).
    fireEvent.keyDown(document, { key: "Escape" });

    await waitFor(() =>
      expect(screen.queryByTestId("settings-sublevel-subtitle-appearance")).not.toBeInTheDocument(),
    );
    expect(screen.getByTestId("settings-pane-preferences")).toBeInTheDocument();
    expect(document.activeElement).toBe(opener);

    // Opening another sub-level and clicking the Back IconButton also pops back.
    const bufferOpener = screen.getByRole("button", { name: /Stream buffer/ });
    fireEvent.click(bufferOpener);
    expect(await screen.findByTestId("settings-sublevel-stream-buffer")).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("settings-stream-buffer-back"));
    await waitFor(() =>
      expect(screen.queryByTestId("settings-sublevel-stream-buffer")).not.toBeInTheDocument(),
    );
    expect(screen.getByTestId("settings-pane-preferences")).toBeInTheDocument();
  });

  test("standalone Credentials level ignores non-Credentials category choices", () => {
    const { value, pop } = harness();
    render(withShell(value, marqueeCredentialsLevel().payload.render()));

    expect(screen.getByTestId("settings-pane-credentials")).toBeInTheDocument();

    const nav = screen.getByTestId("settings-categories");
    fireEvent.click(within(nav).getByRole("button", { name: "Preferences" }));
    fireEvent.click(within(nav).getByRole("button", { name: "Remote devices" }));
    fireEvent.click(within(nav).getByRole("button", { name: "About/Credits" }));

    expect(value.choose).not.toHaveBeenCalled();
    expect(pop).not.toHaveBeenCalled();
    expect(screen.getByTestId("settings-pane-credentials")).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("settings-credentials-back"));
    expect(pop).toHaveBeenCalledOnce();
  });
});

/**
 * The window as drawn: the rail on the left, the categories beside it, the pane
 * on their right. jsdom lays nothing out, and focus moves by geometry.
 */
function layOutSettings() {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (
    this: Element,
  ) {
    const column = this.closest('[data-region="rail"]')
      ? { x: 32, list: '[data-region="rail"]' }
      : this.closest('[data-region="settings-categories"]')
        ? { x: 200, list: '[data-region="settings-categories"]' }
        : { x: 600, list: '[data-region="settings-pane"]' };
    const siblings = Array.from(
      this.closest(column.list)?.querySelectorAll("[data-focusable]") ?? [],
    );
    const row = Math.max(0, siblings.indexOf(this));
    return { left: column.x, top: 200 + row * 80, width: 60, height: 60 } as DOMRect;
  });
}

/** The category of the Settings on top: a level leaving still draws its own. */
const category = (name: string) =>
  within(
    screen.getAllByTestId("settings-categories").find((nav) => !nav.closest("[inert]"))!,
  ).getByRole("button", { name });
const railSettings = () =>
  within(screen.getByRole("navigation", { name: "Destinations" })).getByRole("button", {
    name: "Settings",
  });
const press = (key: string) => fireEvent.keyDown(document.activeElement ?? document.body, { key });

describe("Signing in by code with a D-pad (#548)", () => {
  beforeEach(layOutSettings);

  const codeAsk = vi.fn(async (action: Action): Promise<ActionOutcome> =>
    ok(
      action.type === "start_stremio_code"
        ? {
            snapshots: [],
            answer: {
              stremio_code: { code: "AB12", link: "https://example.org/c", waitSeconds: 300 },
            },
          }
        : null,
    ),
  );
  const button = (name: string) => screen.getByRole("button", { name });

  async function openCredentials() {
    codeAsk.mockClear();
    render(<SettingsFrameHarness ask={codeAsk} />);
    fireEvent.click(category("Credentials"));
    await screen.findByRole("button", { name: "Sign in with a code" });
  }

  test("focus stays on the one button, and Back closes the code before anything else", async () => {
    await openCredentials();
    const start = button("Sign in with a code");
    act(() => start.focus());

    await act(async () => {
      fireEvent.click(start);
    });

    expect(document.activeElement).toBe(button("Cancel"));
    await screen.findByRole("img", { name: "Stremio code A B 1 2" });

    press("Escape");

    expect(codeAsk.mock.calls.map(([action]) => action.type)).toEqual([
      "start_stremio_code",
      "cancel_stremio_code",
    ]);
    expect(document.activeElement).toBe(button("Sign in with a code"));
    expect(screen.queryByTestId("home-base")).not.toBeInTheDocument();

    press("Escape");
    expect(document.activeElement).toBe(category("Credentials"));
  });

  test("the password form takes focus, and Back closes it onto the code", async () => {
    await openCredentials();
    act(() => button("Use email and password").focus());

    await act(async () => {
      fireEvent.click(button("Use email and password"));
    });
    expect(document.activeElement).toBe(screen.getByLabelText("Stremio email"));

    press("Escape");

    expect(screen.queryByLabelText("Stremio email")).not.toBeInTheDocument();
    expect(document.activeElement).toBe(button("Sign in with a code"));
  });

  const HELD: Snapshot = {
    ...BASE_SNAPSHOT,
    protection: { ...BASE_SNAPSHOT.protection, stremioHeld: true },
  };

  async function openThenApprove(act_: () => Promise<void> | void) {
    codeAsk.mockClear();
    const view = render(<SettingsFrameHarness ask={codeAsk} />);
    fireEvent.click(category("Credentials"));
    await screen.findByRole("button", { name: "Sign in with a code" });
    await act_();
    view.rerender(<SettingsFrameHarness ask={codeAsk} snapshot={HELD} />);
    await screen.findByTestId("stremio-signed-in");
    await act(async () => {});
  }

  test("an approved code leaves focus on the Credentials section, not on Sign out", async () => {
    await openThenApprove(async () => {
      act(() => button("Sign in with a code").focus());
      await act(async () => {
        fireEvent.click(button("Sign in with a code"));
      });
    });

    expect(document.activeElement).toBe(category("Credentials"));
  });

  test("so does the password form going away, though its button had dropped focus", async () => {
    await openThenApprove(async () => {
      await act(async () => {
        fireEvent.click(button("Use email and password"));
      });
      // A browser drops focus from the Sign in button it disables while it asks.
      act(() => (document.activeElement as HTMLElement).blur());
    });

    expect(document.activeElement).toBe(category("Credentials"));
  });

  test("focus that was elsewhere is left alone", async () => {
    const key = () => screen.getByLabelText("TMDB API key or read-access token");
    await openThenApprove(() => {
      act(() => button("Sign in with a code").focus());
      act(() => key().focus());
    });

    expect(document.activeElement).toBe(key());
  });

  test("leaving the section cancels the code", async () => {
    await openCredentials();
    await act(async () => {
      fireEvent.click(button("Sign in with a code"));
    });

    fireEvent.click(category("About/Credits"));

    expect(codeAsk).toHaveBeenLastCalledWith({ type: "cancel_stremio_code" });
  });
});

describe("Settings focus and Back (#448)", () => {
  beforeEach(layOutSettings);

  test("entering from the rail focuses the section that is shown", () => {
    render(<SettingsFrameHarness />);
    act(() => railSettings().focus());

    press("ArrowRight");

    expect(document.activeElement).toBe(category("Preferences"));
  });

  test("Left from the pane focuses the section that is shown", () => {
    render(<SettingsFrameHarness />);
    act(() => screen.getByRole("switch", { name: "Autoplay the next episode" }).focus());

    press("ArrowLeft");

    expect(document.activeElement).toBe(category("Preferences"));
  });

  test("Back goes from the list to its section, to the rail, then out of Settings", async () => {
    render(<SettingsFrameHarness />);
    act(() => screen.getByRole("button", { name: /Stream buffer/ }).focus());

    press("Escape");

    expect(document.activeElement).toBe(category("Preferences"));
    expect(screen.queryByTestId("home-base")).not.toBeInTheDocument();

    press("Escape");
    expect(document.activeElement).toBe(railSettings());

    press("Escape");

    expect(await screen.findByTestId("home-base")).toBeInTheDocument();
  });

  test("a pointer user's Back leaves at once: there is no focus to move", async () => {
    render(<SettingsFrameHarness />);
    markPointer();
    act(() => screen.getByRole("button", { name: /Stream buffer/ }).focus());

    press("Escape");

    expect(await screen.findByTestId("home-base")).toBeInTheDocument();
  });

  test("Back from a sub-level passes through the list and the section", async () => {
    render(<SettingsFrameHarness />);
    const opener = screen.getByRole("button", { name: /Stream buffer/ });
    act(() => opener.focus());
    fireEvent.click(opener);
    await screen.findByTestId("settings-sublevel-stream-buffer");

    press("Escape");
    await waitFor(() => expect(document.activeElement).toBe(opener));
    press("Escape");
    expect(document.activeElement).toBe(category("Preferences"));
    press("Escape");
    expect(document.activeElement).toBe(railSettings());
    press("Escape");

    expect(await screen.findByTestId("home-base")).toBeInTheDocument();
  });

  test("a section chosen from a sub-level is the one focused", async () => {
    render(<SettingsFrameHarness />);
    const opener = screen.getByRole("button", { name: /Stream buffer/ });
    act(() => opener.focus());
    fireEvent.click(opener);
    await screen.findByTestId("settings-sublevel-stream-buffer");

    const about = category("About/Credits");
    act(() => about.focus());
    fireEvent.click(about);

    await screen.findByTestId("settings-pane-about");
    await waitFor(() => expect(document.activeElement).toBe(category("About/Credits")));
  });
});

describe("Marquee Preferences sub-levels (23 – 26)", () => {
  test("Subtitle and Audio languages support Following the file, adding, reordering, and removing", async () => {
    const { value, pushed, ask } = harness();
    render(withShell(value, <MarqueeSettings />));

    // Audio languages starts empty ("Follow the file").
    fireEvent.click(screen.getByRole("button", { name: /Audio languages/ }));
    const audioView = render(withShell(value, pushed.at(-1)!.payload.render()));
    expect(screen.getByTestId("language-follow-audio")).toHaveTextContent("Follow the file");
    fireEvent.click(screen.getByRole("button", { name: "English" }));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({
        type: "set_audio_languages",
        languages: ["en"],
      }),
    );
    audioView.unmount();

    // Subtitle languages has ["en"]; adding pt-BR then moving it up sends the whole ordered list.
    fireEvent.click(screen.getByRole("button", { name: /Subtitle languages/ }));
    const subView = render(withShell(value, pushed.at(-1)!.payload.render()));
    fireEvent.click(screen.getByRole("button", { name: "Português (Brasil)" }));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({
        type: "set_subtitle_languages",
        languages: ["en", "pt-BR"],
      }),
    );
    const ptRow = screen.getByRole("group", { name: "Português (Brasil)" });
    fireEvent.click(within(ptRow).getByRole("button", { name: "Move up" }));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({
        type: "set_subtitle_languages",
        languages: ["pt-BR", "en"],
      }),
    );
    subView.unmount();
  });

  test("Subtitle appearance steps 5% across 25%–300% using scaleAtBound and dispatches colour", async () => {
    const { value, pushed, ask } = harness();
    render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: /Subtitle appearance/ }));
    const subView = render(withShell(value, pushed.at(-1)!.payload.render()));

    fireEvent.click(screen.getByTestId("subtitle-color-yellow"));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_subtitle_color", color: "#FFFF00" }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Larger" }));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_subtitle_scale", scale: 1.05 }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Smaller" }));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_subtitle_scale", scale: 0.95 }),
    );

    const slider = within(subView.container).getByRole("slider", { name: "Subtitle size" });
    fireEvent.keyDown(slider, { key: "ArrowRight" });
    await waitFor(() =>
      expect(actions(ask).filter((a) => a.type === "set_subtitle_scale")).toHaveLength(3),
    );
    vi.spyOn(slider, "getBoundingClientRect").mockReturnValue({
      left: 0,
      width: 200,
      right: 200,
      top: 0,
      bottom: 32,
      height: 32,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });
    fireEvent.pointerDown(slider, { clientX: 50, button: 0, pointerId: 1 });
    fireEvent.pointerMove(slider, { clientX: 200, pointerId: 1 });
    expect(actions(ask).filter((a) => a.type === "set_subtitle_scale")).toHaveLength(3);
    fireEvent.pointerUp(slider, { clientX: 200, pointerId: 1 });
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_subtitle_scale", scale: 3 }),
    );
    expect(actions(ask).filter((a) => a.type === "set_subtitle_scale")).toHaveLength(4);
    subView.unmount();

    // Bounds check at 25% and 300%.
    const minHarness = harness({
      ...BASE_SNAPSHOT,
      preferences: { ...BASE_SNAPSHOT.preferences, subtitleScale: 0.25 },
    });
    const minRender = render(withShell(minHarness.value, <MarqueeSettings />));
    fireEvent.click(within(minRender.container).getByRole("button", { name: /Subtitle appearance/ }));
    const minSub = render(withShell(minHarness.value, minHarness.pushed.at(-1)!.payload.render()));
    expect(within(minSub.container).getByRole("button", { name: "Smaller" })).toBeDisabled();
    expect(within(minSub.container).getByRole("button", { name: "Larger" })).toBeEnabled();
    minSub.unmount();
    minRender.unmount();

    const maxHarness = harness({
      ...BASE_SNAPSHOT,
      preferences: { ...BASE_SNAPSHOT.preferences, subtitleScale: 3 },
    });
    const maxRender = render(withShell(maxHarness.value, <MarqueeSettings />));
    fireEvent.click(within(maxRender.container).getByRole("button", { name: /Subtitle appearance/ }));
    const maxSub = render(withShell(maxHarness.value, maxHarness.pushed.at(-1)!.payload.render()));
    expect(within(maxSub.container).getByRole("button", { name: "Larger" })).toBeDisabled();
    expect(within(maxSub.container).getByRole("button", { name: "Smaller" })).toBeEnabled();
  });

  test("Stream buffer & torrent cache chips send the buffer pair and the torrent cache alone", async () => {
    const { value, pushed, ask } = harness();
    render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: /Stream buffer/ }));
    render(withShell(value, pushed.at(-1)!.payload.render()));

    fireEvent.click(screen.getByTestId("buffer-seconds-600"));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({
        type: "set_stream_buffer",
        seconds: 600,
        megabytes: 512,
      }),
    );

    fireEvent.click(screen.getByTestId("buffer-megabytes-1024"));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual(expect.objectContaining({ megabytes: 1024 })),
    );

    fireEvent.click(screen.getByTestId("torrent-cache-8000"));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_torrent_cache", megabytes: 8000 }),
    );
  });

  test("Up next & featured catalog updates Autoplay, Up next playback, and Featured catalog", async () => {
    const { value, pushed, ask } = harness();
    render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: /Featured catalog/ }));
    const subView = render(withShell(value, pushed.at(-1)!.payload.render()));

    fireEvent.click(screen.getByTestId("up-next-picker"));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({
        type: "set_up_next_playback",
        playback: "picker",
      }),
    );

    fireEvent.click(screen.getByTestId("featured-none"));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "clear_featured_catalog" }),
    );

    fireEvent.click(screen.getByTestId("featured-cinemeta/movie/top"));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({
        type: "set_featured_catalog",
        addon: "cinemeta",
        catalog: { type: "movie", id: "top" },
      }),
    );
    subView.unmount();
  });

  test("Metadata source sends the Addon chosen, and null for TMDB", async () => {
    const { value, pushed, ask } = harness({
      ...BASE_SNAPSHOT,
      metadataSource: { chosen: null, inEffect: null, choices: ["cinemeta"] },
    });
    render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: /Metadata source/ }));
    const subView = render(withShell(value, pushed.at(-1)!.payload.render()));

    fireEvent.click(screen.getByTestId("metadata-source-cinemeta"));
    fireEvent.click(screen.getByTestId("metadata-source-tmdb"));
    await waitFor(() =>
      expect(actions(ask)).toEqual([
        { type: "set_metadata_source", addon: "cinemeta" },
        { type: "set_metadata_source", addon: null },
      ]),
    );
    subView.unmount();
  });

  test("every Preferences sub-level keeps distinct data-region ids for spatial focus", () => {
    const { value, pushed } = harness();
    render(withShell(value, <MarqueeSettings />));

    for (const name of [
      /Subtitle languages/,
      /Audio languages/,
      /Subtitle appearance/,
      /Stream buffer/,
      /Featured catalog/,
      /Metadata source/,
    ]) {
      fireEvent.click(screen.getByRole("button", { name }));
      const subView = render(withShell(value, pushed.at(-1)!.payload.render()));
      const regionIds = Array.from(
        subView.container.querySelectorAll("[data-region]"),
        (el) => el.getAttribute("data-region"),
      );
      expect(new Set(regionIds).size).toBe(regionIds.length);
      expect(() => readLevel(subView.container, {})).not.toThrow();
      subView.unmount();
    }
  });
});

describe("Marquee Preferences refusals and held values", () => {
  /** Draw one Preferences sub-level over the register that pushed it. */
  function openSubLevel(name: RegExp, snapshot: Snapshot = BASE_SNAPSHOT) {
    const run = harness(snapshot);
    const register = render(withShell(run.value, <MarqueeSettings />));
    fireEvent.click(within(register.container).getByRole("button", { name }));
    const level = render(withShell(run.value, run.pushed.at(-1)!.payload.render()));
    return { ...run, level, page: within(level.container) };
  }

  const withPreferences = (preferences: Partial<Snapshot["preferences"]>): Snapshot => ({
    ...BASE_SNAPSHOT,
    preferences: { ...BASE_SNAPSHOT.preferences, ...preferences },
  });

  test("a colour outside the presets is one Other chip, still selected", () => {
    const { page } = openSubLevel(
      /Subtitle appearance/,
      withPreferences({ subtitleColor: "#123456" }),
    );

    expect(page.getByTestId("subtitle-color-other")).toHaveAttribute("aria-pressed", "true");
  });

  test("a refused subtitle colour is explained beside the appearance choices", async () => {
    const { page, ask } = openSubLevel(/Subtitle appearance/);
    ask.mockImplementationOnce(async () =>
      refusal({ kind: "invalid_subtitle_color", color: "#00FFFF" }),
    );

    fireEvent.click(page.getByTestId("subtitle-color-cyan"));

    expect(await page.findByTestId("subtitle-appearance-error")).toHaveTextContent(
      '"#00FFFF" is not a subtitle colour',
    );
  });

  test("the Featured catalog says when no Addon offers one", () => {
    const { page } = openSubLevel(/Featured catalog/, {
      ...BASE_SNAPSHOT,
      addons: [],
      featuredCatalog: null,
    });

    expect(page.getByTestId("featured-empty")).toBeInTheDocument();
    expect(page.getByTestId("featured-none")).toHaveAttribute("aria-pressed", "true");
  });

  test("an empty list follows the file, saying what that means for each list", () => {
    const empty = withPreferences({ subtitleLanguages: [], audioLanguages: [] });
    const subtitles = openSubLevel(/Subtitle languages/, empty);
    expect(subtitles.page.getByTestId("language-follow-subtitle")).toHaveTextContent(
      "The subtitle the file marks as default, if it has one.",
    );
    cleanup();

    const audio = openSubLevel(/Audio languages/, empty);
    expect(audio.page.getByTestId("language-follow-audio")).toHaveTextContent(
      "The soundtrack the file marks as default.",
    );
    cleanup();

    const held = openSubLevel(/Subtitle languages/);
    expect(held.page.queryByTestId("language-follow-subtitle")).not.toBeInTheDocument();
  });

  test("removing sends the whole list without it, composed before the Host answers", async () => {
    const { page, ask } = openSubLevel(
      /Subtitle languages/,
      withPreferences({ subtitleLanguages: ["pt-BR", "en", "fr"] }),
    );
    const removeFrom = (name: string) =>
      fireEvent.click(
        within(page.getByRole("group", { name })).getByRole("button", { name: "Remove" }),
      );

    removeFrom("Português (Brasil)");
    removeFrom("Français");

    await waitFor(() =>
      expect(actions(ask)).toEqual([
        { type: "set_subtitle_languages", languages: ["en", "fr"] },
        { type: "set_subtitle_languages", languages: ["en"] },
      ]),
    );
  });

  test("removing the last language sends an empty list", async () => {
    const { page, ask } = openSubLevel(/Subtitle languages/);

    fireEvent.click(page.getByRole("button", { name: "Remove" }));

    await waitFor(() =>
      expect(actions(ask)).toEqual([{ type: "set_subtitle_languages", languages: [] }]),
    );
  });

  test("a refused list is explained beside it, and the rows stay as the Host holds them", async () => {
    const { page, ask } = openSubLevel(
      /Subtitle languages/,
      withPreferences({ subtitleLanguages: ["pt-BR", "en"] }),
    );
    ask.mockImplementationOnce(async () =>
      refusal({ kind: "duplicate_language", language: "en" }),
    );

    fireEvent.click(
      within(page.getByRole("group", { name: "Português (Brasil)" })).getByRole("button", {
        name: "Remove",
      }),
    );

    expect(await page.findByTestId("subtitle-languages-error")).toHaveTextContent(
      '"en" is already on the list.',
    );
    expect(page.getByRole("group", { name: "Português (Brasil)" })).toBeInTheDocument();
  });

  test("at three the other languages are refused with a note, and the ends cannot move further", () => {
    const { page } = openSubLevel(
      /Subtitle languages/,
      withPreferences({ subtitleLanguages: ["pt-BR", "en", "fr"] }),
    );
    const row = (name: string) => within(page.getByRole("group", { name }));

    expect(page.getByTestId("language-note")).toHaveTextContent(THREE_CHOSEN_NOTE);
    expect(page.getByRole("button", { name: "Deutsch" })).toBeDisabled();
    expect(row("Português (Brasil)").getByRole("button", { name: "Move up" })).toBeDisabled();
    expect(row("Français").getByRole("button", { name: "Move down" })).toBeDisabled();
    expect(row("Français").getByRole("button", { name: "Move up" })).toBeEnabled();
  });

  test("an unknown stored tag heads the chosen list, can be removed, and is not offered again", async () => {
    const { page, ask } = openSubLevel(
      /Subtitle languages/,
      withPreferences({ subtitleLanguages: ["fr-CA"] }),
    );
    const chosen = page.getByRole("button", { name: /^1\. / });

    expect(page.getAllByRole("button", { name: "Remove" })).toHaveLength(1);
    expect(page.queryByRole("button", { name: "fr-CA" })).not.toBeInTheDocument();
    expect(chosen).toBeInTheDocument();

    fireEvent.click(page.getByRole("button", { name: "Remove" }));
    await waitFor(() =>
      expect(actions(ask)).toEqual([{ type: "set_subtitle_languages", languages: [] }]),
    );
  });
});

describe("Marquee Credentials, Remote devices, and About/Credits (20 – 22, 27)", () => {
  test("a refused TMDB key stays in the field, explained beside the form", async () => {
    const { value, ask } = harness();
    ask.mockImplementationOnce(async () =>
      refusal({ kind: "invalid_tmdb_key", detail: "the key is too short" }),
    );
    render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "Credentials" }));
    const input = screen.getByLabelText("TMDB API key or read-access token");

    fireEvent.change(input, { target: { value: "short" } });
    fireEvent.click(screen.getByRole("button", { name: "Replace key" }));

    expect(await screen.findByText(/The Host will not keep that TMDB key/)).toBeInTheDocument();
    expect(input).toHaveValue("short");
  });

  test("Remote devices names an empty paired list, and waits for the Host before saying so", () => {
    const empty = harness({ ...BASE_SNAPSHOT, devices: [] });
    render(withShell(empty.value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "Remote devices" }));
    expect(screen.getByTestId("no-devices")).toBeInTheDocument();
    cleanup();

    const waiting = harness(null);
    render(withShell(waiting.value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "Remote devices" }));
    expect(screen.queryByTestId("no-devices")).not.toBeInTheDocument();
  });

  test("Credentials replaces TMDB key with no Clear key action and handles Stremio sign-in and sign-out", async () => {
    const { value, ask } = harness();
    render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "Credentials" }));

    expect(screen.getByTestId("protection-backend")).toHaveTextContent("OS keyring");
    expect(screen.getByTestId("protection-tmdb")).toHaveTextContent("Held");
    expect(screen.getByTestId("protection-stremio")).toHaveTextContent("Not signed in");
    expect(screen.queryByRole("button", { name: "Clear key" })).not.toBeInTheDocument();

    const tmdbInput = screen.getByLabelText("TMDB API key or read-access token");
    fireEvent.change(tmdbInput, { target: { value: "  tmdb-secret  " } });
    fireEvent.click(screen.getByRole("button", { name: "Replace key" }));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "set_tmdb_key", key: "tmdb-secret" }),
    );
    expect(tmdbInput).toHaveValue("");
    expect(await screen.findByTestId("tmdb-key-status")).toBeInTheDocument();

    // A refused key keeps the draft and leaves the previously held key intact.
    ask.mockImplementationOnce(async () => refusal({ kind: "tmdb_key_refused" }));
    fireEvent.change(tmdbInput, { target: { value: "bad-key" } });
    fireEvent.click(screen.getByRole("button", { name: "Replace key" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("TMDB did not accept that key");
    expect(tmdbInput).toHaveValue("bad-key");

    // Signed-out Stremio form signs in; refused login shows inline error.
    fireEvent.click(screen.getByRole("button", { name: "Use email and password" }));
    ask.mockImplementationOnce(async () =>
      refusal({ kind: "invalid_stremio_login", detail: "wrong password" }),
    );
    fireEvent.change(screen.getByLabelText("Stremio email"), {
      target: { value: " owner@example.com " },
    });
    fireEvent.change(screen.getByLabelText("Stremio password"), {
      target: { value: "badpass" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect(await screen.findByTestId("stremio-sign-in-error")).toHaveTextContent("wrong password");

    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    await waitFor(() =>
      expect(actions(ask)).toContainEqual({
        type: "sign_in_stremio",
        email: "owner@example.com",
        password: "badpass",
      }),
    );

    // Signed-in Stremio card signs out through Confirm.
    cleanup();
    const signedIn = harness({
      ...BASE_SNAPSHOT,
      protection: { backend: "keyring", tmdbHeld: true, stremioHeld: true },
    });
    render(withShell(signedIn.value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "Credentials" }));
    expect(screen.getByTestId("stremio-signed-in")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    const signOutConfirm = render(
      withShell(signedIn.value, signedIn.pushed.at(-1)!.payload.render()),
    );
    expect(within(signOutConfirm.container).getByRole("button", { name: "Cancel" })).toHaveFocus();
    fireEvent.click(within(signOutConfirm.container).getByRole("button", { name: "Sign out" }));
    await waitFor(() =>
      expect(actions(signedIn.ask)).toContainEqual({ type: "sign_out_stremio" }),
    );
  });

  test("the account is asked when Credentials opens and when it changes, and Sign out stays", async () => {
    const signedIn: Snapshot = {
      ...BASE_SNAPSHOT,
      protection: { ...BASE_SNAPSHOT.protection, stremioHeld: true },
      accountRevision: 1,
    };
    const { value, ask, pushed } = harness(signedIn);
    ask.mockResolvedValue(refusal({ kind: "sync", detail: "Stremio could not be reached" }));
    const asked = () => actions(ask).filter((action) => action.type === "stremio_account");

    const view = render(withShell(value, <MarqueeSettings />));
    expect(asked()).toHaveLength(0);
    fireEvent.click(screen.getByRole("button", { name: "Credentials" }));
    await act(async () => {});
    view.rerender(withShell({ ...value, snapshot: { ...signedIn, revision: 9 } }, <MarqueeSettings />));
    expect(asked()).toHaveLength(1);

    view.rerender(
      withShell({ ...value, snapshot: { ...signedIn, accountRevision: 2 } }, <MarqueeSettings />),
    );
    await act(async () => {});
    expect(asked()).toHaveLength(2);

    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    expect(pushed).toHaveLength(1);
  });

  test("Remote devices says how to open the firewall only where there is one", () => {
    const command = "sudo ufw allow 8090/tcp";
    const { value } = harness();
    const view = render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "Remote devices" }));
    expect(screen.queryByRole("button", { name: "Copy" })).toBeNull();

    view.rerender(
      withShell(
        { ...value, snapshot: { ...BASE_SNAPSHOT, firewallCommand: command } },
        <MarqueeSettings />,
      ),
    );
    expect(screen.getByText(command)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copy" })).toBeInTheDocument();
  });

  test("Remote devices says what to check where the Host runs on Windows", () => {
    const { value } = harness({ ...BASE_SNAPSHOT, onWindows: true });
    render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "Remote devices" }));

    expect(screen.getByText(/private networks/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Copy" })).toBeNull();
  });

  test("Remote devices shows PairingCode and revokes a device via Confirm with Cancel focused", async () => {
    const { value, pushed, ask, pop } = harness();
    const view = render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "Remote devices" }));

    expect(screen.getByRole("img", { name: "Pairing code K 7 Q X 4 M" })).toBeInTheDocument();
    expect(screen.getByText("http://192.168.0.12:7878")).toBeInTheDocument();
    expect(screen.getByTestId(`device-${LIVING_ROOM.id}`)).toHaveTextContent("Living-room phone");
    expect(screen.getByTestId(`device-${TABLET.id}`)).toHaveTextContent("Tablet");
    expect(screen.getByTestId(`device-${TABLET.id}`)).toHaveTextContent("Last connected 5 Oct 2026");
    expect(screen.getByTestId(`device-${LIVING_ROOM.id}`)).not.toHaveTextContent(/connected/);

    fireEvent.click(screen.getByRole("button", { name: `Revoke ${TABLET.name}` }));
    const confirmLevel = pushed.at(-1)!;
    expect(confirmLevel.name).toBe(`Revoke ${TABLET.name}?`);

    const confirmView = render(withShell(value, confirmLevel.payload.render()));
    expect(confirmView.container).toHaveTextContent("Last connected 5 Oct 2026");
    expect(within(confirmView.container).getByRole("button", { name: "Cancel" })).toHaveFocus();
    fireEvent.click(within(confirmView.container).getByRole("button", { name: "Revoke" }));

    await waitFor(() =>
      expect(actions(ask)).toContainEqual({ type: "revoke_device", id: TABLET.id }),
    );
    expect(pop).toHaveBeenCalled();
    confirmView.unmount();

    view.rerender(
      withShell({ ...value, snapshot: { ...BASE_SNAPSHOT, devices: [LIVING_ROOM] } }, <MarqueeSettings />),
    );
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole("button", { name: `Revoke ${LIVING_ROOM.name}` }),
      ),
    );
  });

  test("About/Credits shows no version where the Host publishes none", () => {
    const { value } = harness();
    render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "About/Credits" }));

    expect(screen.queryByTestId("app-version")).not.toBeInTheDocument();
  });

  test("About/Credits displays TMDB notice, version, and GPL-3.0-or-later licence", () => {
    const { value } = harness({ ...BASE_SNAPSHOT, hostVersion: "0.1.810" });
    render(withShell(value, <MarqueeSettings />));
    fireEvent.click(screen.getByRole("button", { name: "About/Credits" }));

    expect(screen.getByTestId("tmdb-logo")).toBeInTheDocument();
    expect(screen.getByTestId("tmdb-notice")).toHaveTextContent(
      "This product uses the TMDB API but is not endorsed or certified by TMDB",
    );
    expect(screen.getByTestId("app-version")).toHaveTextContent("v0.1.810");
    expect(screen.getByTestId("license-credits")).toHaveTextContent("GPL-3.0-or-later");
  });
});
