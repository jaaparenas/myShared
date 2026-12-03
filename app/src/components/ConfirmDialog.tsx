import { useT } from "../i18n";
import { Modal } from "./Modal";

interface Props {
  title: string;
  body: string;
  onConfirm: () => void;
  onCancel: () => void;
}

export function ConfirmDialog({ title, body, onConfirm, onCancel }: Props) {
  const t = useT();
  return (
    <Modal
      title={title}
      onClose={onCancel}
      footer={
        <>
          <button type="button" className="btn btn-ghost" onClick={onCancel}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn btn-danger" onClick={onConfirm}>
            {t("confirm.confirm")}
          </button>
        </>
      }
    >
      <p className="muted modal__text">{body}</p>
    </Modal>
  );
}
