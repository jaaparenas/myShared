// Types mirror of the Rust DTOs (`docs/TAURI_BRIDGE.md` §5). Keep in sync.

export type ErrorCode =
  | "BadTicket"
  | "UnsupportedVersion"
  | "ConnectFailed"
  | "BadSecret"
  | "RoomFull"
  | "BadNickname"
  | "Timeout"
  | "RateLimited"
  | "TextTooLong"
  | "FileEmpty"
  | "IsDirectory"
  | "FileTooLarge"
  | "FileGone"
  | "FileChanged"
  | "Corrupted"
  | "Disk"
  | "NotInRoom"
  | "Protocol"
  | "Internal";

export interface AppInfo {
  version: string;
  defaultNickname: string;
  downloadDir: string;
}
export interface RoomInfo {
  room: number;
  ticket: string;
  me: number;
  isHost: boolean;
}
export interface Member {
  id: number;
  nickname: string;
  isHost: boolean;
  joinedAt: number;
}

export type Body =
  | { kind: "text"; text: string }
  | { kind: "file"; fileId: number; name: string; size: number };

export interface Message {
  id: number;
  from: number;
  fromNickname: string;
  ts: number;
  clientMsgId: string | null;
  body: Body;
}

export type CloseReason = "youLeft" | "hostClosed" | "connectionLost" | "disconnected";

export type RoomEvent =
  | { type: "welcome"; you: number; members: Member[]; history: Message[]; goneFiles: number[] }
  | { type: "message"; message: Message }
  | { type: "memberJoined"; member: Member }
  | { type: "memberLeft"; memberId: number }
  | { type: "memberUpdated"; member: Member; oldNickname: string }
  | { type: "fileGone"; fileId: number }
  | { type: "actionFailed"; code: ErrorCode; clientMsgId: string | null }
  | { type: "shareProgress"; clientMsgId: string; hashedBytes: number; totalBytes: number }
  | { type: "shareFailed"; clientMsgId: string; code: ErrorCode }
  | { type: "downloadStarted"; downloadId: number; fileId: number; path: string }
  | {
      type: "downloadProgress";
      downloadId: number;
      fileId: number;
      doneBytes: number;
      totalBytes: number;
      bytesPerSec: number;
    }
  | { type: "downloadFinished"; downloadId: number; fileId: number; path: string }
  | { type: "downloadFailed"; downloadId: number; fileId: number; code: ErrorCode }
  | { type: "downloadCancelled"; downloadId: number; fileId: number }
  | { type: "closed"; reason: CloseReason };

export interface EventEnvelope {
  room: number;
  event: RoomEvent;
}

export interface ShareItem {
  clientMsgId: string;
  path: string;
}
export interface ShareResult {
  clientMsgId: string;
  error: ErrorCode | null;
}
export interface LocalFileInfo {
  path: string;
  name: string;
  size: number;
  isDir: boolean;
}

export interface CommandError {
  code: ErrorCode;
  message: string;
}

export function isCommandError(e: unknown): e is CommandError {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}
