/** The DOM half of typing: the field's text, and writing to it as a person would. */

import { isTypingTarget } from "../../core/input";
import { caretScroll, type FieldText } from "../../core/onScreenKeyboard";

export type TextEntry = HTMLInputElement | HTMLTextAreaElement;

/** A place the on-screen keyboard can write: not a slider, a switch or a locked field. */
export function textEntry(element: Element | null): TextEntry | null {
  const entry =
    (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) &&
    isTypingTarget(element)
      ? element
      : null;
  return entry && !entry.disabled && !entry.readOnly ? entry : null;
}

/** An input type with no selection to read (`email`, `number`) is typed at its end. */
export function readField(entry: TextEntry): FieldText {
  const { value, selectionStart, selectionEnd } = entry;
  return { value, start: selectionStart ?? value.length, end: selectionEnd ?? value.length };
}

/** Whether an arrow has no more text to cross, the caret being at that end. */
export function arrowLeavesField(key: string, entry: TextEntry): boolean {
  const { value, start, end } = readField(entry);
  const at = key === "ArrowLeft" ? 0 : key === "ArrowRight" ? value.length : null;
  return start === at && end === at;
}

/**
 * Put the text and caret in the field. React hears an `input` event only when
 * the value was set past its own tracker, by the element's native setter.
 */
export function writeField(entry: TextEntry, next: FieldText): void {
  const changed = next.value !== entry.value;
  if (changed) {
    const prototype = Object.getPrototypeOf(entry) as object;
    Object.getOwnPropertyDescriptor(prototype, "value")?.set?.call(entry, next.value);
  }
  if (entry.selectionStart !== null) {
    entry.setSelectionRange(next.start, next.end);
  }
  if (changed) {
    entry.dispatchEvent(new Event("input", { bubbles: true }));
  }
  showCaret(entry, next.end);
}

/**
 * A caret set by script does not scroll its field, so measure up to it. The
 * measure is only of widths: a password is measured as its dots.
 */
function showCaret(entry: TextEntry, at: number): void {
  if (entry.scrollWidth <= entry.clientWidth) {
    return;
  }
  const style = getComputedStyle(entry);
  const pen = document.createElement("canvas").getContext("2d");
  if (!pen) {
    return;
  }
  pen.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
  const before = entry.value.slice(0, at);
  const drawn = entry.type === "password" ? "\u2022".repeat(before.length) : before;
  const padding = Number.parseFloat(style.paddingLeft) || 0;
  entry.scrollLeft =
    at === entry.value.length
      ? entry.scrollWidth
      : caretScroll(padding + pen.measureText(drawn).width, entry.scrollLeft, entry.clientWidth, padding);
}

/**
 * What Enter does in the field: its own key handler first, else its form is
 * submitted, unless the form's button is off.
 */
export function submitField(entry: TextEntry): void {
  const enter = (type: string) =>
    new KeyboardEvent(type, { key: "Enter", code: "Enter", bubbles: true, cancelable: true });
  const unhandled = entry.dispatchEvent(enter("keydown"));
  entry.dispatchEvent(enter("keyup"));
  const form = entry.form;
  if (!unhandled || !form) {
    return;
  }
  const button = form.querySelector<HTMLButtonElement | HTMLInputElement>(
    'button[type="submit"], button:not([type]), input[type="submit"]',
  );
  if (!button?.disabled) {
    form.requestSubmit(button ?? undefined);
  }
}
