import { createContext } from "react";

import type { Intent } from "../../core/input";

/** What the focus engine asks of the on-screen keyboard (#440). */
export type ScreenKeyboard = {
  isOpen(): boolean;
  /**
   * A pad intent, offered before anything else sees it. True where the keyboard
   * took it: A on a text field opens it, and while open every intent is its own.
   */
  take(intent: Intent): boolean;
  /** Whether holding this intent presses it again. */
  repeats(intent: Intent): boolean;
  close(): void;
};

export const ScreenKeyboardContext = createContext<ScreenKeyboard | null>(null);
