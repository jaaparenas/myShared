import { useEffect, useRef, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { Check, Copy } from "lucide-react";

import { useT } from "../i18n";
import { Modal } from "./Modal";

interface Props {
  ticket: string;
  onClose: () => void;
}

export function InviteDialog({ ticket, onClose }: Props) {
  const t = useT();
  const [copied, setCopied] = useState(false);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  const copy = async () => {
    try {
      await writeText(ticket);
      setCopied(true);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(false);
    }
  };

  return (
    <Modal title={t("invite.title")} onClose={onClose}>
      <p className="muted modal__text">{t("invite.body")}</p>
      <div className="invite-code">{ticket}</div>
      <div className="modal__footer">
        <button type="button" className="btn btn-primary" onClick={() => void copy()}>
          {copied ? <Check size={16} aria-hidden="true" /> : <Copy size={16} aria-hidden="true" />}
          {copied ? t("invite.copied") : t("invite.copy")}
        </button>
      </div>
    </Modal>
  );
}
