# AGENTS.md — Instructions for coding agents (opencode)

You are working on **myshared v2**: a serverless, peer-to-peer desktop chat
with file sharing. One user hosts a temporary room and shares an invite code;
everyone chats and exchanges files through the host. When the host leaves,
everything disappears. Stack: **Rust (core, iroh networking) + Tauri v2 +
React/TypeScript (UI)**. Targets: Windows, macOS, Linux. License: MIT.

These rules apply to **every** session. Read them fully before doing anything.

---

## 1. Language

- Reply to the user in the language they write in (usually **Spanish**).
- Code, identifiers, comments, commit messages, docs in `docs/`: **English**.
- UI strings: through i18n (`app/src/i18n/en.ts` and `es.ts`), never hard-coded.

## 2. Where everything is

| What | Where |
|---|---|
| What to build (requirements, limits, errors) | `docs/SPEC.md` |
| How the code is organised (modules, APIs, concurrency) | `docs/ARCHITECTURE.md` |
| Network protocol (bytes, messages, Merkle, names, ticket) | `docs/PROTOCOL.md` |
| Rust ⇄ frontend contract + Tauri config files | `docs/TAURI_BRIDGE.md` |
| Screens, styles, store, i18n texts | `docs/UI.md` |
| Tests to write and how to run them | `docs/TESTING.md` |
| **Ordered task list (the plan)** | `docs/TASKS.md` |
| **What is done / what is next** | `docs/PROGRESS.md` |
| Why decisions were made | `docs/DECISIONS.md` |
| Old v1 spec (history only, do not implement) | `docs/archive/SPEC-v1.md` |
| Focused how-to guides | `.opencode/skills/*/SKILL.md` |

## 3. The workflow (always the same)

1. Open `docs/PROGRESS.md`. The next task is the **first unticked box**.
2. Open that task in `docs/TASKS.md` and follow "How to execute a task" at
   the top of that file **step by step**.
3. One task = one commit. Never work on two tasks at once. Never skip ahead.
4. A task is done only when `./scripts/verify.sh` (or
   `pwsh -File scripts/verify.ps1` on Windows) prints **`VERIFY OK`** (from
   T02 on), the box is ticked, the Log line is written, and the commit exists.
5. Slash commands that help: `/next` (do the next task), `/task T32` (do a
   specific task), `/verify`, `/review`, `/status`, `/fix`.

## 4. Skills — load them when the task says so (or when relevant)

| Skill id | Load when |
|---|---|
| `rust-core` | writing any Rust in `crates/core` or `crates/cli` |
| `iroh-networking` | endpoints, connections, streams, tickets |
| `protocol` | adding/changing messages, frames or chunk streams |
| `testing` | writing or debugging tests |
| `tauri-v2` | anything in `app/src-tauri`, plugins, permissions, config |
| `chat-ui` | anything in `app/src` (React, CSS, store, i18n) |
| `cross-platform` | paths, file names, scripts, OS differences |
| `release` | CI workflows, packaging, signing |
| `troubleshooting` | a build/test fails and the fix is not obvious |

## 5. Hard rules (never break them)

1. **Docs are the source of truth.** If the code you are about to write
   contradicts `docs/`, the docs win. If the docs are ambiguous or wrong,
   STOP and ask the user (write the question in `docs/PROGRESS.md` → "Open
   questions" too).
2. **Do not change contracts silently.** `docs/PROTOCOL.md` and
   `docs/TAURI_BRIDGE.md` are contracts: change them only when a task says so,
   and update both sides (Rust and TS) plus the doc in the same commit.
3. **No panics on input.** No `unwrap()`, `expect()`, `panic!`, indexing that
   can go out of bounds, or `as` casts that can truncate, on data that comes
   from the network, files or the user — in non-test code. Tests may unwrap.
4. **Bounded everything.** Size-check before allocating; bounded channels for
   network data; timeouts on every network wait (see `docs/SPEC.md` §8).
5. **Never hold a `std::sync::Mutex` guard across `.await`.**
6. **Privacy in logs.** Never log message text, nicknames, file names, paths,
   tickets or secrets at `info`/`warn`/`error`. Use ids.
7. **Never overwrite user files.** Downloads use `reserve_download_path` /
   `finalize_download` only.
8. **Do not weaken tests** to make them pass. Do not add `#[ignore]` unless
   the task says so. Fix the code instead.
9. **Dependencies:** only permissive licenses (MIT, Apache-2.0, BSD, ISC,
   Zlib, MPL-2.0, Unicode). Prefer what is already in the workspace. Ask
   before adding anything not mentioned in the docs.
10. **Git:** commit after each task with the message given in the task. Never
    `git push`, never force-push, never rewrite history, never commit
    `node_modules`, `target`, `dist`, `.env` or secrets.
11. **Do not run** `npm create`, `cargo generate` or other interactive
    scaffolders. Create files by hand as the docs show.
12. **No sudo/admin.** If a system package is missing, STOP and tell the user
    the exact command from the README.
13. **Comments:** use them sparingly; only explain non-obvious code (why, not
    what). Every `unsafe` block needs a `// SAFETY:` comment.
14. **Keep functions small** (≤ 60 lines when possible) and files focused
    (≤ 500 lines; split into modules when bigger).

## 6. Commands

```bash
# Full verification (must print VERIFY OK)
./scripts/verify.sh                    # Linux / macOS
pwsh -File scripts/verify.ps1          # Windows

# Rust
cargo build --workspace
cargo test -p myshared-core                          # core tests
cargo test -p myshared-core --test room_files        # one test file
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all

# CLI (headless client, from T40 on)
cargo run -p myshared-cli -- host --nick Ana --local 127.0.0.1:47001
cargo run -p myshared-cli -- join "<ticket>" --nick Luis --local

# Desktop app (from T50 on)
cd app
npm install                 # first time
npm run tauri dev           # run the app in development mode
npm run tauri build         # installers in ../target/release/bundle/
npm test                    # frontend unit tests
npm run lint                # TypeScript type-check
```

## 7. How to report back after a task

```
✅ T32 — Downloads (guest downloads a host-owned file)
Files: crates/core/src/files/download.rs (new), room/guest.rs, room/mod.rs, room/adapter.rs
Tests: +3 (host_file_to_guest, two_downloads_same_name_dont_overwrite, cancel_download_removes_part) — all pass
Verify: VERIFY OK
Commit: feat(core): verified downloads with retries
Notes: <anything the user should know, or "none">
Next: T33 — Host relay (guest → guest)
```

If you stopped: say **why**, paste the **exact** error, list what you tried,
and propose options.
