import { useT } from "../i18n";
import type { TimelineItem } from "../store/reducer";

type SystemItem = Extract<TimelineItem, { kind: "system" }>;

export function SystemLine({ item }: { item: SystemItem }) {
  const t = useT();
  return (
    <div className="system-line-row">
      <span className="system-line">{t(item.key, item.vars)}</span>
    </div>
  );
}
