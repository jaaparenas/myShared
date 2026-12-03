---
name: testing
description: How to write, run and debug tests in myshared - Rust unit/integration tests with local iroh endpoints, adversarial raw clients, proptest, and vitest for the frontend. Load when adding or fixing tests.
---

# Testing in myshared

Plan: `docs/TESTING.md`. Full check: `./scripts/verify.sh` → `VERIFY OK`.

## Rust integration tests

- Location: `crates/core/tests/<area>.rs`, shared helpers in
  `crates/core/tests/common/mod.rs` (`mod common;` at the top of each test file).
- Runtime: `#[tokio::test(flavor = "multi_thread", worker_threads = 4)]`.
- Network: always `NetworkMode::Local { bind: "127.0.0.1:0".parse().unwrap() }`.
- Dirs: `let dir = tempfile::tempdir().unwrap();` — keep `dir` alive until the
  end of the test (dropping it deletes the folder).
- Waiting for events — never `sleep` and hope; use the helper:
  ```rust
  let ev = common::expect(&mut rx, "guest welcome", |e| matches!(e, RoomEvent::Welcome { .. })).await;
  ```
  `expect` has a 10 s timeout and prints the events it saw if it fails.
- End every test with `room.leave().await` for every room you created.
- Deterministic data: `common::write_random_file(dir, "a.bin", 5 * 1024 * 1024 + 123)`
  (seeded PRNG, no `rand` randomness in assertions).
- Compare files with `common::sha(path)` (BLAKE3), not by loading 64 MiB into a `Vec` twice.

## Flakiness rules

- Tests must pass 3 times in a row (`for i in 1 2 3; do cargo test -p myshared-core || break; done`).
- Don't assert on exact timing; assert on events and final state.
- Don't depend on event ordering between *different* members, only within one member's stream.
- If a test needs "after the first progress event", wait for that event with `expect`.

## Adversarial tests (`malicious.rs`)

Build a `RawClient` from public modules:

```rust
let ep = myshared_core::net::bind(&NetworkMode::Local { bind: "127.0.0.1:0".parse().unwrap() }).await.unwrap();
let ticket = myshared_core::Ticket::decode(&host_room.ticket()).unwrap();
let conn = ep.connect(ticket.addr().clone(), myshared_core::limits::ALPN).await.unwrap();
let (mut send, mut recv) = conn.open_bi().await.unwrap();
myshared_core::proto::frame::write_frame(&mut send, &ClientMsg::Join { version: 2, secret: *ticket.secret(), nickname: "evil".into() }).await.unwrap();
```

Then send crafted frames / streams and assert the host's behaviour (e.g. the
downloader gets `DownloadFailed { code: ErrorCode::Corrupted, .. }`).
For a raw oversize frame write the 4-byte length yourself with `send.write_all`.

## Property tests

```rust
proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn verify_roundtrip(size in 1usize..5_000_000, idx_seed in any::<u64>(), bit in any::<u32>()) { ... }
}
```

## Frontend tests (vitest)

- Files `app/src/**/*.test.ts`, environment `node`.
- Test **pure** modules only (reducer, lib helpers, i18n, emoji data). Pure
  modules must not import `@tauri-apps/*` (those need the Tauri runtime).
  Keep API calls in components/effects, not in the reducer.
- Example:
  ```ts
  import { describe, it, expect } from "vitest";
  import { reducer, initialState } from "./reducer";
  it("echo replaces pending", () => {
    let s = reducer(initialState, { type: "localSendText", clientMsgId: "a", text: "hi", ts: 1 });
    s = reducer(s, { type: "roomEvent", env: { room: 1, event: { type: "message", message: { /* ... */ clientMsgId: "a" } } } });
    expect(s.pending).toHaveLength(0);
  });
  ```
- Run: `npm --prefix app test` (all) or `npm --prefix app test -- reducer` (filter).
