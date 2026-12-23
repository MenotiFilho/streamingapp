import { describe, expect, test } from "vitest";

import { CoverPicture, coveredBottom } from "./coverPicture";

describe("how much of the picture the controls cover", () => {
  test("is the fraction of the viewport below the controls' top", () => {
    expect(coveredBottom(810, 1080)).toBe(0.25);
    expect(coveredBottom(600, 768)).toBe(0.219);
  });

  test("is nothing with no controls, or before they are laid out", () => {
    expect(coveredBottom(null, 1080)).toBe(0);
    expect(coveredBottom(0, 1080)).toBe(0);
    expect(coveredBottom(1200, 1080)).toBe(0);
    expect(coveredBottom(500, 0)).toBe(0);
  });
});

/** A Host that answers each send only when told to. */
function slowHost() {
  const sent: number[] = [];
  const answers: Array<() => void> = [];
  const send = (bottom: number) => {
    sent.push(bottom);
    return new Promise<void>((resolve) => answers.push(resolve));
  };
  const answer = async () => {
    answers.shift()?.();
    await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { sent, send, answer };
}

describe("telling the Host how much is covered", () => {
  test("sends one value at a time and then only the latest", async () => {
    const host = slowHost();
    const cover = new CoverPicture(host.send);

    cover.say(0.2, "a");
    cover.say(0.3, "a");
    cover.say(0, "a");
    expect(host.sent).toEqual([0.2]);

    await host.answer();
    expect(host.sent).toEqual([0.2, 0]);
    await host.answer();
    expect(host.sent).toEqual([0.2, 0]);
  });

  test("sends only changes", async () => {
    const host = slowHost();
    const cover = new CoverPicture(host.send);

    cover.say(0.2, "a");
    await host.answer();
    cover.say(0.2, "a");
    cover.say(0, "a");
    await host.answer();
    cover.say(0, "b");

    expect(host.sent).toEqual([0.2, 0]);
  });

  test("says it again for another Stream, which the Host starts uncovered", async () => {
    const host = slowHost();
    const cover = new CoverPicture(host.send);

    cover.say(0.2, "a");
    await host.answer();
    cover.say(0.2, "b");

    expect(host.sent).toEqual([0.2, 0.2]);
  });

  test("carries on after a send that failed", async () => {
    let calls = 0;
    const sent: number[] = [];
    const cover = new CoverPicture((bottom) => {
      sent.push(bottom);
      calls += 1;
      return calls === 1 ? Promise.reject(new Error("gone")) : Promise.resolve();
    });

    cover.say(0.2, "a");
    cover.say(0, "a");
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(sent).toEqual([0.2, 0]);
  });
});
