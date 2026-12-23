import { useState } from "react";

import { Button } from "./Button";

/** Windows asks by itself the first time, so there is nothing to type there. */
const WINDOWS_STEPS = [
  "1. Use the same network as the computer that runs the app.",
  "2. When Windows asks, allow the app on private networks.",
  "3. Turn off a VPN on either one.",
];

/**
 * What to do when a phone cannot open the page at all. Where this machine's
 * firewall is on, the Host can say how to open its port but not open it; on
 * Windows it says what to check. Elsewhere there is nothing to say.
 */
export function FirewallHint({ command, onWindows }: { command?: string; onWindows?: boolean }) {
  const [copied, setCopied] = useState<"no" | "yes" | "refused">("no");

  if (!command && !onWindows) {
    return null;
  }

  const copy = () => {
    // Absent where the page is not a secure one, and then the text is selectable.
    const written = navigator.clipboard?.writeText(command!) ?? Promise.reject(new Error("none"));
    written.then(
      () => setCopied("yes"),
      () => setCopied("refused"),
    );
  };

  return (
    <div className="mq-c7-firewall">
      <span className="mq-c7-firewall-title">The phone cannot open the page?</span>
      {command ? (
        <>
          <span className="mq-c7-pairing-note">
            This computer has a firewall on. Run this in a terminal once to let your network through.
          </span>
          <div className="mq-c7-firewall-row">
            <code className="mq-c7-firewall-command">{command}</code>
            <Button kind="secondary" size="md" onClick={copy}>
              {copied === "yes" ? "Copied" : "Copy"}
            </Button>
          </div>
          <span className="mq-c7-pairing-note" role="status">
            {copied === "refused" ? "Could not copy. Select the command instead." : ""}
          </span>
        </>
      ) : (
        WINDOWS_STEPS.map((step) => (
          <span key={step} className="mq-c7-pairing-note">
            {step}
          </span>
        ))
      )}
    </div>
  );
}
