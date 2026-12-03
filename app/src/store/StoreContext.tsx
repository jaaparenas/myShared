import {
  createContext,
  useContext,
  useEffect,
  useReducer,
  useRef,
  type Dispatch,
  type MutableRefObject,
  type ReactNode,
} from "react";

import { api } from "../api";
import { onRoomEvent } from "../events";
import { newClientMsgId } from "../lib/ids";
import { isCommandError } from "../types";
import type { Action } from "./actions";
import { initialState, reducer, type State } from "./reducer";

interface StoreValue {
  state: State;
  dispatch: Dispatch<Action>;
  stateRef: MutableRefObject<State>;
}

const StoreContext = createContext<StoreValue | null>(null);

export function StoreProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, initialState);
  const stateRef = useRef(state);
  stateRef.current = state;

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void onRoomEvent((env) => dispatch({ type: "roomEvent", env })).then((un) => {
      if (cancelled) un();
      else unlisten = un;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  return (
    <StoreContext.Provider value={{ state, dispatch, stateRef }}>
      {children}
    </StoreContext.Provider>
  );
}

export function useStore(): StoreValue {
  const ctx = useContext(StoreContext);
  if (!ctx) throw new Error("useStore must be used inside <StoreProvider>");
  return ctx;
}

/**
 * Sends a text message: local echo first, then the bridge call. A pending
 * message that gets no echo within 10 s is marked as failed.
 */
export function useSendText() {
  const { dispatch } = useStore();
  return async (text: string): Promise<void> => {
    const trimmed = text.trim();
    if (!trimmed) return;
    const clientMsgId = newClientMsgId();
    dispatch({ type: "localSendText", clientMsgId, text: trimmed, ts: Date.now() });
    setTimeout(
      () => dispatch({ type: "pendingTimeout", clientMsgId }),
      10_000,
    );
    try {
      await api.sendText(clientMsgId, trimmed);
    } catch (e) {
      dispatch({ type: "pendingTimeout", clientMsgId });
      if (isCommandError(e)) dispatch({ type: "toast", code: e.code });
    }
  };
}
