import { useEffect } from "react";

import { errorKey, useT } from "../i18n";
import { useStore } from "../store/StoreContext";
import type { ErrorCode } from "../types";

const TOAST_MS = 4000;
const MAX_VISIBLE = 3;

function ToastItem({ id, code }: { id: number; code: ErrorCode }) {
  const { dispatch } = useStore();
  const t = useT();

  useEffect(() => {
    const timer = setTimeout(() => dispatch({ type: "dismissToast", id }), TOAST_MS);
    return () => clearTimeout(timer);
  }, [dispatch, id]);

  return (
    <div className="toast" role="status">
      <span className="toast__text">{t(errorKey(code))}</span>
      <button
        type="button"
        className="icon-btn toast__close"
        aria-label={t("common.cancel")}
        title={t("common.cancel")}
        onClick={() => dispatch({ type: "dismissToast", id })}
      >
        ×
      </button>
    </div>
  );
}

export function Toasts() {
  const { state } = useStore();
  const visible = state.toasts.slice(-MAX_VISIBLE);
  return (
    <div className="toasts" aria-live="polite">
      {visible.map((toast) => (
        <ToastItem key={toast.id} id={toast.id} code={toast.code} />
      ))}
    </div>
  );
}
