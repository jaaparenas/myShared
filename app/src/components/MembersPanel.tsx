import { useState } from "react";
import { Pencil } from "lucide-react";

import { api } from "../api";
import { useT } from "../i18n";
import { avatarColor } from "../lib/avatar";
import { saveNickname } from "../screens/WelcomeScreen";
import { useStore } from "../store/StoreContext";
import { isCommandError, type Member } from "../types";
import { Avatar } from "./Avatar";

const MAX_NICK = 32;

interface Props {
  members: Member[];
  me: number;
  onClose: () => void;
}

export function MembersPanel({ members, me, onClose }: Props) {
  const t = useT();
  const { dispatch } = useStore();
  const [editing, setEditing] = useState(false);
  const [nickname, setNickname] = useState("");

  const sorted = [...members].sort((a, b) => {
    if (a.isHost !== b.isHost) return a.isHost ? -1 : 1;
    return a.id - b.id;
  });

  const trimmed = nickname.trim();
  const canSave = trimmed.length > 0 && trimmed.length <= MAX_NICK;

  const startEditing = () => {
    const mine = members.find((m) => m.id === me);
    setNickname(mine?.nickname ?? "");
    setEditing(true);
  };

  const save = async () => {
    if (!canSave) return;
    try {
      await api.setNickname(trimmed);
      saveNickname(trimmed);
      setEditing(false);
    } catch (e) {
      dispatch({ type: "toast", code: isCommandError(e) ? e.code : "Internal" });
    }
  };

  return (
    <>
      <div className="members-backdrop" onClick={onClose} aria-hidden="true" />
      <aside className="members" aria-label={t("members.title", { n: members.length })}>
        <h2 className="members__title">{t("members.title", { n: members.length })}</h2>
        <ul className="members__list">
          {sorted.map((member) => (
            <li className="members__item" key={member.id}>
              <Avatar id={member.id} nickname={member.nickname} size={36} />
              <span className="members__name" style={{ color: avatarColor(member.id) }}>
                {member.nickname}
              </span>
              <span className="members__id">#{member.id}</span>
              {member.isHost ? (
                <span className="members__tag members__tag--host">{t("members.host")}</span>
              ) : null}
              {member.id === me ? <span className="members__tag">{t("members.you")}</span> : null}
            </li>
          ))}
        </ul>

        <div className="members__footer">
          {editing ? (
            <form
              className="members__edit"
              onSubmit={(e) => {
                e.preventDefault();
                void save();
              }}
            >
              <input
                className="field__input"
                type="text"
                value={nickname}
                maxLength={MAX_NICK}
                aria-label={t("members.changeNick")}
                onChange={(e) => setNickname(e.target.value)}
                autoFocus
              />
              <div className="members__edit-actions">
                <button
                  type="button"
                  className="btn btn-ghost"
                  onClick={() => setEditing(false)}
                >
                  {t("common.cancel")}
                </button>
                <button type="submit" className="btn btn-primary" disabled={!canSave}>
                  {t("common.save")}
                </button>
              </div>
            </form>
          ) : (
            <button type="button" className="btn btn-ghost members__change" onClick={startEditing}>
              <Pencil size={16} aria-hidden="true" />
              {t("members.changeNick")}
            </button>
          )}
        </div>
      </aside>
    </>
  );
}
