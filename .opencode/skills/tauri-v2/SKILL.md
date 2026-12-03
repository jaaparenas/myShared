---
name: tauri-v2
description: Tauri v2 guide for the myshared desktop app - project layout, commands, state, events, plugins (dialog, opener, clipboard), capabilities/permissions, drag-and-drop, window close, asset protocol, dev/build commands and common errors. Load for anything in app/src-tauri or plugin usage.
---

# Tauri v2 in myshared

Contract: `docs/TAURI_BRIDGE.md` (exact files and types). This skill explains
how Tauri works so you can implement it correctly.

## Layout and build

- `app/` = frontend (Vite dev server on port 1420), `app/src-tauri/` = Rust crate
  `myshared-app` (lib `myshared_app_lib`), member of the root Cargo workspace.
  Build output goes to the workspace `target/` (installers in
  `target/release/bundle/`).
- `npm run tauri dev` → runs `beforeDevCommand` (`npm run dev`), compiles Rust,
  opens the window with hot reload.
- `npm run tauri build` → `npm run build` then release build + installers.
  `npm run tauri build -- --debug --no-bundle` compiles a debug binary without
  installers (fast check that everything links).
- `tauri::generate_context!()` reads `tauri.conf.json` **at compile time** and
  requires `frontendDist` (`app/dist`) to exist → run `npm --prefix app run build`
  before `cargo build/clippy/test` of the workspace. `scripts/verify.sh` does it.

## Commands

```rust
#[tauri::command]
pub async fn send_text(
    state: tauri::State<'_, AppState>,
    client_msg_id: String,          // JS sends { clientMsgId } (auto camelCase → snake_case)
    text: String,
) -> Result<(), CommandError> { ... }
```

- Async commands that borrow (`State<'_, T>`) **must return `Result`**.
- The error type must implement `serde::Serialize` (our `CommandError`).
- The returned future must be `Send`: don't hold `std::sync::MutexGuard`
  across `.await`; clone what you need out of the lock first.
- Register every command in `tauri::generate_handler![...]` in `lib.rs`.
- JS: `invoke<T>("send_text", { clientMsgId, text })`; rejections receive the
  serialized `CommandError` object.

## State

`.manage(AppState::default())` once; access with `tauri::State<'_, AppState>`
in commands or `app.state::<AppState>()` (needs `use tauri::Manager;`).
Use `tokio::sync::Mutex` when the lock is held across `.await`.

## Events (Rust → JS)

```rust
use tauri::Emitter;
app.emit("room://event", payload)?;   // payload: Serialize + Clone
```

JS: `listen<EventEnvelope>("room://event", (e) => ...)` from `@tauri-apps/api/event`.
Register listeners once at startup; keep the `UnlistenFn` and call it on unmount.

## Paths

```rust
use tauri::Manager;
app.path().download_dir()?   // e.g. C:\Users\x\Downloads, ~/Downloads
app.path().app_cache_dir()?  // per-app cache dir
```

## Plugins (Rust init + JS import + permission)

| Plugin | Rust | JS | Permission in capabilities/default.json |
|---|---|---|---|
| dialog | `.plugin(tauri_plugin_dialog::init())` | `import { open } from "@tauri-apps/plugin-dialog"` | `dialog:default` |
| opener | `.plugin(tauri_plugin_opener::init())` | `import { openUrl, openPath, revealItemInDir } from "@tauri-apps/plugin-opener"` | `opener:default` + `opener:allow-open-path` with path scope |
| clipboard | `.plugin(tauri_plugin_clipboard_manager::init())` | `import { writeText } from "@tauri-apps/plugin-clipboard-manager"` | `clipboard-manager:allow-write-text` |

Rust crates: `tauri-plugin-dialog = "2"`, `tauri-plugin-opener = "2"`,
`tauri-plugin-clipboard-manager = "2"`. npm packages with the same names under `@tauri-apps/`.

## Permissions (capabilities)

- File: `app/src-tauri/capabilities/default.json`, applies to window `main`.
- Runtime error like `dialog.open not allowed` / `Command plugin:opener|open_path not allowed by ACL`
  → add the permission (or widen the scope) in that file. Scope variables:
  `$DOWNLOAD`, `$HOME`, `$APPCACHE`, …
- After editing capabilities, rebuild (they are compiled in).
- `core:window:allow-destroy` is needed so `getCurrentWindow().destroy()` works
  after `onCloseRequested` prevented the default close.

## Drag and drop

```ts
import { getCurrentWebview } from "@tauri-apps/api/webview";
const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
  const p = event.payload;           // p.type: "enter" | "over" | "drop" | "leave"
  if (p.type === "drop") share(p.paths);   // absolute paths (string[])
});
```

Requires `"dragDropEnabled": true` on the window (default). With it enabled,
HTML5 `ondrop` does not receive files — use the Tauri event only.

## Window close confirmation

```ts
import { getCurrentWindow } from "@tauri-apps/api/window";
await getCurrentWindow().onCloseRequested(async (event) => {
  if (!inRoom()) return;               // let it close
  event.preventDefault();
  if (await confirmLeave()) { await api.leaveRoom(); await getCurrentWindow().destroy(); }
});
```

Rust side also calls `leave_current()` on `RunEvent::Exit` (best effort).

## Images from disk (thumbnails)

```ts
import { convertFileSrc } from "@tauri-apps/api/core";
<img src={convertFileSrc(path)} />
```

Needs: Cargo feature `tauri = { features = ["protocol-asset"] }`,
`app.security.assetProtocol.enable = true` with scope `$DOWNLOAD/myshared/**`,
and CSP `img-src 'self' asset: http://asset.localhost`. All already in TAURI_BRIDGE §7.

## Common errors

| Error | Fix |
|---|---|
| `frontendDist ... does not exist` / `asset not found` at compile time | `npm --prefix app run build` first |
| `Port 1420 is already in use` | another dev server running; stop it (`strictPort` is intentional) |
| `the trait Send is not implemented` in a command | a `MutexGuard`/`Rc` lives across `.await`; restructure |
| `invoke` rejects with "command X not found" | not listed in `generate_handler!` or name mismatch |
| `missing field clientMsgId` / args mismatch | JS must use camelCase keys; Rust snake_case params |
| Linux: `webkit2gtk-4.1` / `javascriptcoregtk` not found | system packages missing → README Linux prerequisites (needs sudo → ask the user) |
| Windows: `link.exe not found` | Visual Studio Build Tools "Desktop development with C++" missing → ask the user |
| Identifier warning ending in `.app` | identifier is `io.github.myshared.desktop`; don't change it |
| Icons missing at build | run `npx tauri icon ../assets/icon.svg` in `app/` |
