import { MotionConfig } from "motion/react";

import type { HostLink } from "../../core/link";
import { DataFilesContext, type DataFiles } from "../dataFiles";
import "../../kit/kit.css";
import "./marquee.css";
import { MarqueeShell } from "./MarqueeShell";

export type MarqueeEntryProps = {
  client?: HostLink;
  /** The shell's Data file commands: Tauri's own where none are handed in, none for `null`. */
  dataFiles?: DataFiles | null;
};

/**
 * The window's entry point (#358, #365): the one client the window draws.
 *
 * Imports `kit.css` and `marquee.css`, wraps the shell in `<MotionConfig
 * reducedMotion="user">` (ADR-0031 §5) and `.mq-root`, and connects to the Host
 * through `TauriLink` (or an explicit `HostLink` in tests / rehearsal).
 */
export function MarqueeEntry({ client, dataFiles }: MarqueeEntryProps = {}) {
  return (
    <MotionConfig reducedMotion="user">
      <div className="mq-root mq-ui">
        {dataFiles !== undefined ? (
          <DataFilesContext value={dataFiles}>
            <MarqueeShell client={client} />
          </DataFilesContext>
        ) : (
          <MarqueeShell client={client} />
        )}
      </div>
    </MotionConfig>
  );
}
