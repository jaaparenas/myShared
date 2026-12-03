import type { AppInfo, ErrorCode, EventEnvelope, RoomInfo } from "../types";

export type Screen = "welcome" | "connecting" | "chat" | "ended";

export type Action =
  | { type: "appInfo"; info: AppInfo }
  | { type: "connectStart"; mode: "create" | "join" }
  | { type: "connectFailed"; code: ErrorCode }
  | { type: "connectCancelled" }
  | { type: "dismissError" }
  | { type: "roomInfo"; info: RoomInfo }
  | { type: "roomEvent"; env: EventEnvelope }
  | { type: "localSendText"; clientMsgId: string; text: string; ts: number }
  | { type: "pendingTimeout"; clientMsgId: string }
  | { type: "removePending"; clientMsgId: string }
  | {
      type: "localShareStart";
      items: { clientMsgId: string; name: string; size: number }[];
      ts: number;
    }
  | { type: "shareRejected"; clientMsgId: string; code: ErrorCode }
  | { type: "downloadRequested"; fileId: number; downloadId: number }
  | { type: "toast"; code: ErrorCode }
  | { type: "dismissToast"; id: number }
  | { type: "backToStart" };
