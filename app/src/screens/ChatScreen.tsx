import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openDialog } from "@tauri-apps/plugin-dialog";

import { api } from "../api";
import { Avatar } from "../components/Avatar";
import { ChatHeader } from "../components/ChatHeader";
import { Composer } from "../components/Composer";
import { DropOverlay } from "../components/DropOverlay";
import { MessageList } from "../components/MessageList";
import { useT } from "../i18n";
import { avatarColor } from "../lib/avatar";
import { newClientMsgId } from "../lib/ids";
import { useSendText, useStore } from "../store/StoreContext";
import type { PendingItem } from "../store/reducer";
import { isCommandError, type Member } from "../types";

interface ShareItemWithPath {
  clientMsgId: string;
  name: string;
  size: number;
  path: string;
}

export function ChatScreen() {
  const { state, dispatch } = useStore();
  const t = useT();
  const sendText = useSendText();
  const [membersOpen, setMembersOpen] = useState(true);
  const [dragging, setDragging] = useState(false);
  const draggingRef = useRef(false);

  const members: Member[] = useMemo(
    () => Object.values(state.members).sort((a, b) => a.id - b.id),
    [state.members],
  );
  const host = members.find((m) => m.isHost);
  const isHost = state.roomInfo?.isHost ?? false;
  const me = state.welcome?.you ?? state.roomInfo?.me ?? 0;
  const lang = document.documentElement.lang === "es" ? "es" : "en";

  const sharePaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      const infos = await api.inspectPaths(paths).catch(() => []);
      const items: ShareItemWithPath[] = [];
      for (const info of infos) {
        if (info.isDir) {
          dispatch({ type: "toast", code: "IsDirectory" });
          continue;
        }
        if (info.size === 0) {
          dispatch({ type: "toast", code: "FileEmpty" });
          continue;
        }
        items.push({
          clientMsgId: newClientMsgId(),
          name: info.name,
          size: info.size,
          path: info.path,
        });
      }
      if (items.length === 0) return;
      dispatch({
        type: "localShareStart",
        items: items.map(({ clientMsgId, name, size }) => ({ clientMsgId, name, size })),
        ts: Date.now(),
      });
      const results = await api
        .shareFiles(items.map(({ clientMsgId, path }) => ({ clientMsgId, path })))
        .catch(() => []);
      for (const result of results) {
        if (result.error) {
          dispatch({
            type: "shareRejected",
            clientMsgId: result.clientMsgId,
            code: result.error,
          });
        }
      }
    },
    [dispatch],
  );

  const pickFiles = useCallback(async () => {
    const picked = await openDialog({ multiple: true, directory: false }).catch(() => null);
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    await sharePaths(paths);
  }, [sharePaths]);

  // Drag & drop goes through the Tauri webview event (HTML5 dnd is disabled).
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "enter" || payload.type === "over") {
          if (!draggingRef.current) {
            draggingRef.current = true;
            setDragging(true);
          }
          return;
        }
        if (payload.type === "leave") {
          draggingRef.current = false;
          setDragging(false);
          return;
        }
        draggingRef.current = false;
        setDragging(false);
        if (payload.type === "drop" && payload.paths.length > 0) {
          void sharePaths(payload.paths);
        }
      })
      .then((un) => {
        if (cancelled) un();
        else unlisten = un;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [sharePaths]);

  const onDownload = useCallback(
    (fileId: number) => {
      void api
        .downloadFile(fileId)
        .then((downloadId) => dispatch({ type: "downloadRequested", fileId, downloadId }))
        .catch((e) => {
          if (isCommandError(e)) dispatch({ type: "toast", code: e.code });
        });
    },
    [dispatch],
  );

  const onCancelDownload = useCallback((downloadId: number) => {
    void api.cancelDownload(downloadId).catch(() => undefined);
  }, []);

  const onRetryDownload = useCallback(
    (fileId: number) => {
      onDownload(fileId);
    },
    [onDownload],
  );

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
          files={state.files}
          onRetry={onRetry}
          onDownload={onDownload}
          onCancelDownload={onCancelDownload}
          onRetryDownload={onRetryDownload}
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

      <Composer lang={lang} onAttach={() => void pickFiles()} />

      <DropOverlay visible={dragging} />
    </div>
  );
}
