import "@testing-library/jest-dom/vitest";

// jsdom draws nothing, so it has no ResizeObserver; nothing it would report exists here.
if (typeof globalThis.ResizeObserver === "undefined") {
  globalThis.ResizeObserver = class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  };
}
