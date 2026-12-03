import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type { EventEnvelope } from "./types";

export function onRoomEvent(cb: (env: EventEnvelope) => void): Promise<UnlistenFn> {
  return listen<EventEnvelope>("room://event", (e) => cb(e.payload));
}
