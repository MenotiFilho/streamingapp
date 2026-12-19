import { useState } from "react";

import { Button } from "./Button";

/**
 * What to type when a phone cannot open the page at all: this machine's firewall
 * is on, and the Host can say how to open its port but not open it.
 */
export function FirewallHint({ command }: { command: string }) {
  const [copied, setCopied] = useState<"no" | "yes" | "refused">("no");

  const copy = () => {
    // Absent where the page is not a secure one, and then the text is selectable.
    const written = navigator.clipboard?.writeText(command) ?? Promise.reject(new Error("none"));
    written.then(
      () => setCopied("yes"),
      () => setCopied("refused"),
    );
  };

  return (
    <div className="mq-c7-firewall">
      <span className="mq-c7-firewall-title">The phone cannot open the page?</span>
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
    </div>
  );
}
