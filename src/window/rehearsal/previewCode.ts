import type { StremioCode } from "../../core/wire";

/**
 * What the rehearsal does with a Sign-in code, from `?code=`: approved after a
 * while, `ends` to watch its time run out, or `nolink` for a page no client may
 * open. The code and the page are invented.
 */
export function previewCode(query: string | null): {
  answer: StremioCode;
  approveAfterMs: number | null;
} {
  const link = `${query === "nolink" ? "http" : "https"}://example.org/login?code=QK7P`;
  return {
    answer: { code: "QK7P", link, waitSeconds: query === "ends" ? 12 : 300 },
    approveAfterMs: query === "ends" || query === "nolink" ? null : 10_000,
  };
}
