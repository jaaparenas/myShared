import { describe, expect, it } from "vitest";

import type { PendingItem, TimelineItem } from "../store/reducer";
import type { Message } from "../types";
import { buildRows } from "./grouping";

const NOW = new Date(2026, 4, 20, 12, 0, 0);
const at = (hours: number, minutes: number, day = 20) =>
  new Date(2026, 4, day, hours, minutes, 0).getTime();

const message = (id: number, from: number, ts: number): Message => ({
  id,
  from,
  fromNickname: from === 1 ? "Ana" : "Luis",
  ts,
  clientMsgId: null,
  body: { kind: "text", text: `m${id}` },
});

const item = (m: Message): TimelineItem => ({ kind: "message", message: m });

const system = (sysId: number, ts: number): TimelineItem => ({
  kind: "system",
  key: "system.joined",
  vars: { name: "Marta" },
  ts,
  sysId,
});

const pendingText = (clientMsgId: string, ts: number): PendingItem => ({
  kind: "text",
  clientMsgId,
  text: "pending",
  ts,
  status: "pending",
});

describe("buildRows", () => {
  it("groups the same sender within 5 minutes", () => {
    const rows = buildRows(
      [item(message(1, 2, at(12, 0))), item(message(2, 2, at(12, 3)))],
      [],
      1,
      "en",
      NOW,
    );
    const messages = rows.filter((r) => r.kind === "message");
    expect(messages).toHaveLength(2);
    expect(messages[0].kind === "message" && messages[0].showAvatar).toBe(true);
    expect(messages[1].kind === "message" && messages[1].showAvatar).toBe(false);
    expect(messages[1].kind === "message" && messages[1].groupStart).toBe(false);
  });

  it("splits groups after 6 minutes", () => {
    const rows = buildRows(
      [item(message(1, 2, at(12, 0))), item(message(2, 2, at(12, 6)))],
      [],
      1,
      "en",
      NOW,
    );
    const messages = rows.filter((r) => r.kind === "message");
    expect(messages[1].kind === "message" && messages[1].showAvatar).toBe(true);
  });

  it("splits groups when the sender changes", () => {
    const rows = buildRows(
      [item(message(1, 2, at(12, 0))), item(message(2, 3, at(12, 1)))],
      [],
      1,
      "en",
      NOW,
    );
    const messages = rows.filter((r) => r.kind === "message");
    expect(messages[1].kind === "message" && messages[1].showAvatar).toBe(true);
  });

  it("adds a date separator when the day changes", () => {
    const rows = buildRows(
      [item(message(1, 2, at(23, 50, 19))), item(message(2, 2, at(0, 5, 20)))],
      [],
      1,
      "en",
      NOW,
    );
    const dates = rows.filter((r) => r.kind === "date");
    expect(dates).toHaveLength(2);
    expect(dates[0].kind === "date" && dates[0].label.kind).toBe("yesterday");
    expect(dates[1].kind === "date" && dates[1].label.kind).toBe("today");
  });

  it("resets grouping across a system line", () => {
    const rows = buildRows(
      [
        item(message(1, 2, at(12, 0))),
        system(1, at(12, 1)),
        item(message(2, 2, at(12, 2))),
      ],
      [],
      1,
      "en",
      NOW,
    );
    const messages = rows.filter((r) => r.kind === "message");
    expect(messages[1].kind === "message" && messages[1].showAvatar).toBe(true);
  });

  it("puts pending items after confirmed ones", () => {
    const rows = buildRows(
      [item(message(1, 2, at(12, 0)))],
      [pendingText("cid-1", at(12, 1))],
      1,
      "en",
      NOW,
    );
    const last = rows[rows.length - 1];
    expect(last.kind).toBe("pending");
    expect(rows.filter((r) => r.kind === "date")).toHaveLength(1);
  });

  it("never shows an avatar for own messages", () => {
    const rows = buildRows(
      [item(message(1, 1, at(12, 0))), item(message(2, 1, at(12, 1)))],
      [],
      1,
      "en",
      NOW,
    );
    const messages = rows.filter((r) => r.kind === "message");
    expect(messages.every((r) => r.kind === "message" && !r.showAvatar)).toBe(true);
    expect(messages.every((r) => r.kind === "message" && r.isOwn)).toBe(true);
  });

  it("keeps a single separator for the same day", () => {
    const rows = buildRows(
      [item(message(1, 2, at(9, 0))), item(message(2, 2, at(10, 0)))],
      [],
      1,
      "en",
      NOW,
    );
    expect(rows.filter((r) => r.kind === "date")).toHaveLength(1);
  });
});
