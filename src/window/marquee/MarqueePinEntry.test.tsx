import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, test, vi } from "vitest";

import { MarqueePinEntry } from "./MarqueePinEntry";

afterEach(cleanup);

const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const type = (key: string, repeat = false) =>
  fireEvent.keyDown(document.activeElement ?? document.body, { key, repeat });
const entered = () => screen.getByRole("status", { name: /digits entered/ }).ariaLabel;

/** A PIN pad on its own, its try held until answered. */
function pad() {
  let answer: (words: string | null) => void = () => {};
  const check = vi.fn(
    (_pin: string) => new Promise<string | null>((resolve) => (answer = resolve)),
  );
  const cancel = vi.fn();
  const view = render(<MarqueePinEntry title="PIN" check={check} onCancel={cancel} />);
  return { view, check, cancel, answer: () => act(async () => answer(null)) };
}

describe("the PIN pad", () => {
  test("tries once at a time, and takes nothing else meanwhile", async () => {
    const { check, cancel, answer } = pad();
    press("1");
    press("2");
    press("Unlock");

    press("Unlock");
    press("3");
    type("4");
    press("Erase");
    type("Backspace");
    press("Back");

    expect(check).toHaveBeenCalledTimes(1);
    expect(entered()).toBe("2 digits entered");
    expect(cancel).not.toHaveBeenCalled();
    await answer();
    press("Back");
    expect(cancel).toHaveBeenCalledTimes(1);
  });

  test("takes a held key as one press", () => {
    pad();
    type("7");
    expect(type("7", true)).toBe(false);
    expect(entered()).toBe("1 digits entered");

    const one = screen.getByRole("button", { name: "1" });
    expect(fireEvent.keyDown(one, { key: "Enter", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(one, { key: " ", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(one, { key: "Enter" })).toBe(true);
  });

  test("hears no keys under another level", () => {
    const { view } = pad();
    view.container.setAttribute("inert", "");
    type("7");
    expect(entered()).toBe("0 digits entered");
  });
});
