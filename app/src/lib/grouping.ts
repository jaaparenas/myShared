// Timeline grouping and date separators (`docs/UI.md` §5.2). Pure helper.

import type { PendingItem, TimelineItem } from "../store/reducer";
import type { Message } from "../types";

const GROUP_MS = 5 * 60 * 1000;

export type DateLabel =
  | { kind: "today" }
  | { kind: "yesterday" }
  | { kind: "date"; text: string };

export type Row =
  | { kind: "date"; key: string; dayKey: string; label: DateLabel }
  | { kind: "system"; key: string; sysId: number; item: Extract<TimelineItem, { kind: "system" }> }
  | {
      kind: "message";
      key: string;
      message: Message;
      isOwn: boolean;
      showAvatar: boolean;
      showName: boolean;
      groupStart: boolean;
    }
  | { kind: "pending"; key: string; item: PendingItem };

export function dayKeyOf(ts: number): string {
  const d = new Date(ts);
  const month = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${month}-${day}`;
}

function labelFor(dayKey: string, ts: number, now: Date, lang: string): DateLabel {
  if (dayKey === dayKeyOf(now.getTime())) return { kind: "today" };
  const yesterday = new Date(now.getTime());
  yesterday.setDate(yesterday.getDate() - 1);
  if (dayKey === dayKeyOf(yesterday.getTime())) return { kind: "yesterday" };
  return {
    kind: "date",
    text: new Date(ts).toLocaleDateString(lang, {
      day: "numeric",
      month: "long",
      year: "numeric",
    }),
  };
}

function tsOf(item: TimelineItem): number {
  return item.kind === "message" ? item.message.ts : item.ts;
}

export function buildRows(
  timeline: TimelineItem[],
  pending: PendingItem[],
  me: number,
  lang: string,
  now: Date = new Date(),
): Row[] {
  const rows: Row[] = [];
  let lastDay: string | null = null;
  let previous: { from: number; ts: number } | null = null;

  const pushDate = (ts: number) => {
    const dayKey = dayKeyOf(ts);
    if (dayKey === lastDay) return;
    rows.push({
      kind: "date",
      key: `d-${dayKey}`,
      dayKey,
      label: labelFor(dayKey, ts, now, lang),
    });
    lastDay = dayKey;
    previous = null;
  };

  for (const item of timeline) {
    pushDate(tsOf(item));
    if (item.kind === "system") {
      rows.push({ kind: "system", key: `s-${item.sysId}`, sysId: item.sysId, item });
      previous = null;
      continue;
    }
    const message = item.message;
    const isOwn = message.from === me;
    const grouped =
      previous !== null &&
      previous.from === message.from &&
      message.ts >= previous.ts &&
      message.ts - previous.ts <= GROUP_MS;
    rows.push({
      kind: "message",
      key: `m-${message.id}`,
      message,
      isOwn,
      showAvatar: !isOwn && !grouped,
      showName: !isOwn && !grouped,
      groupStart: !grouped,
    });
    previous = { from: message.from, ts: message.ts };
  }

  for (const item of pending) {
    pushDate(item.ts);
    rows.push({ kind: "pending", key: `p-${item.clientMsgId}`, item });
    previous = { from: me, ts: item.ts };
  }

  return rows;
}
