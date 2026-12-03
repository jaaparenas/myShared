import { useT } from "../i18n";

interface Props {
  mode: "create" | "join" | null;
  onCancel: () => void;
}

export function ConnectingScreen({ mode, onCancel }: Props) {
  const t = useT();
  return (
    <div className="screen-center">
      <div className="spinner" role="progressbar" aria-label={t("connecting.hint")} />
      <h2 className="screen-title">
        {mode === "join" ? t("connecting.join") : t("connecting.create")}
      </h2>
      <p className="muted">{t("connecting.hint")}</p>
      <button type="button" className="btn btn-ghost" onClick={onCancel}>
        {t("common.cancel")}
      </button>
    </div>
  );
}
