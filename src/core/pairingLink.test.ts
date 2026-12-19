import { describe, expect, test } from "vitest";

import { pageUrl, pairingLink, scannedCode } from "./pairingLink";

describe("the pairing link", () => {
  test("carries the code to the page, and never to the server", () => {
    const link = new URL(pairingLink("192.168.0.12:8090", "K7QX4M"));

    expect(link.host).toBe("192.168.0.12:8090");
    expect(link.pathname + link.search).toBe("/");
    expect(scannedCode(link.hash)).toBe("K7QX4M");
  });

  test("a page opened by its plain address carries none", () => {
    expect(scannedCode("")).toBe("");
    expect(scannedCode("#settings")).toBe("");
    expect(pageUrl("192.168.0.12:8090")).toBe("http://192.168.0.12:8090");
  });
});
