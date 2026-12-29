import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import {
  DATA_CREDENTIALS_SWITCH,
  DATA_EXPORT,
  DATA_EXPORTED,
  DATA_GATE_IMPORT,
  DATA_EXPORT_PROFILES,
  DATA_IMPORT,
  DATA_IMPORT_QUESTION,
  DATA_PIN_SKIP,
  explainDataFile,
  exportedNotice,
  importedNotice,
  type DataSummary,
} from "../../core/dataFile";
import { explain } from "../../core/errors";
import type { HostLink } from "../../core/link";
import { NOTHING } from "../../core/testing/snapshot";
import type { Action, Snapshot } from "../../core/wire";
import { dataFilesOver } from "../dataFiles";
import type { Transport } from "../transport";
import { MarqueeEntry } from "./MarqueeEntry";

const SUMMARY: DataSummary = {
  format: 1,
  appVersion: "0.1.0",
  exportedAt: 0,
  addons: 2,
  videos: 5,
  tmdbKey: false,
  stremioSignIn: false,
};

const WRITTEN = { leftOut: [], signInLeftOut: false, elsewhere: 0 };
const TAKEN = (previous: string) => ({ previous, hidden: 0, apart: false });

/** The shell's commands, answered as the test says and written down. */
function fakeShell(answers: Record<string, unknown> = {}) {
  const calls: Array<[string, Record<string, unknown> | undefined]> = [];
  const transport: Transport = {
    invoke: async <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push([command, args]);
      const answer = answers[command];
      if (typeof answer === "function") {
        return (await answer()) as T;
      }
      return answer as T;
    },
    listen: async () => () => {},
  };
  const named = () => calls.map(([command]) => command);
  return { files: dataFilesOver(transport), calls, named };
}

function fakeLink(initial: Snapshot) {
  let held = initial;
  const listeners = new Set<(snapshot: Snapshot) => void>();
  const link: HostLink = {
    snapshot: () => Promise.resolve(held),
    dispatch: async () => ({ snapshots: [], answer: null }),
    onSnapshot: (handler) => {
      listeners.add(handler);
      return () => listeners.delete(handler);
    },
    onRevision: () => () => {},
    onStreams: () => () => {},
    state: () => ({ kind: "ready", device: null }),
    onState: () => () => {},
    close: () => {},
  };
  const publish = (next: Snapshot) => {
    held = next;
    listeners.forEach((listener) => listener(next));
  };
  return { link, publish };
}

const HELD: Snapshot = {
  ...NOTHING,
  protection: { ...NOTHING.protection, tmdbHeld: true },
};
const NO_KEY: Snapshot = {
  ...NOTHING,
  protection: { ...NOTHING.protection, tmdbHeld: false },
};

let previousSkipAnimations: boolean | undefined;
beforeAll(() => {
  previousSkipAnimations = MotionGlobalConfig.skipAnimations;
  MotionGlobalConfig.skipAnimations = true;
});
afterAll(() => {
  MotionGlobalConfig.skipAnimations = previousSkipAnimations;
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

/**
 * The page as drawn, as far as focus reads it: jsdom lays nothing out, so the
 * rail, the categories and the pane (or the gate) are columns in DOM order.
 */
function layOut() {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (
    this: Element,
  ) {
    const column =
      ['[data-region="rail"]', '[data-region="settings-categories"]']
        .map((selector) => this.closest(selector))
        .findIndex((found) => found !== null) + 1;
    const list =
      column === 0
        ? this.closest('[data-region="settings-pane"], [data-region="tmdb-gate"]')
        : this.closest('[data-region="rail"], [data-region="settings-categories"]');
    const row = Math.max(0, [...(list?.querySelectorAll("[data-focusable]") ?? [])].indexOf(this));
    const left = column === 1 ? 32 : column === 2 ? 200 : 600;
    return { left, top: 200 + row * 80, width: 60, height: 60 } as DOMRect;
  });
}

const press = (key: string) => fireEvent.keyDown(document.activeElement ?? document.body, { key });

const button = (name: string) => screen.getByRole("button", { name });
const question = () => screen.queryByRole("dialog", { name: DATA_IMPORT_QUESTION });

async function yourData(shell: ReturnType<typeof fakeShell>) {
  render(<MarqueeEntry client={fakeLink(HELD).link} dataFiles={shell.files} />);
  fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
  fireEvent.click(await screen.findByRole("button", { name: "Your data" }));
}

describe("Export in Settings", () => {
  test("asks without credentials unless the switch is on", async () => {
    const shell = fakeShell({ export_data: WRITTEN, begin_export: [] });
    await yourData(shell);

    fireEvent.click(button(DATA_EXPORT));
    await screen.findByText(DATA_EXPORTED);
    fireEvent.click(screen.getByRole("switch", { name: DATA_CREDENTIALS_SWITCH }));
    fireEvent.click(button(DATA_EXPORT));

    await waitFor(() => expect(shell.calls).toHaveLength(3));
    expect(shell.named()).toEqual(["export_data", "begin_export", "export_data"]);
    expect([shell.calls[0], shell.calls[2]].map((call) => call![1]?.withCredentials)).toEqual([
      false,
      true,
    ]);
    expect(shell.calls[0]![1]?.date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });

  test("a closed system dialog says nothing", async () => {
    const shell = fakeShell({ export_data: null });
    await yourData(shell);

    fireEvent.click(button(DATA_EXPORT));
    await act(async () => {});

    expect(screen.queryByText(DATA_EXPORTED)).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  test("a second press while the system's dialog is open asks nothing", async () => {
    const shell = fakeShell({ export_data: () => new Promise(() => {}) });
    await yourData(shell);

    fireEvent.click(button(DATA_EXPORT));
    fireEvent.click(button(DATA_EXPORT));
    fireEvent.click(button(DATA_IMPORT));

    expect(shell.named()).toEqual(["export_data"]);
  });

  test("the arrows reach Import, Export and the switch, and go back to the section", async () => {
    layOut();
    await yourData(fakeShell());

    act(() => button("Your data").focus());
    press("ArrowRight");
    expect(button(DATA_IMPORT)).toHaveFocus();
    press("ArrowUp");
    expect(button(DATA_EXPORT)).toHaveFocus();
    press("ArrowUp");
    expect(screen.getByRole("switch", { name: DATA_CREDENTIALS_SWITCH })).toHaveFocus();
    press("ArrowLeft");
    expect(button("Your data")).toHaveFocus();
  });

  test("a refusal is said", async () => {
    const error = { kind: "unwritable", detail: "permission denied" } as const;
    const shell = fakeShell({ export_data: () => Promise.reject(error) });
    await yourData(shell);

    fireEvent.click(button(DATA_EXPORT));

    expect(await screen.findByRole("alert")).toHaveTextContent(explainDataFile(error, "export"));
  });
});

describe("Export with the Stremio sign-in", () => {
  const QUESTIONS = [
    { id: "m", name: "", main: true },
    { id: "a", name: "Marina", main: false },
  ];
  const report = { leftOut: ["Marina"], signInLeftOut: false, elsewhere: 0 };

  const asked = (name: string) => screen.queryByRole("heading", { name: `PIN for ${name}` });

  async function exporting(shell: ReturnType<typeof fakeShell>) {
    await yourData(shell);
    fireEvent.click(screen.getByRole("switch", { name: DATA_CREDENTIALS_SWITCH }));
    fireEvent.click(button(DATA_EXPORT));
    await waitFor(() => expect(asked("Main profile")).toBeInTheDocument());
  }

  const give = async (pin: string) => {
    for (const digit of pin) {
      fireEvent.click(button(digit));
    }
    await act(async () => fireEvent.click(button("Unlock")));
  };

  const sent = (shell: ReturnType<typeof fakeShell>) =>
    shell.calls.filter(([command]) => command === "check_export_pin").map(([, args]) => args);

  test("asks each PIN once, then saves and names what was left out", async () => {
    const shell = fakeShell({ begin_export: QUESTIONS, export_data: report });
    await exporting(shell);
    expect(shell.named()).toEqual(["begin_export"]);

    await give("1111");
    expect(asked("Marina")).toBeInTheDocument();
    await act(async () => fireEvent.click(button(DATA_PIN_SKIP)));

    expect(await screen.findByText(exportedNotice(report))).toBeInTheDocument();
    expect(sent(shell)).toEqual([{ profile: "m", pin: "1111" }]);
    expect(shell.named()).toEqual(["begin_export", "check_export_pin", "export_data"]);
  });

  test("a PIN refused is said and asked again, one try a press", async () => {
    const shell = fakeShell({
      begin_export: QUESTIONS,
      check_export_pin: () => Promise.reject({ kind: "pin_not_accepted" }),
    });
    await exporting(shell);

    await give("9999");

    expect(await screen.findByRole("alert")).toHaveTextContent(
      explainDataFile({ kind: "pin_not_accepted" }, "export"),
    );
    expect(asked("Main profile")).toBeInTheDocument();
    expect(sent(shell)).toHaveLength(1);
    expect(shell.named()).not.toContain("export_data");
  });

  test("Back leaves the export, which the shell lets go and nothing is saved", async () => {
    const shell = fakeShell({ begin_export: QUESTIONS });
    await exporting(shell);

    fireEvent.keyDown(document, { key: "Escape" });

    await waitFor(() => expect(asked("Main profile")).not.toBeInTheDocument());
    await waitFor(() => expect(shell.named()).toContain("forget_export"));
    expect(shell.named()).not.toContain("export_data");
  });

  test("a sign-in Stremio no longer takes ends the export and says so", async () => {
    const shell = fakeShell({
      begin_export: QUESTIONS,
      check_export_pin: () => Promise.reject({ kind: "sign_in_again" }),
    });
    await exporting(shell);

    await give("1111");

    await waitFor(() => expect(asked("Main profile")).not.toBeInTheDocument());
    expect(screen.getByRole("alert")).toHaveTextContent(
      explainDataFile({ kind: "sign_in_again" }, "export"),
    );
    expect(shell.named()).not.toContain("export_data");
  });

  test("with no network it is said before anything is asked", async () => {
    const error = { kind: "needs_internet" } as const;
    const shell = fakeShell({ begin_export: () => Promise.reject(error) });
    await yourData(shell);

    fireEvent.click(screen.getByRole("switch", { name: DATA_CREDENTIALS_SWITCH }));
    fireEvent.click(button(DATA_EXPORT));

    expect(await screen.findByRole("alert")).toHaveTextContent(explainDataFile(error, "export"));
    expect(shell.named()).toEqual(["begin_export"]);
  });
});

describe("Import in Settings", () => {
  test("asks first, with focus on Cancel, and Cancel imports nothing", async () => {
    const shell = fakeShell({ choose_data_file: SUMMARY });
    await yourData(shell);

    fireEvent.click(button(DATA_IMPORT));
    await waitFor(() => expect(question()).toBeInTheDocument());
    await waitFor(() => expect(button("Cancel")).toHaveFocus());
    fireEvent.click(button("Cancel"));

    await waitFor(() => expect(shell.named()).toContain("forget_data_file"));
    expect(question()).not.toBeInTheDocument();
    expect(shell.named()).not.toContain("import_data");
  });

  test("Back answers as Cancel does", async () => {
    const shell = fakeShell({ choose_data_file: SUMMARY });
    await yourData(shell);

    fireEvent.click(button(DATA_IMPORT));
    await waitFor(() => expect(button("Cancel")).toHaveFocus());
    fireEvent.keyDown(document, { key: "Escape" });

    await waitFor(() => expect(shell.named()).toContain("forget_data_file"));
    expect(shell.named()).not.toContain("import_data");
  });

  test("confirmed, imports and says where the copy is", async () => {
    const shell = fakeShell({ choose_data_file: SUMMARY, import_data: TAKEN("/data/previous-data.json") });
    await yourData(shell);

    fireEvent.click(button(DATA_IMPORT));
    await waitFor(() => expect(question()).toBeInTheDocument());
    fireEvent.click(screen.getAllByRole("button", { name: DATA_IMPORT }).at(-1)!);

    expect(
      await screen.findByText(importedNotice(TAKEN("/data/previous-data.json"), SUMMARY, "settings")),
    ).toBeInTheDocument();
    expect(question()).not.toBeInTheDocument();
    expect(shell.named()).toEqual(["choose_data_file", "import_data"]);
  });

  test("a refused import is said in the question, which stays", async () => {
    const error = { kind: "playing" } as const;
    const shell = fakeShell({
      choose_data_file: SUMMARY,
      import_data: () => Promise.reject(error),
    });
    await yourData(shell);

    fireEvent.click(button(DATA_IMPORT));
    await waitFor(() => expect(question()).toBeInTheDocument());
    fireEvent.click(screen.getAllByRole("button", { name: DATA_IMPORT }).at(-1)!);

    expect(await screen.findByRole("alert")).toHaveTextContent(explainDataFile(error));
    expect(question()).toBeInTheDocument();
    expect(shell.named()).not.toContain("forget_data_file");
  });

  test("a closed system dialog opens no question, and a refused file is said", async () => {
    let answer: () => unknown = () => null;
    const shell = fakeShell({ choose_data_file: () => answer() });
    await yourData(shell);

    fireEvent.click(button(DATA_IMPORT));
    await act(async () => {});
    expect(question()).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    answer = () => Promise.reject({ kind: "not_ours" });
    fireEvent.click(button(DATA_IMPORT));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      explainDataFile({ kind: "not_ours" }),
    );
  });
});

describe("an import that closes the profile it was asked from", () => {
  const PROFILES = [
    { id: "m", name: "", hasPin: false, canManageAddons: true },
    { id: "a", name: "Marina", hasPin: false, canManageAddons: true },
    { id: "p", name: "Paulo", hasPin: true, canManageAddons: true },
  ];
  const signedIn: Snapshot = {
    ...HELD,
    protection: { ...HELD.protection, stremioHeld: true },
    profiles: PROFILES,
    openProfile: "m",
  };

  async function importedOnTheChooser(refusing: () => boolean = () => false) {
    const taken = { previous: "/data/previous-data.json", hidden: 2, apart: false };
    const base = fakeLink(signedIn);
    const host = {
      ...base,
      link: {
        ...base.link,
        dispatch: (sent: Action) =>
          sent.type === "choose_profile" && refusing()
            ? Promise.reject({ kind: "pin_not_accepted" })
            : base.link.dispatch(sent),
      },
    };
    const shell = fakeShell({
      choose_data_file: SUMMARY,
      import_data: () => {
        host.publish({ ...signedIn, openProfile: null, revision: 2 });
        return taken;
      },
    });
    render(<MarqueeEntry client={host.link} dataFiles={shell.files} />);
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    fireEvent.click(await screen.findByRole("button", { name: "Your data" }));
    fireEvent.click(button(DATA_IMPORT));
    await waitFor(() => expect(question()).toBeInTheDocument());
    fireEvent.click(screen.getAllByRole("button", { name: DATA_IMPORT }).at(-1)!);
    const words = importedNotice(taken, SUMMARY, "settings");

    expect(await screen.findByText(words)).toBeInTheDocument();
    expect(screen.getByTestId("profiles")).toBeInTheDocument();

    return { host, words };
  }

  const enterPin = async () => {
    fireEvent.click(screen.getByRole("button", { name: /^Paulo/ }));
    for (const digit of "4821") {
      fireEvent.keyDown(document.activeElement ?? document.body, { key: digit });
    }
    fireEvent.click(screen.getByRole("button", { name: "Unlock" }));
    await act(async () => {});
  };

  const backToYourData = async () => {
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    fireEvent.click(await screen.findByRole("button", { name: "Your data" }));
  };

  test("says what it left out on the chooser, and again in Settings until dismissed", async () => {
    const { host, words } = await importedOnTheChooser();

    act(() => host.publish({ ...signedIn, revision: 3 }));
    await backToYourData();
    expect(await screen.findByText(words)).toBeInTheDocument();
    fireEvent.click(button("Dismiss"));

    expect(screen.queryByText(words)).not.toBeInTheDocument();
    act(() => host.publish({ ...signedIn, openProfile: null, revision: 4 }));
    await screen.findByTestId("profiles");
    expect(screen.queryByText(words)).not.toBeInTheDocument();
  });

  test("dismissed on the chooser, it is gone there", async () => {
    const { words } = await importedOnTheChooser();

    fireEvent.click(button("Dismiss"));

    expect(screen.queryByText(words)).not.toBeInTheDocument();
  });

  test("is over once a profile is entered with its PIN under it", async () => {
    const { host, words } = await importedOnTheChooser();

    await enterPin();
    act(() => host.publish({ ...signedIn, openProfile: "p", revision: 3 }));
    await backToYourData();

    expect(screen.queryByText(words)).not.toBeInTheDocument();
  });

  test.each(["without a PIN", "with a PIN"])("is kept where a choice %s is refused", async (how) => {
    let refusing = false;
    const { host, words } = await importedOnTheChooser(() => refusing);
    refusing = true;

    if (how === "with a PIN") {
      await enterPin();
    } else {
      fireEvent.click(screen.getByRole("button", { name: /^Marina/ }));
      await act(async () => {});
    }
    act(() => host.publish({ ...signedIn, revision: 3 }));
    await backToYourData();

    expect(await screen.findByText(words)).toBeInTheDocument();
  });

  test("is kept by a switch from the rail, where it was not on screen", async () => {
    const host = fakeLink(signedIn);
    const taken = { previous: "/data/previous-data.json", hidden: 2, apart: false };
    const shell = fakeShell({ choose_data_file: SUMMARY, import_data: () => taken });
    render(<MarqueeEntry client={host.link} dataFiles={shell.files} />);
    await backToYourData();
    fireEvent.click(button(DATA_IMPORT));
    await waitFor(() => expect(question()).toBeInTheDocument());
    fireEvent.click(screen.getAllByRole("button", { name: DATA_IMPORT }).at(-1)!);
    const words = importedNotice(taken, SUMMARY, "settings");
    expect(await screen.findByText(words)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /, switch profile$/ }));
    fireEvent.click(await screen.findByRole("button", { name: /^Marina/ }));
    await act(async () => {});
    act(() => host.publish({ ...signedIn, openProfile: "a", revision: 2 }));
    await backToYourData();

    expect(await screen.findByText(words)).toBeInTheDocument();
  });

  test("is over once a profile is chosen under it", async () => {
    const { host, words } = await importedOnTheChooser();

    fireEvent.click(screen.getByRole("button", { name: /^Marina/ }));
    await act(async () => {});
    act(() => host.publish({ ...signedIn, openProfile: "a", revision: 3 }));
    await backToYourData();

    expect(screen.queryByText(words)).not.toBeInTheDocument();
  });
});

describe("what is said of profiles", () => {
  test.each([
    [false, 0],
    [true, 1],
  ])("with an account: %s, said %i times", async (stremioHeld, said) => {
    const host = fakeLink({ ...HELD, protection: { ...HELD.protection, stremioHeld } });
    render(<MarqueeEntry client={host.link} dataFiles={fakeShell({}).files} />);
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    fireEvent.click(await screen.findByRole("button", { name: "Your data" }));

    expect(screen.queryAllByText(DATA_EXPORT_PROFILES)).toHaveLength(said);
  });

  test("a refused PIN is said as everywhere else", () => {
    expect(explainDataFile({ kind: "pin_not_accepted" })).toBe(explain({ kind: "pin_not_accepted" }));
  });
});

describe("Import on the key gate", () => {
  async function gate(shell: ReturnType<typeof fakeShell>) {
    const host = fakeLink(NO_KEY);
    render(<MarqueeEntry client={host.link} dataFiles={shell.files} />);
    await screen.findByTestId("tmdb-key-gate");
    return host;
  }

  test("the arrows reach Import below the key form", async () => {
    layOut();
    await gate(fakeShell());

    press("ArrowDown");
    press("ArrowDown");

    expect(button(DATA_GATE_IMPORT)).toHaveFocus();
  });

  test("Back cancels the question and returns to the button", async () => {
    const shell = fakeShell({ choose_data_file: SUMMARY });
    await gate(shell);

    act(() => button(DATA_GATE_IMPORT).focus());
    fireEvent.click(button(DATA_GATE_IMPORT));
    await waitFor(() => expect(button("Cancel")).toHaveFocus());
    fireEvent.keyDown(document, { key: "Escape" });

    await waitFor(() => expect(question()).not.toBeInTheDocument());
    await waitFor(() => expect(button(DATA_GATE_IMPORT)).toHaveFocus());
    expect(shell.named()).toEqual(["choose_data_file", "forget_data_file"]);
  });

  test("a file with no key stays on the gate and says the rest was imported", async () => {
    const shell = fakeShell({ choose_data_file: SUMMARY, import_data: TAKEN("/p") });
    await gate(shell);

    fireEvent.click(button(DATA_GATE_IMPORT));
    await waitFor(() => expect(question()).toBeInTheDocument());
    fireEvent.click(button(DATA_IMPORT));

    expect(await screen.findByText(importedNotice(TAKEN("/p"), SUMMARY, "gate"))).toBeInTheDocument();
    expect(screen.getByTestId("tmdb-key-gate")).toBeInTheDocument();
  });

  test("a file with a key leaves the gate by the Snapshot", async () => {
    let host: ReturnType<typeof fakeLink> | null = null;
    const shell = fakeShell({
      choose_data_file: { ...SUMMARY, tmdbKey: true },
      import_data: () => {
        host!.publish({ ...HELD, revision: 2 });
        return TAKEN("/p");
      },
    });
    host = await gate(shell);

    fireEvent.click(button(DATA_GATE_IMPORT));
    await waitFor(() => expect(question()).toBeInTheDocument());
    fireEvent.click(button(DATA_IMPORT));

    expect(await screen.findByTestId("shell-frame")).toBeInTheDocument();
    expect(screen.queryByTestId("tmdb-key-gate")).not.toBeInTheDocument();
  });
});
