import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { ArrowDown } from "lucide-react";

import { useT } from "../i18n";
import { buildRows } from "../lib/grouping";
import type { FileState, PendingItem, TimelineItem } from "../store/reducer";
import type { Member } from "../types";
import { MessageBubble, PendingBubble } from "./MessageBubble";
import { SystemLine } from "./SystemLine";

const BOTTOM_SLACK = 80;

interface Props {
  timeline: TimelineItem[];
  pending: PendingItem[];
  me: number;
  members: Record<number, Member>;
  lang: string;
  files: Record<number, FileState>;
  onRetry: (item: PendingItem) => void;
  onDownload: (fileId: number) => void;
  onCancelDownload: (downloadId: number) => void;
  onRetryDownload: (fileId: number) => void;
}

export function MessageList({
  timeline,
  pending,
  me,
  members,
  lang,
  files,
  onRetry,
  onDownload,
  onCancelDownload,
  onRetryDownload,
}: Props) {
  const t = useT();
  const listRef = useRef<HTMLDivElement>(null);
  const atBottom = useRef(true);
  const [newCount, setNewCount] = useState(0);

  const rows = useMemo(
    () => buildRows(timeline, pending, me, lang),
    [timeline, pending, me, lang],
  );

  const duplicateNicknames = useMemo(() => {
    const counts = new Map<string, number>();
    for (const member of Object.values(members)) {
      counts.set(member.nickname, (counts.get(member.nickname) ?? 0) + 1);
    }
    return new Set(
      Array.from(counts.entries())
        .filter(([, count]) => count > 1)
        .map(([nickname]) => nickname),
    );
  }, [members]);

  const scrollBehavior = (): ScrollBehavior =>
    window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";

  const onScroll = () => {
    const el = listRef.current;
    if (!el) return;
    atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < BOTTOM_SLACK;
    if (atBottom.current) setNewCount(0);
  };

  useLayoutEffect(() => {
    const el = listRef.current;
    if (!el) return;
    const lastRow = rows[rows.length - 1];
    const ownLast = lastRow?.kind === "pending";
    if (atBottom.current || ownLast) {
      el.scrollTo({ top: el.scrollHeight, behavior: scrollBehavior() });
      setNewCount(0);
    } else {
      setNewCount((n) => n + 1);
    }
    // Only react to new rows, not to their content.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rows.length]);

  const scrollToBottom = () => {
    const el = listRef.current;
    if (!el) return;
    el.scrollTo({ top: el.scrollHeight, behavior: scrollBehavior() });
    atBottom.current = true;
    setNewCount(0);
  };

  return (
    <div className="message-list-wrap">
      <div
        className="message-list"
        ref={listRef}
        onScroll={onScroll}
        role="log"
        aria-live="polite"
        aria-label={t("chat.title", { host: "" })}
      >
        {rows.map((row) => {
          if (row.kind === "date") {
            const label =
              row.label.kind === "today"
                ? t("chat.today")
                : row.label.kind === "yesterday"
                  ? t("chat.yesterday")
                  : row.label.text;
            return (
              <div className="date-separator" key={row.key}>
                <span>{label}</span>
              </div>
            );
          }
          if (row.kind === "system") {
            return <SystemLine key={row.key} item={row.item} />;
          }
          if (row.kind === "pending") {
            return <PendingBubble key={row.key} item={row.item} onRetry={onRetry} />;
          }
          return (
            <MessageBubble
              key={row.key}
              message={row.message}
              isOwn={row.isOwn}
              showAvatar={row.showAvatar}
              showName={row.showName}
              duplicateNickname={duplicateNicknames.has(row.message.fromNickname)}
              lang={lang}
              members={members}
              fileState={
                row.message.body.kind === "file"
                  ? files[row.message.body.fileId]
                  : undefined
              }
              onDownload={onDownload}
              onCancel={onCancelDownload}
              onRetry={onRetryDownload}
            />
          );
        })}
      </div>

      <div className="visually-hidden" aria-live="polite">
        {newCount > 0 ? t("chat.newMessages", { n: newCount }) : ""}
      </div>

      {newCount > 0 ? (
        <button type="button" className="new-pill" onClick={scrollToBottom}>
          <ArrowDown size={14} aria-hidden="true" />
          {t("chat.newMessages", { n: newCount })}
        </button>
      ) : null}
    </div>
  );
}
