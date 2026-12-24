import { Icon, type IconName } from "../icons";
import { PhoneSwitchMark } from "./controls";
import "../wait.css";

export type PhoneListRowProps = {
  icon: IconName;
  label: string;
  /** A second line under the label. */
  description?: string;
  disabled?: boolean;
  /** What it asked is on its way: busy, and it takes no press. */
  pending?: boolean;
} & (
  | {
      /** A value with a chevron: a press opens what holds the choice. */
      kind: "value";
      value?: string | null;
      onPress: () => void;
    }
  | {
      /** A switch the row toggles. */
      kind: "switch";
      checked: boolean;
      onChange: (next: boolean) => void;
    }
  | {
      /** Nothing trails: the icon says what a press does, such as adding. */
      kind: "action";
      onPress: () => void;
    }
);

/** A Settings row at hand scale, 60px (sheet `C8`, "List row · phone"). */
export function PhoneListRow(props: PhoneListRowProps) {
  const { icon, label, description, disabled = false, pending = false } = props;
  const toggles = props.kind === "switch";

  return (
    <button
      type="button"
      className="mq-ph mq-ph-list mq-focus-row"
      data-focusable
      data-kind={props.kind}
      role={toggles ? "switch" : undefined}
      aria-checked={props.kind === "switch" ? props.checked : undefined}
      disabled={disabled}
      aria-busy={pending || undefined}
      aria-disabled={pending || undefined}
      onClick={() => {
        if (pending) {
          return;
        }
        if (props.kind === "switch") {
          props.onChange(!props.checked);
        } else {
          props.onPress();
        }
      }}
    >
      {pending ? (
        <span className="mq-wait mq-ph-list-icon" aria-hidden="true" />
      ) : (
        <Icon name={icon} size={22} className="mq-ph-list-icon" />
      )}
      <span className="mq-ph-list-label">
        {label}
        {description ? <span className="mq-ph-list-description">{description}</span> : null}
      </span>
      {props.kind === "value" ? (
        <span className="mq-ph-list-trailing">
          {props.value ? <span className="mq-ph-list-value">{props.value}</span> : null}
          <Icon name="caret-right" size={16} className="mq-ph-list-caret" />
        </span>
      ) : null}
      {props.kind === "switch" ? <PhoneSwitchMark on={props.checked} /> : null}
    </button>
  );
}
