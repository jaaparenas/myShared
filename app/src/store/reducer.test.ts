import { describe, expect, it } from "vitest";

import type { Action } from "./actions";
import { initialState, reducer, type State } from "./reducer";
import type {
  AppInfo,
  Body,
  EventEnvelope,
  Member,
  Message,
  RoomEvent,
  RoomInfo,
} from "../types";

const appInfo: AppInfo = {
  version: "2.0.0",
  defaultNickname: "ana",
  downloadDir: "/tmp/myshared",
};

const host: Member = { id: 1, nickname: "Ana", isHost: true, joinedAt: 1 };
const guest: Member = { id: 2, nickname: "Luis", isHost: false, joinedAt: 2 };

const roomInfo = (room = 1): RoomInfo => ({
  room,
  ticket: "myshared:v2:x",
  me: 2,
  isHost: false,
});

const welcome = (history: Message[] = [], goneFiles: number[] = []): RoomEvent => ({
  type: "welcome",
  you: 2,
  members: [host, guest],
  history,
  goneFiles,
});

const env = (room: number, event: RoomEvent): EventEnvelope => ({ room, event });

const msg = (
  id: number,
  from = 1,
  body: Body = { kind: "text", text: "hola" },
  clientMsgId: string | null = null,
): Message => ({
  id,
  from,
  fromNickname: from === 1 ? "Ana" : "Luis",
  ts: 1_000 + id,
  clientMsgId,
  body,
});

const text = (text: string): Body => ({ kind: "text", text });
const file = (fileId: number, name = "foto.jpg", size = 100): Body => ({
  kind: "file",
  fileId,
  name,
  size,
});

function run(state: State, ...actions: Action[]): State {
  return actions.reduce(reducer, state);
}

describe("reducer", () => {
  it("stores an early welcome and applies it when roomInfo arrives (rule 1)", () => {
    let state = run(initialState, { type: "connectStart", mode: "join" });
    state = reducer(state, { type: "roomEvent", env: env(1, welcome()) });
    expect(state.earlyWelcome).not.toBeNull();
    expect(state.screen).toBe("connecting");
    expect(state.welcome).toBeNull();

    state = reducer(state, { type: "roomInfo", info: roomInfo(1) });
    expect(state.earlyWelcome).toBeNull();
    expect(state.welcome).toEqual({ you: 2 });
    expect(state.screen).toBe("chat");
  });

  it("ignores envelopes from another room (rule 1)", () => {
    let state = run(
      initialState,
      { type: "appInfo", info: appInfo },
      { type: "roomInfo", info: roomInfo(2) },
      { type: "roomEvent", env: env(2, welcome()) },
    );
    const before = state;
    state = reducer(state, {
      type: "roomEvent",
      env: env(1, { type: "memberLeft", memberId: 1 }),
    });
    expect(state).toBe(before);
  });

  it("switches to chat when roomInfo and welcome exist (rule 2)", () => {
    const state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
    );
    expect(state.screen).toBe("chat");
  });

  it("welcome fills members, timeline, files and a system line (rule 3)", () => {
    const history = [msg(1, 1, text("hola")), msg(2, 1, file(7)), msg(3, 1, file(9))];
    const state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome(history, [9])) },
    );
    expect(Object.keys(state.members)).toEqual(["1", "2"]);
    expect(state.timeline.filter((i) => i.kind === "message")).toHaveLength(3);
    expect(state.files[7]).toEqual({ status: "available" });
    expect(state.files[9]).toEqual({ status: "gone" });
    const last = state.timeline[state.timeline.length - 1];
    expect(last?.kind).toBe("system");
    if (last?.kind === "system") {
      expect(last.vars.host).toBe("Ana");
      expect(last.key).toBe("system.welcome");
      expect(last.sysId).toBeGreaterThan(0);
    }
  });

  it("ignores duplicate message ids (rule 4)", () => {
    let state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      { type: "roomEvent", env: env(1, { type: "message", message: msg(5) }) },
    );
    const count = state.timeline.length;
    state = reducer(state, {
      type: "roomEvent",
      env: env(1, { type: "message", message: msg(5) }),
    });
    expect(state.timeline.length).toBe(count);
  });

  it("replaces the pending item on our own echo (rule 4)", () => {
    let state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      { type: "localSendText", clientMsgId: "cid-1", text: "hola", ts: 5 },
    );
    expect(state.pending).toHaveLength(1);
    state = reducer(state, {
      type: "roomEvent",
      env: env(1, { type: "message", message: msg(6, 2, text("hola"), "cid-1") }),
    });
    expect(state.pending).toHaveLength(0);
  });

  it("adds a system line when someone joins (rule 5)", () => {
    const state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      {
        type: "roomEvent",
        env: env(1, { type: "memberJoined", member: { ...guest, id: 3, nickname: "Marta" } }),
      },
    );
    expect(state.members[3].nickname).toBe("Marta");
    const last = state.timeline[state.timeline.length - 1];
    expect(last?.kind === "system" && last.vars.name).toBe("Marta");
  });

  it("keeps the nickname when someone leaves (rule 5)", () => {
    const state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      { type: "roomEvent", env: env(1, { type: "memberLeft", memberId: 1 }) },
    );
    expect(state.members[1]).toBeUndefined();
    const last = state.timeline[state.timeline.length - 1];
    expect(last?.kind === "system" && last.vars.name).toBe("Ana");
  });

  it("announces a nickname change (rule 5)", () => {
    const state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      {
        type: "roomEvent",
        env: env(1, {
          type: "memberUpdated",
          member: { ...guest, nickname: "Bea" },
          oldNickname: "Luis",
        }),
      },
    );
    expect(state.members[2].nickname).toBe("Bea");
    const last = state.timeline[state.timeline.length - 1];
    expect(last?.kind === "system" && last.vars.old).toBe("Luis");
    expect(last?.kind === "system" && last.vars.new).toBe("Bea");
  });

  it("marks a gone file but keeps finished downloads (rule 6)", () => {
    let state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome([msg(1, 1, file(7)), msg(2, 1, file(8))])) },
      {
        type: "roomEvent",
        env: env(1, { type: "downloadFinished", downloadId: 1, fileId: 8, path: "/tmp/8" }),
      },
    );
    state = reducer(state, {
      type: "roomEvent",
      env: env(1, { type: "fileGone", fileId: 7 }),
    });
    state = reducer(state, {
      type: "roomEvent",
      env: env(1, { type: "fileGone", fileId: 8 }),
    });
    expect(state.files[7]).toEqual({ status: "gone" });
    expect(state.files[8]).toEqual({ status: "done", path: "/tmp/8" });
  });

  it("marks a pending text as failed and shows a toast (rule 7)", () => {
    const state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      { type: "localSendText", clientMsgId: "cid-1", text: "hola", ts: 5 },
      {
        type: "roomEvent",
        env: env(1, { type: "actionFailed", code: "RateLimited", clientMsgId: "cid-1" }),
      },
    );
    expect(state.pending[0].status).toBe("failed");
    expect(state.toasts).toHaveLength(1);
    expect(state.toasts[0].code).toBe("RateLimited");
  });

  it("tracks share progress and failure (rule 8)", () => {
    const state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      {
        type: "localShareStart",
        items: [{ clientMsgId: "cid-f", name: "foto.jpg", size: 1000 }],
        ts: 1,
      },
      {
        type: "roomEvent",
        env: env(1, {
          type: "shareProgress",
          clientMsgId: "cid-f",
          hashedBytes: 400,
          totalBytes: 1000,
        }),
      },
    );
    expect(state.pending[0].kind === "file" && state.pending[0].hashed).toBe(400);
    const failed = reducer(state, {
      type: "roomEvent",
      env: env(1, { type: "shareFailed", clientMsgId: "cid-f", code: "FileChanged" }),
    });
    expect(failed.pending[0].kind === "file" && failed.pending[0].status).toBe("failed");
  });

  it("follows the download lifecycle (rule 9)", () => {
    const base = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome([msg(1, 1, file(7))])) },
      { type: "downloadRequested", fileId: 7, downloadId: 3 },
    );
    expect(base.files[7].status).toBe("downloading");
    expect(base.downloads[3]).toBe(7);

    const progress = reducer(base, {
      type: "roomEvent",
      env: env(1, {
        type: "downloadProgress",
        downloadId: 3,
        fileId: 7,
        doneBytes: 50,
        totalBytes: 100,
        bytesPerSec: 10,
      }),
    });
    expect(progress.files[7]).toEqual({
      status: "downloading",
      downloadId: 3,
      done: 50,
      total: 100,
      bps: 10,
    });

    const done = reducer(progress, {
      type: "roomEvent",
      env: env(1, { type: "downloadFinished", downloadId: 3, fileId: 7, path: "/tmp/x" }),
    });
    expect(done.files[7]).toEqual({ status: "done", path: "/tmp/x" });
    expect(done.downloads[3]).toBeUndefined();
  });

  it("handles download failure and cancellation (rule 9)", () => {
    const base = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome([msg(1, 1, file(7))])) },
    );
    const failed = reducer(base, {
      type: "roomEvent",
      env: env(1, {
        type: "downloadFailed",
        downloadId: 1,
        fileId: 7,
        code: "Corrupted",
      }),
    });
    expect(failed.files[7]).toEqual({ status: "failed", error: "Corrupted" });

    const cancelled = reducer(failed, {
      type: "roomEvent",
      env: env(1, { type: "downloadCancelled", downloadId: 1, fileId: 7 }),
    });
    expect(cancelled.files[7]).toEqual({ status: "available" });
  });

  it("resets to Welcome when we leave, keeping appInfo (rule 10)", () => {
    const state = run(
      initialState,
      { type: "appInfo", info: appInfo },
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      { type: "roomEvent", env: env(1, { type: "closed", reason: "youLeft" }) },
    );
    expect(state.screen).toBe("welcome");
    expect(state.roomInfo).toBeNull();
    expect(state.appInfo).toEqual(appInfo);
  });

  it("goes to the Ended screen when the host closes (rule 10)", () => {
    const state = run(
      initialState,
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      { type: "roomEvent", env: env(1, { type: "closed", reason: "hostClosed" }) },
    );
    expect(state.screen).toBe("ended");
    expect(state.closedReason).toBe("hostClosed");
  });

  it("fails a pending text only while it is still pending (rule 11)", () => {
    const pending = run(
      initialState,
      { type: "localSendText", clientMsgId: "cid-1", text: "hola", ts: 1 },
      { type: "pendingTimeout", clientMsgId: "cid-1" },
    );
    expect(pending.pending[0].status).toBe("failed");

    const alreadyFailed = run(
      pending,
      { type: "pendingTimeout", clientMsgId: "cid-1" },
    );
    expect(alreadyFailed.pending).toBe(pending.pending);
  });

  it("returns to the start but keeps appInfo (rule 12)", () => {
    const state = run(
      initialState,
      { type: "appInfo", info: appInfo },
      { type: "roomInfo", info: roomInfo(1) },
      { type: "roomEvent", env: env(1, welcome()) },
      { type: "backToStart" },
    );
    expect(state.screen).toBe("welcome");
    expect(state.timeline).toHaveLength(0);
    expect(state.appInfo).toEqual(appInfo);
  });

  it("marks a rejected share as failed with a toast", () => {
    const state = run(
      initialState,
      {
        type: "localShareStart",
        items: [{ clientMsgId: "cid-x", name: "a.bin", size: 3 }],
        ts: 1,
      },
      { type: "shareRejected", clientMsgId: "cid-x", code: "IsDirectory" },
    );
    const item = state.pending[0];
    expect(item.kind === "file" && item.status).toBe("failed");
    expect(item.kind === "file" && item.error).toBe("IsDirectory");
    expect(state.toasts).toHaveLength(1);
  });

  it("dismisses toasts by id", () => {
    const state = run(
      initialState,
      { type: "toast", code: "Disk" },
      { type: "toast", code: "Timeout" },
    );
    expect(state.toasts).toHaveLength(2);
    const id = state.toasts[0].id;
    const after = reducer(state, { type: "dismissToast", id });
    expect(after.toasts.map((t) => t.code)).toEqual(["Timeout"]);
  });

  it("removes a pending item on request", () => {
    const state = run(
      initialState,
      { type: "localSendText", clientMsgId: "cid-1", text: "hola", ts: 1 },
      { type: "removePending", clientMsgId: "cid-1" },
    );
    expect(state.pending).toHaveLength(0);
  });
});
