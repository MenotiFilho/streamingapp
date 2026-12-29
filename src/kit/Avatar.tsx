import { useState } from "react";

import { cx } from "./cx";

export type AvatarProps = { src: string | null; initials: string; className?: string };

/**
 * Somebody's circle: the initials stand until the picture has loaded, and stay
 * where it does not. Decoration, so whatever holds it says the name.
 */
export function Avatar(props: AvatarProps) {
  // Keyed, so that a picture that failed is not held against the next.
  return <Picture key={props.src} {...props} />;
}

function Picture({ src, initials, className }: AvatarProps) {
  const [load, setLoad] = useState<"loading" | "loaded" | "failed">("loading");
  return (
    <span className={cx(className)} aria-hidden="true">
      {load === "loaded" ? null : <span>{initials}</span>}
      {src === null || load === "failed" ? null : (
        <img
          src={src}
          alt=""
          draggable={false}
          // The picture's host is told nothing of where it is shown.
          referrerPolicy="no-referrer"
          onLoad={() => setLoad("loaded")}
          onError={() => setLoad("failed")}
        />
      )}
    </span>
  );
}
