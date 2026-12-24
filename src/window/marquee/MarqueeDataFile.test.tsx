import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, describe, expect, test, vi } from "vitest";

import {
  DATA_CREDENTIALS_SWITCH,
  DATA_EXPORT,
  DATA_EXPORTED,
  DATA_GATE_IMPORT,
  DATA_IMPORT,
  DATA_IMPORT_QUESTION,
  explainDataFile,
  importedNotice,
  type DataSummary,
} from "../../core/dataFile";
import type { HostLink } from "../../core/link";
import { NOTHING } from "../../core/testing/snapshot";
import type { Snapshot } from "../../core/wire";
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

/** The shell's four commands, answered as the test says and written down. */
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
    const shell = fakeShell({ export_data: true });
    await yourData(shell);

    fireEvent.click(button(DATA_EXPORT));
    await screen.findByText(DATA_EXPORTED);
    fireEvent.click(screen.getByRole("switch", { name: DATA_CREDENTIALS_SWITCH }));
    fireEvent.click(button(DATA_EXPORT));

    await waitFor(() => expect(shell.calls).toHaveLength(2));
    expect(shell.calls.map(([, args]) => args?.withCredentials)).toEqual([false, true]);
    expect(shell.calls[0]![1]?.date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });

  test("a closed system dialog says nothing", async () => {
    const shell = fakeShell({ export_data: false });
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
    const shell = fakeShell({ choose_data_file: SUMMARY, import_data: "/data/previous-data.json" });
    await yourData(shell);

    fireEvent.click(button(DATA_IMPORT));
    await waitFor(() => expect(question()).toBeInTheDocument());
    fireEvent.click(screen.getAllByRole("button", { name: DATA_IMPORT }).at(-1)!);

    expect(
      await screen.findByText(importedNotice("/data/previous-data.json", SUMMARY, "settings")),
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
    const shell = fakeShell({ choose_data_file: SUMMARY, import_data: "/p" });
    await gate(shell);

    fireEvent.click(button(DATA_GATE_IMPORT));
    await waitFor(() => expect(question()).toBeInTheDocument());
    fireEvent.click(button(DATA_IMPORT));

    expect(await screen.findByText(importedNotice("/p", SUMMARY, "gate"))).toBeInTheDocument();
    expect(screen.getByTestId("tmdb-key-gate")).toBeInTheDocument();
  });

  test("a file with a key leaves the gate by the Snapshot", async () => {
    let host: ReturnType<typeof fakeLink> | null = null;
    const shell = fakeShell({
      choose_data_file: { ...SUMMARY, tmdbKey: true },
      import_data: () => {
        host!.publish({ ...HELD, revision: 2 });
        return "/p";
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
