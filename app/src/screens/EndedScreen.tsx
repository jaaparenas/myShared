import { DoorClosed } from "lucide-react";

import { useT } from "../i18n";
import type { CloseReason } from "../types";

function reasonKey(reason: CloseReason | null): string {
  switch (reason) {
    case "hostClosed":
      return "ended.hostClosed";
    case "connectionLost":
      return "ended.connectionLost";
    case "disconnected":
      return "ended.disconnected";
    default:
      return "ended.hostClosed";
  }
}

interface Props {
  reason: CloseReason | null;
  onBack: () => void;
}

export function EndedScreen({ reason, onBack }: Props) {
  const t = useT();
  return (
    <div className="screen-center">
      <div className="ended">
        <DoorClosed size={48} className="muted" aria-hidden="true" />
        <h2 className="screen-title">{t("ended.title")}</h2>
        <p className="muted ended__body">{t(reasonKey(reason))}</p>
        <button type="button" className="btn btn-primary" onClick={onBack}>
          {t("ended.back")}
        </button>
      </div>
    </div>
  );
}
