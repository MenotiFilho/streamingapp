import type { ComponentPropsWithRef, ReactNode } from "react";

import { navIconWeight } from "./controlIcons";
import { useShownFocus } from "./controlsFocus";
import { cx } from "./cx";
import { Icon, type IconName } from "./icons";

export type NavItemProps = Omit<
  ComponentPropsWithRef<"button">,
  "children" | "aria-label" | "aria-current"
> & {
  icon?: IconName;
  /** Initials or a picture in the icon's place. */
  mark?: ReactNode;
  /** What is drawn when expanded, and the accessible name unless `name` is given. */
  label: string;
  /** The accessible name, where `label` does not say what the press does. */
  name?: string;
  /** The 280px pill with its label, rather than the 56px circle. */
  expanded?: boolean;
  /** The destination being shown: lavender, and `aria-current="page"`. */
  active?: boolean;
  /** Draw the focus treatment whatever the input modality says. */
  focused?: boolean;
};

/** One destination of the rail (sheet C2). Active is lavender, focus is white. */
export function NavItem({
  icon,
  mark,
  label,
  name,
  expanded = false,
  active = false,
  focused,
  className,
  type = "button",
  onFocus,
  onBlur,
  ...button
}: NavItemProps) {
  const focus = useShownFocus<HTMLButtonElement>({ focused, onFocus, onBlur });

  return (
    <button
      {...button}
      {...focus.focusProps}
      type={type}
      className={cx("mq-nav-item", className)}
      aria-label={name ?? label}
      aria-current={active ? "page" : undefined}
      data-focusable
      data-expanded={expanded ? "true" : "false"}
    >
      {icon ? (
        <Icon
          name={icon}
          weight={navIconWeight({ active, focusShown: focus.shown })}
          className="mq-nav-item-icon"
        />
      ) : (
        <span className="mq-nav-item-icon mq-nav-item-mark" aria-hidden="true">
          {mark}
        </span>
      )}
      <span className="mq-nav-item-label" aria-hidden="true">
        {label}
      </span>
    </button>
  );
}
