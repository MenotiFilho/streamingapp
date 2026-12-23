/**
 * A standard row's languages (#501): each group behind the icon that says
 * whether it is heard, read, or unsaid. The row's accessible name spells them.
 */

import type { LanguageGroup } from "../core/streamLanguages";
import { Icon, type IconName } from "./icons";

const ICONS: Record<LanguageGroup["kind"], IconName> = {
  audio: "volume-2",
  subtitles: "captions",
  unsaid: "globe",
};

export function StreamLanguageMarks({
  groups,
  size,
}: {
  groups: ReadonlyArray<LanguageGroup>;
  size: string | number;
}) {
  return groups.length === 0 ? null : (
    <span className="mq-stream-languages">
      {groups.map((group) => (
        <span key={group.kind} className="mq-stream-language">
          <Icon name={ICONS[group.kind]} size={size} />
          {group.codes}
        </span>
      ))}
    </span>
  );
}
