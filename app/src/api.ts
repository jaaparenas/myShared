import { invoke } from "@tauri-apps/api/core";

import type { AppInfo, LocalFileInfo, RoomInfo, ShareItem, ShareResult } from "./types";

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  createRoom: (nickname: string) => invoke<RoomInfo>("create_room", { nickname }),
  joinRoom: (ticket: string, nickname: string) =>
    invoke<RoomInfo>("join_room", { ticket, nickname }),
  leaveRoom: () => invoke<null>("leave_room"),
  sendText: (clientMsgId: string, text: string) =>
    invoke<null>("send_text", { clientMsgId, text }),
  setNickname: (nickname: string) => invoke<null>("set_nickname", { nickname }),
  inspectPaths: (paths: string[]) => invoke<LocalFileInfo[]>("inspect_paths", { paths }),
  shareFiles: (items: ShareItem[]) => invoke<ShareResult[]>("share_files", { items }),
  downloadFile: (fileId: number) => invoke<number>("download_file", { fileId }),
  cancelDownload: (downloadId: number) => invoke<null>("cancel_download", { downloadId }),
};
