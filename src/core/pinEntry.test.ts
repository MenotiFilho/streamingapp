import { describe, expect, test } from "vitest";

import { addDigit, eraseDigit } from "./pinEntry";

describe("a PIN keypad's digits", () => {
  test("stop at twelve", () => {
    expect(addDigit("12345678901", "2")).toBe("123456789012");
    expect(addDigit("123456789012", "3")).toBe("123456789012");
  });

  test("go one at a time", () => {
    expect(eraseDigit("12")).toBe("1");
    expect(eraseDigit("")).toBe("");
  });
});
