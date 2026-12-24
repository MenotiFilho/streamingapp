import type { ActionError } from "../../core/errors";
import type { StremioAccount } from "../../core/wire";

/** Drawn here, so that the rehearsal asks nobody for a picture. */
const PICTURE = `data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><rect width="4" height="4" fill="#2f7f6f"/><circle cx="2" cy="1.5" r=".8" fill="#fff"/><path d="M.5 4a1.5 1.5 0 0 1 3 0z" fill="#fff"/></svg>',
)}`;

/**
 * Who the rehearsal's account is, from `?account=`: `noname`, `noavatar`,
 * `broken` for a picture that does not load, `long`, `slow` or `failing`. An
 * ended session is `?session=expired`. Every person is invented.
 */
export function previewAccount(
  query: string | null,
  expired: boolean,
): { answer: { account: StremioAccount } | { error: ActionError }; afterMs: number } {
  const afterMs = query === "slow" ? 6_000 : 0;
  if (expired || query === "failing") {
    const detail = expired ? "Session does not exist" : "Stremio could not be reached";
    return { answer: { error: { kind: "sync", detail } }, afterMs };
  }
  const account: StremioAccount = {
    name: "Ada Example",
    email: null,
    avatar: PICTURE,
    additionalProfile: false,
  };
  if (query === "noname") {
    Object.assign(account, { name: null, email: "someone@example.org", avatar: null });
  } else if (query === "noavatar") {
    account.avatar = null;
  } else if (query === "broken") {
    account.avatar = "https://example.invalid/avatar.png";
  } else if (query === "long") {
    account.name = "Maximiliana Theodora Wolfeschlegelsteinhausenbergerdorff of the Very Long Name";
    account.additionalProfile = true;
  }
  return { answer: { account }, afterMs };
}
