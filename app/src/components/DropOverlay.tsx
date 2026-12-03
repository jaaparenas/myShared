import { Upload } from "lucide-react";

import { useT } from "../i18n";

export function DropOverlay({ visible }: { visible: boolean }) {
  const t = useT();
  if (!visible) return null;
  return (
    <div className="drop-overlay" aria-hidden="true">
      <div className="drop-overlay__box">
        <Upload size={40} aria-hidden="true" />
        <p>{t("drop.title")}</p>
      </div>
    </div>
  );
}
