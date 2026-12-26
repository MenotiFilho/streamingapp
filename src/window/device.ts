import { createContext, useContext } from "react";

/**
 * What the machine under the window can do (ADR-0058 §1). A screen asks for a
 * capability by name, never which platform it is on. What it has no file
 * dialogs for is `DataFilesContext`'s `null`.
 */
export type Device = {
  /** Whether there is a window to put full screen. */
  windowed: boolean;
  /** Leave the app, from Back at its root; `null` where Back stays there. */
  leave: (() => void) | null;
  /**
   * Bring up the system's own keyboard for the focused field; `null` where
   * there is none and the window draws its own.
   */
  systemKeyboard: (() => void) | null;
};

export const COMPUTER: Device = { windowed: true, leave: null, systemKeyboard: null };

export const DeviceContext = createContext<Device>(COMPUTER);

export const useDevice = () => useContext(DeviceContext);
