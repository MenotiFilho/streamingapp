import "@testing-library/jest-dom/vitest";

// jsdom loads no image. A logo is drawn once it has loaded, so here each one is
// already in; a test about the wait replaces this.
Object.defineProperties(HTMLImageElement.prototype, {
  complete: { configurable: true, get: () => true },
  naturalWidth: { configurable: true, get: () => 1 },
});

// jsdom draws nothing, so it has no ResizeObserver; nothing it would report exists here.
if (typeof globalThis.ResizeObserver === "undefined") {
  globalThis.ResizeObserver = class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  };
}
