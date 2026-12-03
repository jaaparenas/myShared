---
name: troubleshooting
description: Known build, test and runtime failures in myshared (Rust, iroh, tokio, Tauri, npm, Windows/macOS/Linux) with their fixes, plus a method for unknown errors. Load when something fails and the fix is not obvious.
---

# Troubleshooting

## Method for any error

1. Read the **first** error, not the last. Fix one error at a time.
2. Reproduce with the smallest command (one crate, one test file, one test name).
3. For API errors (`no method named`, `expected N arguments`, `cannot find type`):
   open the real source of the dependency version in use —
   `ls ~/.cargo/registry/src/*/ | grep <crate>` then read the file — or
   `app/node_modules/<pkg>/dist/*.d.ts` for JS. Do not guess.
4. Change one thing, re-run. After 3 failed attempts on the same error, STOP
   and report to the user with the exact output.

## Rust / cargo

| Symptom | Cause → Fix |
|---|---|
| `future cannot be sent between threads safely` | a `std::sync::MutexGuard` (or `Rc`, `RefCell`) is alive across `.await` → scope the guard in a block that ends before `.await` |
| `borrowed value does not live long enough` with `tokio::spawn` | spawned futures need `'static` → move owned clones (`Arc`, `String`) into the task |
| clippy `await_holding_lock` | same as above |
| test hangs forever | missing `finish()` on a stream; guest didn't write after `open_bi()`; a `oneshot::Sender` kept alive in a map; awaiting a channel whose sender you also hold. Add `tokio::time::timeout` around awaits in the test to find which one |
| `Address already in use` in tests | a test binds a fixed port → use `127.0.0.1:0` |
| `error 120: peer doesn't support any known protocol` | ALPN mismatch → both endpoints must register `limits::ALPN` and connect with it |
| CBOR `Semantic(None, "invalid type ...")` | struct/enum definitions differ from PROTOCOL §3 or a fixed array is not using `serdebytes::h32` |
| `cargo fmt --check` fails | run `cargo fmt --all` and commit |
| Windows: `Access is denied (os error 5)` on rename/delete | a handle (File, mmap) is still open → drop it first (skill `cross-platform`) |
| linker errors on Windows (`link.exe` not found) | Visual Studio Build Tools missing → ask the user to install "Desktop development with C++" |
| `failed to run custom build command for ring` on Windows | same as above (C compiler missing) |

## Tauri / frontend

| Symptom | Fix |
|---|---|
| compile error mentioning `frontendDist`/`dist` | `npm --prefix app run build` |
| `Port 1420 is already in use` | stop the other `vite`/`tauri dev` process |
| `Package webkit2gtk-4.1 was not found` | Linux packages missing (README) → ask user, needs sudo |
| `... not allowed. Permissions associated with this command: ...` | add that permission to `app/src-tauri/capabilities/default.json` |
| `invoke` error `missing required key clientMsgId` | JS arg keys must be camelCase |
| `Cannot find module '@tauri-apps/...'` in vitest | a pure module imports Tauri → move the call out of the tested module |
| TS `Property 'x' does not exist on type 'never'` in reducer switch | the `RoomEvent` union in `types.ts` doesn't match `EventDto`; re-sync with TAURI_BRIDGE §5 |
| blank window in `tauri dev` | check the devtools console (right click → Inspect, debug builds only); usually a runtime exception in `App.tsx` |
| emoji show as boxes on Linux | `fonts-noto-color-emoji` not installed (README) |
| `npx tauri icon` fails with SVG | export a 1024×1024 PNG and use it |

## npm

| Symptom | Fix |
|---|---|
| `npm ci` complains lockfile out of sync | run `npm install` in `app/` and commit `package-lock.json` |
| `ERESOLVE` peer dependency conflict | install the versions npm suggests; never use `--force` without telling the user |

## Git

| Symptom | Fix |
|---|---|
| `scripts/verify.sh: Permission denied` | `chmod +x scripts/verify.sh && git update-index --chmod=+x scripts/verify.sh` |
| huge diff of line endings | `.gitattributes` missing (see skill `cross-platform`) |
