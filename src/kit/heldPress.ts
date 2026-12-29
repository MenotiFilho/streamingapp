/**
 * A held OK or Enter is one press: a button clicks again at each repeat of the
 * key, so its repeats are stopped here.
 */
export function ignoreHeldPress(event: {
  key: string;
  repeat: boolean;
  preventDefault: () => void;
}): void {
  if (event.repeat && (event.key === "Enter" || event.key === " ")) {
    event.preventDefault();
  }
}
