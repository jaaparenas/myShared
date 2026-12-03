import { LogOut, MessagesSquare, UserPlus, Users } from "lucide-react";

import { useT } from "../i18n";

interface Props {
  hostName: string;
  memberCount: number;
  isHost: boolean;
  membersOpen: boolean;
  onInvite: () => void;
  onToggleMembers: () => void;
  onLeave: () => void;
}

export function ChatHeader({
  hostName,
  memberCount,
  isHost,
  membersOpen,
  onInvite,
  onToggleMembers,
  onLeave,
}: Props) {
  const t = useT();
  const membersLabel =
    memberCount === 1 ? t("chat.oneMember") : t("chat.members", { count: memberCount });

  return (
    <header className="chat-header">
      <div className="chat-header__brand">
        <span className="chat-header__logo" aria-hidden="true">
          <MessagesSquare size={20} />
        </span>
        <div className="chat-header__titles">
          <h1 className="chat-header__title">{t("chat.title", { host: hostName })}</h1>
          <p className="chat-header__subtitle">
            {membersLabel}
            {isHost ? ` · ${t("chat.youHost")}` : ""}
          </p>
        </div>
      </div>

      <div className="chat-header__actions">
        <button
          type="button"
          className="btn btn-ghost chat-header__invite"
          onClick={onInvite}
          aria-label={t("chat.invite")}
          title={t("chat.invite")}
        >
          <UserPlus size={18} aria-hidden="true" />
          <span className="chat-header__label">{t("chat.invite")}</span>
        </button>
        <button
          type="button"
          className="icon-btn"
          onClick={onToggleMembers}
          aria-label={t("chat.showMembers")}
          title={t("chat.showMembers")}
          aria-pressed={membersOpen}
        >
          <Users size={20} aria-hidden="true" />
        </button>
        <button
          type="button"
          className="icon-btn chat-header__leave"
          onClick={onLeave}
          aria-label={isHost ? t("chat.close") : t("chat.leave")}
          title={isHost ? t("chat.close") : t("chat.leave")}
        >
          <LogOut size={20} aria-hidden="true" />
        </button>
      </div>
    </header>
  );
}
