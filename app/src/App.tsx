import { useCallback, useEffect, useRef, useState } from "react";

import { api } from "./api";
import { Toasts } from "./components/Toasts";
import { LangContext, detectLang, type Lang } from "./i18n";
import { ConnectingScreen } from "./screens/ConnectingScreen";
import { EndedScreen } from "./screens/EndedScreen";
import { WelcomeScreen, saveNickname } from "./screens/WelcomeScreen";
import { StoreProvider, useStore } from "./store/StoreContext";
import { isCommandError, type RoomInfo } from "./types";

function Shell() {
  const { state, dispatch } = useStore();
  const [lang, setLangState] = useState<Lang>(() => detectLang());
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

      {state.screen === "chat" ? (
        // The real chat screen arrives in T61.
        <div className="screen-center">
          <h2 className="screen-title">myshared</h2>
        </div>
      ) : null}

      {state.screen === "ended" ? (
        <EndedScreen
          reason={state.closedReason}
          onBack={() => dispatch({ type: "backToStart" })}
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
