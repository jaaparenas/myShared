---
name: chat-ui
description: How to build the myshared React + TypeScript chat UI - file structure, store/reducer rules, CSS token usage, components (bubbles, composer, emoji picker, file cards), auto-scroll, i18n and accessibility. Load for anything in app/src.
---

# Building the chat UI

Spec: `docs/UI.md` (screens, tokens, states, i18n table). Contract:
`docs/TAURI_BRIDGE.md` §5. This skill gives implementation patterns.

## Structure and rules

- React function components + hooks only. TypeScript `strict`. No `any`
  (use `unknown` + narrowing).
- One component per file in `src/components/` or `src/screens/`, named like the file.
- **Pure logic in `src/lib/` and `src/store/reducer.ts`** (unit-tested, no
  imports from `@tauri-apps/*`, no `Date.now()` in the reducer).
- Side effects (API calls, timers, plugin calls) live in components or
  `src/store/effects.ts`.
- Styling: plain CSS in `src/styles/`. Class names `kebab-case` with a
  component prefix (`.bubble`, `.bubble--own`, `.file-card__name`). Use only
  `var(--token)` colours from `tokens.css` — no hex colours in `.tsx` or other CSS files.
- Icons: `import { SendHorizontal, Smile } from "lucide-react"`; size 20 (header 22).
- Every visible string: `const t = useT(); t("composer.placeholder")`.

## Store wiring

```tsx
const StoreCtx = createContext<{ state: State; dispatch: Dispatch<Action>; stateRef: MutableRefObject<State> } | null>(null);

export function StoreProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, initialState);
  const stateRef = useRef(state);
  stateRef.current = state;
  useEffect(() => {
    let un: (() => void) | undefined;
    onRoomEvent((env) => dispatch({ type: "roomEvent", env })).then((f) => (un = f));
    return () => un?.();
  }, []);
  return <StoreCtx.Provider value={{ state, dispatch, stateRef }}>{children}</StoreCtx.Provider>;
}
```

## Sending a message

```ts
const id = newClientMsgId();
dispatch({ type: "localSendText", clientMsgId: id, text, ts: Date.now() });
setTimeout(() => dispatch({ type: "pendingTimeout", clientMsgId: id }), 10_000);
api.sendText(id, text).catch((e) => {
  dispatch({ type: "pendingTimeout", clientMsgId: id });
  if (isCommandError(e)) dispatch({ type: "toast", code: e.code });
});
```

## Auto-scroll pattern

```tsx
const listRef = useRef<HTMLDivElement>(null);
const atBottom = useRef(true);
const onScroll = () => {
  const el = listRef.current; if (!el) return;
  atBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
  if (atBottom.current) setNewCount(0);
};
useLayoutEffect(() => {
  const el = listRef.current; if (!el) return;
  if (atBottom.current || lastIsOwn) el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
  else setNewCount((n) => n + added);
}, [rows.length]);
```

## Textarea autosize

```ts
const el = ref.current; if (!el) return;
el.style.height = "auto";
el.style.height = Math.min(el.scrollHeight, LINE_HEIGHT * 6 + PADDING) + "px";
```

## Insert emoji at caret

```ts
const el = ref.current; if (!el) return;
const s = el.selectionStart ?? text.length; const e = el.selectionEnd ?? s;
const next = text.slice(0, s) + emoji + text.slice(e);
setText(next);
requestAnimationFrame(() => { el.focus(); el.setSelectionRange(s + emoji.length, s + emoji.length); });
```

## Enter to send

```ts
onKeyDown={(e) => {
  if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send(); }
}}
```

## Lists and keys

- Timeline rows key: `m-${message.id}` for messages, `s-${sysId}` for system
  lines, `p-${clientMsgId}` for pending, `d-${dayKey}` for date separators.
- Wrap `MessageBubble` and `FileCard` in `React.memo`.

## Accessibility checklist (every component)

- Icon-only buttons: `aria-label={t(...)}` and `title={t(...)}`.
- Buttons are `<button type="button">`, never clickable `<div>`s.
- Modals: `role="dialog" aria-modal="true" aria-labelledby=...`, Esc closes,
  focus trap, focus returns to the opener.
- Message list container: `role="log" aria-live="polite"`.
- Visible focus via `:focus-visible` (in `base.css`).

## You cannot see the screen

After implementing a component, re-read its section in `docs/UI.md` and check
every bullet against the code. List them in your reply as ✅/❌. Keep
`npm --prefix app run build` green; type errors are your main feedback.
