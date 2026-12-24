import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { installInputModality } from "../core/inputModality";
import { scannedCode } from "../core/pairingLink";
import { installPointerPress } from "../core/react/pointerPress";
import { RemoteApp } from "./RemoteApp";
import { socketUrl } from "./socketUrl";
import { browserTokenStore } from "./tokenStore";
import { WebSocketLink } from "./websocketLink";
import "./remote.css";

const root = document.getElementById("root");
if (!root) {
  throw new Error("the Remote has no root element to render into");
}

// The last input decides whether focus is drawn and revealed (ADR-0037). A
// cut-off first press in a rail only focuses and reveals; the next press
// activates (#245). The rail's native snap is gone, so a minimal reveal is
// not fought by a snap point.
installInputModality(document.documentElement);
installPointerPress(document.documentElement, {
  focusAndReveal: (control) => {
    // A press draws no ring, whatever the browser makes of a script's focus.
    control.focus({ preventScroll: true, focusVisible: false });
    control.scrollIntoView({ block: "nearest", inline: "nearest" });
  },
});

// A Title page puts its own scroll back (#535); the browser's restore on Back
// would land over it.
window.history.scrollRestoration = "manual";

/**
 * The served Remote's entry (ADR-0035 §3).
 *
 * One link per page, built here rather than in a render: a render may run twice
 * (StrictMode does), and two links would be two sockets. The socket's URL
 * follows the page's own origin, the Device token lives in the same store the
 * hand-written page used, and the app is handed the one door.
 */
const link = new WebSocketLink({
  url: socketUrl(window.location),
  tokens: browserTokenStore(),
});

// Read once and taken out of the address: a code is spent when it is used, and a
// page kept as a bookmark should not carry it.
const code = scannedCode(window.location.hash);
if (code) {
  window.history.replaceState(window.history.state, "", window.location.pathname);
}

createRoot(root).render(
  <StrictMode>
    <RemoteApp link={link} scannedCode={code} />
  </StrictMode>,
);
