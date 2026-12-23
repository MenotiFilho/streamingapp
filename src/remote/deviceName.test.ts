import { describe, expect, test } from "vitest";

import { deviceName } from "./deviceName";

const ANDROID = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko)";
const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)";
const IPAD = "Mozilla/5.0 (iPad; CPU OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)";
const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64)";
const BLINK = "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0";

describe("a device's name, from its user agent", () => {
  test.each([
    ["Chrome on Android", `${ANDROID} Chrome/130.0.0.0 Mobile Safari/537.36`],
    ["Samsung Internet on Android", `${ANDROID} SamsungBrowser/27.0 Chrome/125.0.0.0 Mobile Safari/537.36`],
    ["Firefox on Android", "Mozilla/5.0 (Android 14; Mobile; rv:132.0) Gecko/132.0 Firefox/132.0"],
    ["Edge on Android", `${ANDROID} Chrome/130.0.0.0 Mobile Safari/537.36 EdgA/130.0.0.0`],
    ["Opera on Android", `${ANDROID} Chrome/130.0.0.0 Mobile Safari/537.36 OPR/85.0.0.0`],
    ["Safari on iPhone", `${IPHONE} Version/18.1 Mobile/15E148 Safari/604.1`],
    ["Chrome on iPhone", `${IPHONE} CriOS/130.0.6723.90 Mobile/15E148 Safari/604.1`],
    ["Firefox on iPhone", `${IPHONE} FxiOS/132.0 Mobile/15E148 Safari/605.1.15`],
    ["Edge on iPhone", `${IPHONE} Version/18.0 EdgiOS/130.0.2849.68 Mobile/15E148 Safari/604.1`],
    ["Safari on iPad", `${IPAD} Version/18.1 Mobile/15E148 Safari/604.1`],
    ["Chrome on iPad", `${IPAD} CriOS/130.0.6723.90 Mobile/15E148 Safari/604.1`],
    ["Firefox on iPad", `${IPAD} FxiOS/132.0 Mobile/15E148 Safari/605.1.15`],
    ["Chrome on Windows", `${WINDOWS} ${BLINK} Safari/537.36`],
    ["Edge on Windows", `${WINDOWS} ${BLINK} Safari/537.36 Edg/130.0.0.0`],
    ["Opera on Windows", `${WINDOWS} ${BLINK} Safari/537.36 OPR/115.0.0.0`],
    ["Firefox on Windows", "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:132.0) Gecko/20100101 Firefox/132.0"],
    ["Chrome on macOS", `${MAC} ${BLINK} Safari/537.36`],
    ["Edge on macOS", `${MAC} ${BLINK} Safari/537.36 Edg/130.0.0.0`],
    ["Firefox on macOS", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:132.0) Gecko/20100101 Firefox/132.0"],
    ["Safari on macOS", `${MAC} AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15`],
    ["Chrome on Linux", `${LINUX} ${BLINK} Safari/537.36`],
    ["Edge on Linux", `${LINUX} ${BLINK} Safari/537.36 Edg/130.0.0.0`],
    ["Firefox on Linux", "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0"],
  ])("%s", (name, userAgent) => {
    expect(deviceName(userAgent)).toBe(name);
  });

  test("an iPad that calls itself a Mac is known by its touch screen", () => {
    const desktop = `${MAC} AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15`;
    expect(deviceName(desktop, 5)).toBe("Safari on iPad");
    expect(deviceName(desktop, 0)).toBe("Safari on macOS");
  });

  test("one half known is used alone, and nothing known is Phone", () => {
    expect(deviceName("Mozilla/5.0 (PlayStation; PlayStation 5) Chrome/100.0")).toBe("Chrome");
    expect(deviceName(`${IPHONE} Mobile/15E148`)).toBe("iPhone");
    expect(deviceName("curl/8.0")).toBe("Phone");
    expect(deviceName("")).toBe("Phone");
  });
});
