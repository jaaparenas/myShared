import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertCircle, Check, Clock } from "lucide-react";

import { useT } from "../i18n";
import { avatarColor } from "../lib/avatar";
import { isOnlyEmoji } from "../lib/emoji";
import { formatTime } from "../lib/format";
import { linkify } from "../lib/linkify";
import type { FileState, PendingItem } from "../store/reducer";
import type { Member, Message } from "../types";
import { Avatar } from "./Avatar";
import { FileCard } from "./FileCard";

function JumboText({ text }: { text: string }) {
  return (
    <span className="bubble__jumbo" aria-label={text}>
      {text}
    </span>
  );
}

function LinkifiedText({ text, isOwn }: { text: string; isOwn: boolean }) {
  const parts = linkify(text);
  return (
    <>
      {parts.map((part, index) =>
        part.t === "link" ? (
          <a
            key={`l-${index}`}
            className={isOwn ? "bubble__link bubble__link--own" : "bubble__link"}
            href={part.v}
            onClick={(e) => {
              e.preventDefault();
              void openUrl(part.v).catch(() => undefined);
            }}
          >
            {part.v}
          </a>
        ) : (
          <span key={`t-${index}`}>{part.v}</span>
        ),
      )}
    </>
  );
}

interface FileHandlers {
  onDownload?: (fileId: number) => void;
  onCancel?: (downloadId: number) => void;
  onRetry?: (fileId: number) => void;
}

interface Props extends FileHandlers {
  message: Message;
  isOwn: boolean;
  showAvatar: boolean;
  showName: boolean;
  duplicateNickname: boolean;
  lang: string;
  members: Record<number, Member>;
  fileState?: FileState;
}

export function MessageBubble({
  message,
  isOwn,
  showAvatar,
  showName,
  duplicateNickname,
  lang,
  members,
  fileState,
  onDownload,
  onCancel,
  onRetry,
}: Props) {
  const t = useT();
  const author = members[message.from];
  const name = author?.nickname ?? message.fromNickname;
  const body = message.body;

  if (body.kind === "text") {
    const emojiCount = isOnlyEmoji(body.text);
    const jumbo = emojiCount >= 1 && emojiCount <= 3;
    return (
      <div
        className={`bubble-row ${isOwn ? "bubble-row--own" : "bubble-row--other"}`}
        data-msg-id={message.id}
      >
        {!isOwn ? (
          <div className="bubble-row__avatar">
            {showAvatar ? <Avatar id={message.from} nickname={name} /> : null}
          </div>
        ) : null}
        <div className={`bubble ${isOwn ? "bubble--own" : "bubble--other"} ${jumbo ? "bubble--jumbo" : ""}`}>
          {showName && !isOwn ? (
            <div className="bubble__name" style={{ color: avatarColor(message.from) }}>
              {name}
              {duplicateNickname ? <span className="bubble__id">#{message.from}</span> : null}
            </div>
          ) : null}
          {jumbo ? (
            <JumboText text={body.text} />
          ) : (
            <div className="bubble__text">
              <LinkifiedText text={body.text} isOwn={isOwn} />
            </div>
          )}
          <div className="bubble__meta">
            <span>{formatTime(message.ts, lang)}</span>
            {isOwn ? (
              <Check
                size={12}
                className="bubble__status"
                aria-label={t("msg.sent")}
              />
            ) : null}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div
      className={`bubble-row ${isOwn ? "bubble-row--own" : "bubble-row--other"}`}
      data-msg-id={message.id}
    >
      {!isOwn ? (
        <div className="bubble-row__avatar">
          {showAvatar ? <Avatar id={message.from} nickname={name} /> : null}
        </div>
      ) : null}
      <div className={`bubble ${isOwn ? "bubble--own" : "bubble--other"}`}>
        {showName && !isOwn ? (
          <div className="bubble__name" style={{ color: avatarColor(message.from) }}>
            {name}
            {duplicateNickname ? <span className="bubble__id">#{message.from}</span> : null}
          </div>
        ) : null}
        <FileCard
          name={body.name}
          size={body.size}
          isOwn={isOwn}
          state={fileState ?? { status: "available" }}
          onDownload={() => onDownload?.(body.fileId)}
          onCancel={onCancel}
          onRetry={() => onRetry?.(body.fileId)}
        />
        <div className="bubble__meta">
          <span>{formatTime(message.ts, lang)}</span>
          {isOwn ? <Check size={12} className="bubble__status" aria-label={t("msg.sent")} /> : null}
        </div>
      </div>
    </div>
  );
}

/** Own message that has not been confirmed yet (pending or failed). */
export function PendingBubble({
  item,
  onRetry,
}: {
  item: PendingItem;
  onRetry: (item: PendingItem) => void;
}) {
  const t = useT();
  const failed = item.status === "failed";
  const text = item.kind === "text" ? item.text : item.name;
  const emojiCount = item.kind === "text" ? isOnlyEmoji(item.text) : 0;
  const jumbo = emojiCount >= 1 && emojiCount <= 3;

  return (
    <div className="bubble-row bubble-row--own bubble-row--pending">
      <div className={`bubble bubble--own ${jumbo ? "bubble--jumbo" : ""} ${failed ? "bubble--failed" : ""}`}>
        {item.kind === "file" ? (
          <FileCard
            name={item.name}
            size={item.size}
            isOwn
            state={null}
            preparing={{
              hashed: item.hashed,
              total: item.size,
              failed: item.status === "failed",
              error: item.error,
            }}
          />
        ) : jumbo ? (
          <span className="bubble__jumbo">{text}</span>
        ) : (
          <div className="bubble__text">{text}</div>
        )}
        <div className="bubble__meta">
          {failed ? (
            <>
              <AlertCircle size={12} className="bubble__status bubble__status--failed" aria-hidden="true" />
              <span>{t("msg.failed")}</span>
            </>
          ) : (
            <>
              <Clock size={12} className="bubble__status" aria-hidden="true" />
              <span>{t("msg.pending")}</span>
            </>
          )}
        </div>
      </div>
      {failed && item.kind === "text" ? (
        <button type="button" className="bubble__retry" onClick={() => onRetry(item)}>
          {t("common.retry")}
        </button>
      ) : null}
    </div>
  );
}
