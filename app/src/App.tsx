import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { api } from "./api";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { Toasts } from "./components/Toasts";
import { LangContext, detectLang, translate, type Lang } from "./i18n";
import { ChatScreen } from "./screens/ChatScreen";
import { ConnectingScreen } from "./screens/ConnectingScreen";
import { EndedScreen } from "./screens/EndedScreen";
import { WelcomeScreen, saveNickname } from "./screens/WelcomeScreen";
import { StoreProvider, useStore } from "./store/StoreContext";
import { isCommandError, type RoomInfo } from "./types";

function Shell() {
  const { state, dispatch, stateRef } = useStore();
  const [lang, setLangState] = useState<Lang>(() => detectLang());
  const [closeRequest, setCloseRequest] = useState(false);
  const cancelRef = useRef(false);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  useEffect(() => {
    void api
      .appInfo()
      .then((info) => dispatch({ type: "appInfo", info }))
      .catch(() => {
        // Without app_info the app still works with defaults.
      });
  }, [dispatch]);

  // Ask before closing the window while in a room (docs/UI.md §6).
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void getCurrentWindow()
      .onCloseRequested((event) => {
        if (stateRef.current.screen !== "chat") return;
        event.preventDefault();
        setCloseRequest(true);
      })
      .then((un) => {
        if (cancelled) un();
        else unlisten = un;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [stateRef]);

  const setLang = useCallback((next: Lang) => {
    try {
      localStorage.setItem("myshared.lang", next);
    } catch {
      // ignore storage errors
    }
    setLangState(next);
  }, []);

  const connect = useCallback(
    async (mode: "create" | "join", run: () => Promise<RoomInfo>) => {
      cancelRef.current = false;
      dispatch({ type: "connectStart", mode });
      try {
        const info = await run();
        if (cancelRef.current) {
          await api.leaveRoom().catch(() => undefined);
          return;
        }
        dispatch({ type: "roomInfo", info });
      } catch (e) {
        if (cancelRef.current) return;
        dispatch({
          type: "connectFailed",
          code: isCommandError(e) ? e.code : "Internal",
        });
      }
    },
    [dispatch],
  );

  const onCreate = useCallback(
    (nickname: string) => {
      saveNickname(nickname);
      void connect("create", () => api.createRoom(nickname));
    },
    [connect],
  );

  const onJoin = useCallback(
    (nickname: string, ticket: string) => {
      saveNickname(nickname);
      void connect("join", () => api.joinRoom(ticket, nickname));
    },
    [connect],
  );

  const onCancel = useCallback(() => {
    cancelRef.current = true;
    dispatch({ type: "connectCancelled" });
  }, [dispatch]);

  return (
    <LangContext.Provider value={lang}>
      {state.screen === "welcome" ? (
        <WelcomeScreen
          appInfo={state.appInfo}
          error={state.error}
          lang={lang}
          onLangChange={setLang}
          onCreate={onCreate}
          onJoin={onJoin}
          onDismissError={() => dispatch({ type: "dismissError" })}
        />
      ) : null}

      {state.screen === "connecting" ? (
        <ConnectingScreen mode={state.connecting} onCancel={onCancel} />
      ) : null}

      {state.screen === "chat" ? <ChatScreen /> : null}

      {state.screen === "ended" ? (
        <EndedScreen
          reason={state.closedReason}
          onBack={() => dispatch({ type: "backToStart" })}
        />
      ) : null}

      {closeRequest ? (
        <ConfirmDialog
          title={translate(
            lang,
            state.roomInfo?.isHost ? "confirm.closeRoomTitle" : "confirm.leaveTitle",
          )}
          body={translate(
            lang,
            state.roomInfo?.isHost ? "confirm.closeRoom" : "confirm.leave",
          )}
          onCancel={() => setCloseRequest(false)}
          onConfirm={() => {
            setCloseRequest(false);
            void (async () => {
              await api.leaveRoom().catch(() => undefined);
              await getCurrentWindow().destroy();
            })();
          }}
        />
      ) : null}

      <Toasts />
    </LangContext.Provider>
  );
}

export default function App() {
  return (
    <StoreProvider>
      <Shell />
    </StoreProvider>
  );
}
