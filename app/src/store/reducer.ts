// Pure reducer for the chat store (`docs/UI.md` §8). No side effects here:
// every timestamp comes from the action or the event.

import type { Action, Screen } from "./actions";
import type {
  AppInfo,
  CloseReason,
  ErrorCode,
  EventEnvelope,
  Member,
  Message,
  RoomEvent,
  RoomInfo,
} from "../types";

export type TimelineItem =
  | { kind: "message"; message: Message }
  | { kind: "system"; key: string; vars: Record<string, string>; ts: number; sysId: number };

export type PendingItem =
  | { kind: "text"; clientMsgId: string; text: string; ts: number; status: "pending" | "failed" }
  | {
      kind: "file";
      clientMsgId: string;
      name: string;
      size: number;
      hashed: number;
      status: "preparing" | "failed";
      error: ErrorCode | null;
      ts: number;
    };

export type FileState =
  | { status: "available" }
  | { status: "downloading"; downloadId: number; done: number; total: number; bps: number }
  | { status: "done"; path: string }
  | { status: "failed"; error: ErrorCode }
  | { status: "gone" };

export interface State {
  screen: Screen;
  connecting: "create" | "join" | null;
  error: ErrorCode | null;
  appInfo: AppInfo | null;
  roomInfo: RoomInfo | null;
  welcome: { you: number } | null;
  members: Record<number, Member>;
  timeline: TimelineItem[];
  pending: PendingItem[];
  files: Record<number, FileState>;
  downloads: Record<number, number>;
  closedReason: CloseReason | null;
  earlyWelcome: EventEnvelope | null;
  sysSeq: number;
  toasts: { id: number; code: ErrorCode }[];
  toastSeq: number;
}

export const initialState: State = {
  screen: "welcome",
  connecting: null,
  error: null,
  appInfo: null,
  roomInfo: null,
  welcome: null,
  members: {},
  timeline: [],
  pending: [],
  files: {},
  downloads: {},
  closedReason: null,
  earlyWelcome: null,
  sysSeq: 0,
  toasts: [],
  toastSeq: 0,
};

function addSystem(
  state: State,
  key: string,
  vars: Record<string, string>,
  ts: number,
): State {
  const sysId = state.sysSeq + 1;
  const item: TimelineItem = { kind: "system", key, vars, ts, sysId };
  return { ...state, sysSeq: sysId, timeline: [...state.timeline, item] };
}

function itemTs(item: TimelineItem): number {
  return item.kind === "message" ? item.message.ts : item.ts;
}

/** Last known timestamp, so system lines never need `Date.now()`. */
function lastTs(state: State): number {
  for (let i = state.timeline.length - 1; i >= 0; i -= 1) {
    const item = state.timeline[i];
    const ts = itemTs(item);
    if (ts) return ts;
  }
  return 0;
}

function fileName(state: State, fileId: number): string {
  for (const item of state.timeline) {
    if (item.kind === "message" && item.message.body.kind === "file") {
      if (item.message.body.fileId === fileId) return item.message.body.name;
    }
  }
  return String(fileId);
}

function applyWelcome(state: State, ev: Extract<RoomEvent, { type: "welcome" }>): State {
  const members: Record<number, Member> = {};
  for (const m of ev.members) members[m.id] = m;

  const timeline: TimelineItem[] = [];
  const files: Record<number, FileState> = { ...state.files };
  for (const msg of ev.history) {
    timeline.push({ kind: "message", message: msg });
    if (msg.body.kind === "file") {
      const id = msg.body.fileId;
      if (ev.goneFiles.includes(id)) files[id] = { status: "gone" };
      else if (!files[id]) files[id] = { status: "available" };
    }
  }

  const host = ev.members.find((m) => m.isHost);
  const isHost = state.roomInfo?.isHost ?? false;
  let next: State = {
    ...state,
    welcome: { you: ev.you },
    members,
    timeline,
    files,
    error: null,
  };
  next = addSystem(
    next,
    isHost ? "system.created" : "system.welcome",
    isHost ? {} : { host: host?.nickname ?? "" },
    timeline.length > 0 ? itemTs(timeline[timeline.length - 1]) : 0,
  );
  if (next.roomInfo) next = { ...next, screen: "chat" };
  return next;
}

function applyEvent(state: State, ev: RoomEvent): State {
  switch (ev.type) {
    case "welcome":
      return applyWelcome(state, ev);

    case "message": {
      const msg = ev.message;
      const duplicate = state.timeline.some(
        (item) => item.kind === "message" && item.message.id === msg.id,
      );
      if (duplicate) return state;
      const me = state.welcome?.you;
      let pending = state.pending;
      if (msg.from === me && msg.clientMsgId) {
        pending = pending.filter((p) => p.clientMsgId !== msg.clientMsgId);
      }
      const files = { ...state.files };
      if (msg.body.kind === "file" && !files[msg.body.fileId]) {
        files[msg.body.fileId] = { status: "available" };
      }
      return {
        ...state,
        pending,
        files,
        timeline: [...state.timeline, { kind: "message", message: msg }],
      };
    }

    case "memberJoined": {
      const members = { ...state.members, [ev.member.id]: ev.member };
      return addSystem(
        { ...state, members },
        "system.joined",
        { name: ev.member.nickname },
        ev.member.joinedAt,
      );
    }

    case "memberLeft": {
      const leaving = state.members[ev.memberId];
      const members = { ...state.members };
      delete members[ev.memberId];
      const before = { ...state, members };
      return addSystem(
        before,
        "system.left",
        { name: leaving?.nickname ?? `#${ev.memberId}` },
        lastTs(state),
      );
    }

    case "memberUpdated": {
      const members = { ...state.members, [ev.member.id]: ev.member };
      return addSystem(
        { ...state, members },
        "system.renamed",
        { old: ev.oldNickname, new: ev.member.nickname },
        lastTs(state),
      );
    }

    case "fileGone": {
      const current = state.files[ev.fileId];
      const files = { ...state.files };
      if (current?.status !== "done") files[ev.fileId] = { status: "gone" };
      const withFiles = { ...state, files };
      return addSystem(
        withFiles,
        "system.fileGone",
        { file: fileName(state, ev.fileId) },
        lastTs(state),
      );
    }

    case "actionFailed": {
      const pending = state.pending.map((p) =>
        ev.clientMsgId && p.clientMsgId === ev.clientMsgId && p.kind === "text"
          ? { ...p, status: "failed" as const }
          : p,
      );
      const toastSeq = state.toastSeq + 1;
      return {
        ...state,
        pending,
        toastSeq,
        toasts: [...state.toasts, { id: toastSeq, code: ev.code }],
      };
    }

    case "shareProgress": {
      const pending = state.pending.map((p) =>
        p.kind === "file" && p.clientMsgId === ev.clientMsgId
          ? { ...p, hashed: ev.hashedBytes }
          : p,
      );
      return { ...state, pending };
    }

    case "shareFailed": {
      const pending = state.pending.map((p) =>
        p.kind === "file" && p.clientMsgId === ev.clientMsgId
          ? { ...p, status: "failed" as const, error: ev.code }
          : p,
      );
      return { ...state, pending };
    }

    case "downloadStarted": {
      const files: Record<number, FileState> = {
        ...state.files,
        [ev.fileId]: {
          status: "downloading",
          downloadId: ev.downloadId,
          done: 0,
          total: 0,
          bps: 0,
        },
      };
      return {
        ...state,
        files,
        downloads: { ...state.downloads, [ev.downloadId]: ev.fileId },
      };
    }

    case "downloadProgress": {
      const current = state.files[ev.fileId];
      const base =
        current?.status === "downloading"
          ? current
          : { status: "downloading" as const, downloadId: ev.downloadId, done: 0, total: 0, bps: 0 };
      return {
        ...state,
        files: {
          ...state.files,
          [ev.fileId]: {
            ...base,
            status: "downloading",
            downloadId: ev.downloadId,
            done: ev.doneBytes,
            total: ev.totalBytes,
            bps: ev.bytesPerSec,
          },
        },
      };
    }

    case "downloadFinished": {
      const downloads = { ...state.downloads };
      delete downloads[ev.downloadId];
      return {
        ...state,
        downloads,
        files: { ...state.files, [ev.fileId]: { status: "done", path: ev.path } },
      };
    }

    case "downloadFailed": {
      const downloads = { ...state.downloads };
      delete downloads[ev.downloadId];
      return {
        ...state,
        downloads,
        files: {
          ...state.files,
          [ev.fileId]: { status: "failed", error: ev.code },
        },
      };
    }

    case "downloadCancelled": {
      const downloads = { ...state.downloads };
      delete downloads[ev.downloadId];
      return {
        ...state,
        downloads,
        files: { ...state.files, [ev.fileId]: { status: "available" } },
      };
    }

    case "closed": {
      if (ev.reason === "youLeft") {
        return { ...initialState, appInfo: state.appInfo };
      }
      return { ...state, screen: "ended", closedReason: ev.reason };
    }

    default:
      return state;
  }
}

export function reducer(state: State, action: Action): State {
  switch (action.type) {
    case "appInfo":
      return { ...state, appInfo: action.info };

    case "connectStart":
      return {
        ...state,
        screen: "connecting",
        connecting: action.mode,
        error: null,
      };

    case "connectFailed":
      return { ...state, screen: "welcome", connecting: null, error: action.code };

    case "connectCancelled":
      return { ...state, screen: "welcome", connecting: null };

    case "dismissError":
      return { ...state, error: null };

    case "roomInfo": {
      const info: RoomInfo = action.info;
      let next: State = {
        ...state,
        roomInfo: info,
        connecting: null,
        error: null,
      };
      if (state.earlyWelcome && state.earlyWelcome.room === info.room) {
        next = applyEvent({ ...next, earlyWelcome: null }, state.earlyWelcome.event);
        next = { ...next, earlyWelcome: null };
      }
      if (next.welcome) next = { ...next, screen: "chat" };
      return next;
    }

    case "roomEvent": {
      const env = action.env;
      if (!state.roomInfo) {
        if (state.screen === "connecting" && env.event.type === "welcome") {
          return { ...state, earlyWelcome: env };
        }
        return state;
      }
      if (env.room !== state.roomInfo.room) return state;
      return applyEvent(state, env.event);
    }

    case "localSendText": {
      const item: PendingItem = {
        kind: "text",
        clientMsgId: action.clientMsgId,
        text: action.text,
        ts: action.ts,
        status: "pending",
      };
      return { ...state, pending: [...state.pending, item] };
    }

    case "pendingTimeout": {
      let changed = false;
      const pending = state.pending.map((p) => {
        if (p.kind === "text" && p.clientMsgId === action.clientMsgId && p.status === "pending") {
          changed = true;
          return { ...p, status: "failed" as const };
        }
        return p;
      });
      return changed ? { ...state, pending } : state;
    }

    case "removePending":
      return {
        ...state,
        pending: state.pending.filter((p) => p.clientMsgId !== action.clientMsgId),
      };

    case "localShareStart": {
      const items: PendingItem[] = action.items.map((item) => ({
        kind: "file" as const,
        clientMsgId: item.clientMsgId,
        name: item.name,
        size: item.size,
        hashed: 0,
        status: "preparing" as const,
        error: null,
        ts: action.ts,
      }));
      return { ...state, pending: [...state.pending, ...items] };
    }

    case "shareRejected": {
      const pending = state.pending.map((p) =>
        p.kind === "file" && p.clientMsgId === action.clientMsgId
          ? { ...p, status: "failed" as const, error: action.code }
          : p,
      );
      const toastSeq = state.toastSeq + 1;
      return {
        ...state,
        pending,
        toastSeq,
        toasts: [...state.toasts, { id: toastSeq, code: action.code }],
      };
    }

    case "downloadRequested": {
      return {
        ...state,
        files: {
          ...state.files,
          [action.fileId]: {
            status: "downloading",
            downloadId: action.downloadId,
            done: 0,
            total: 0,
            bps: 0,
          },
        },
        downloads: { ...state.downloads, [action.downloadId]: action.fileId },
      };
    }

    case "toast": {
      const toastSeq = state.toastSeq + 1;
      return {
        ...state,
        toastSeq,
        toasts: [...state.toasts, { id: toastSeq, code: action.code }],
      };
    }

    case "dismissToast":
      return { ...state, toasts: state.toasts.filter((t) => t.id !== action.id) };

    case "backToStart":
      return { ...initialState, appInfo: state.appInfo };

    default:
      return state;
  }
}
