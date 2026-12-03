import { useMemo, useState } from "react";

import { ChatHeader } from "../components/ChatHeader";
import { MessageList } from "../components/MessageList";
import { useT } from "../i18n";
import { avatarColor } from "../lib/avatar";
import { useStore } from "../store/StoreContext";
import type { PendingItem } from "../store/reducer";
import type { Member } from "../types";
import { Avatar } from "../components/Avatar";
import { Composer } from "../components/Composer";
import { useSendText } from "../store/StoreContext";

export function ChatScreen() {
  const { state, dispatch } = useStore();
  const t = useT();
  const [membersOpen, setMembersOpen] = useState(true);

  const members: Member[] = useMemo(
    () => Object.values(state.members).sort((a, b) => a.id - b.id),
    [state.members],
  );
  const host = members.find((m) => m.isHost);
  const isHost = state.roomInfo?.isHost ?? false;
  const me = state.welcome?.you ?? state.roomInfo?.me ?? 0;
  const lang = document.documentElement.lang || "en";

  const sendText = useSendText();
  const onRetry = (item: PendingItem) => {
    if (item.kind !== "text") return;
    dispatch({ type: "removePending", clientMsgId: item.clientMsgId });
    void sendText(item.text);
  };

  return (
    <div className="chat">
      <ChatHeader
        hostName={host?.nickname ?? ""}
        memberCount={members.length}
        isHost={isHost}
        membersOpen={membersOpen}
        onInvite={() => undefined}
        onToggleMembers={() => setMembersOpen((open) => !open)}
        onLeave={() => undefined}
      />

      <div className="chat__body">
        <MessageList
          timeline={state.timeline}
          pending={state.pending}
          me={me}
          members={state.members}
          lang={lang}
          onRetry={onRetry}
        />

        {membersOpen ? (
          <aside className="members" aria-label={t("members.title", { n: members.length })}>
            <h2 className="members__title">{t("members.title", { n: members.length })}</h2>
            <ul className="members__list">
              {members.map((member) => (
                <li className="members__item" key={member.id}>
                  <Avatar id={member.id} nickname={member.nickname} />
                  <span className="members__name" style={{ color: avatarColor(member.id) }}>
                    {member.nickname}
                  </span>
                  {member.isHost ? (
                    <span className="members__tag">{t("members.host")}</span>
                  ) : null}
                  {member.id === me ? (
                    <span className="members__tag">{t("members.you")}</span>
                  ) : null}
                </li>
              ))}
            </ul>
          </aside>
        ) : null}
      </div>

      <Composer
        lang={lang === "es" ? "es" : "en"}
        onAttach={() => undefined}
      />
    </div>
  );
}
