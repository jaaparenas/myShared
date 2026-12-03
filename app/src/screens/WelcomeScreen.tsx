import { useState } from "react";
import { ArrowRight, Lock, Plus, X } from "lucide-react";

import { Logo } from "../components/Logo";
import { errorKey, useT, type Lang } from "../i18n";
import type { AppInfo, ErrorCode } from "../types";

const NICK_STORAGE = "myshared.nickname";
const MAX_NICK = 32;

export function storedNickname(): string {
  try {
    return localStorage.getItem(NICK_STORAGE) ?? "";
  } catch {
    return "";
  }
}

export function saveNickname(nickname: string): void {
  try {
    localStorage.setItem(NICK_STORAGE, nickname);
  } catch {
    // Storage can be unavailable; the nickname simply is not remembered.
  }
}

interface Props {
  appInfo: AppInfo | null;
  error: ErrorCode | null;
  lang: Lang;
  onLangChange: (lang: Lang) => void;
  onCreate: (nickname: string) => void;
  onJoin: (nickname: string, ticket: string) => void;
  onDismissError: () => void;
}

export function WelcomeScreen({
  appInfo,
  error,
  lang,
  onLangChange,
  onCreate,
  onJoin,
  onDismissError,
}: Props) {
  const t = useT();
  const [nickname, setNickname] = useState(
    () => storedNickname() || appInfo?.defaultNickname || "",
  );
  const [ticket, setTicket] = useState("");

  const nick = nickname.trim();
  const canCreate = nick.length > 0;
  const canJoin = nick.length > 0 && ticket.trim().length > 0;

  return (
    <div className="welcome">
      <div className="welcome__card">
        <div className="brand">
          <Logo size={56} />
          <div>
            <h1 className="brand__name">myshared</h1>
            <p className="brand__tagline">{t("app.tagline")}</p>
            <p className="brand__tagline brand__tagline--muted">{t("app.tagline2")}</p>
          </div>
        </div>

        {error ? (
          <div className="error-banner welcome__error" role="alert">
            <span>{t(errorKey(error))}</span>
            <button
              type="button"
              className="icon-btn"
              aria-label={t("common.cancel")}
              title={t("common.cancel")}
              onClick={onDismissError}
            >
              <X size={16} aria-hidden="true" />
            </button>
          </div>
        ) : null}

        <div className="field">
          <label className="field__label" htmlFor="nickname">
            {t("welcome.nickname")}
          </label>
          <input
            id="nickname"
            className="field__input"
            type="text"
            value={nickname}
            maxLength={MAX_NICK}
            autoComplete="nickname"
            onChange={(e) => setNickname(e.target.value)}
          />
        </div>

        <button
          type="button"
          className="btn btn-primary welcome__create"
          disabled={!canCreate}
          onClick={() => onCreate(nick)}
        >
          <Plus size={18} aria-hidden="true" />
          {t("welcome.create")}
        </button>

        <div className="divider-label">{t("welcome.or")}</div>

        <div className="field">
          <label className="field__label" htmlFor="invite">
            {t("welcome.invite")}
          </label>
          <textarea
            id="invite"
            className="field__textarea"
            rows={3}
            spellCheck={false}
            placeholder={t("welcome.invitePlaceholder")}
            value={ticket}
            onChange={(e) => setTicket(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                if (canJoin) onJoin(nick, ticket.trim());
              }
            }}
          />
        </div>

        <button
          type="button"
          className="btn welcome__join"
          disabled={!canJoin}
          onClick={() => onJoin(nick, ticket.trim())}
        >
          <ArrowRight size={18} aria-hidden="true" />
          {t("welcome.join")}
        </button>

        <p className="welcome__privacy">
          <Lock size={14} aria-hidden="true" />
          <span>{t("welcome.privacy")}</span>
        </p>
      </div>

      <footer className="welcome__footer">
        <div className="lang-switch" role="group" aria-label="Language / Idioma">
          <button
            type="button"
            className={lang === "en" ? "lang-switch__btn is-active" : "lang-switch__btn"}
            aria-pressed={lang === "en"}
            onClick={() => onLangChange("en")}
          >
            English
          </button>
          <span aria-hidden="true">·</span>
          <button
            type="button"
            className={lang === "es" ? "lang-switch__btn is-active" : "lang-switch__btn"}
            aria-pressed={lang === "es"}
            onClick={() => onLangChange("es")}
          >
            Español
          </button>
        </div>
        <span className="muted">v{appInfo?.version ?? "2.0.0"}</span>
      </footer>
    </div>
  );
}
