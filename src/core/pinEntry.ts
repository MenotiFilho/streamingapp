/** The digits typed on a PIN keypad, shared by the window's and the Remote's. */

/** Stremio's PINs are four digits in its own apps; a longer one still fits. */
const LONGEST = 12;

export function addDigit(held: string, digit: string): string {
  return held.length < LONGEST ? held + digit : held;
}

export function eraseDigit(held: string): string {
  return held.slice(0, -1);
}
