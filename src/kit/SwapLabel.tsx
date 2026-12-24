import "./wait.css";

/**
 * A label that changes without moving what is around it: every label it takes is
 * set in the same place, and only the current one is seen or read.
 */
export function SwapLabel({ labels, current }: { labels: readonly string[]; current: string }) {
  return (
    <span className="mq-swap">
      {labels.map((label) => (
        <span key={label} data-shown={label === current || undefined} aria-hidden={label !== current || undefined}>
          {label}
        </span>
      ))}
    </span>
  );
}
