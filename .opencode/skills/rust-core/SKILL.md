---
name: rust-core
description: Conventions and patterns for Rust code in crates/core and crates/cli of myshared (errors, async/tokio, actor hub, cancellation, disk I/O, clippy). Load before writing Rust.
---

# Rust conventions for myshared

## Errors

- Core public functions return `Result<T, CoreError>`; internal helpers may
  return `Result<T, ErrorCode>` or `ProtoError` and convert with `?` / `map_err`.
- Never use `anyhow` in `crates/core`. The CLI may use `anyhow`.
- Map I/O errors to `ErrorCode::Disk` only at API boundaries (`CoreError::code()` does it).
- Never `unwrap()`/`expect()` on network, file or user data. Use:
  ```rust
  let Some(x) = opt else { return Err(CoreError::Code(ErrorCode::Protocol)) };
  let arr: [u8; 8] = buf.get(0..8).and_then(|s| s.try_into().ok()).ok_or(ProtoError::BadChunkHeader("short"))?;
  let n: usize = usize::try_from(len_u64).map_err(|_| CoreError::Code(ErrorCode::FileTooLarge))?;
  ```
- `as` casts only when they cannot truncate (`u32 as u64`, `u8 as usize`). Otherwise `try_from`.

## Async rules (tokio)

1. Never hold a `std::sync::Mutex` guard across `.await`. Pattern:
   ```rust
   let target = { let g = self.map.lock().unwrap_or_else(|e| e.into_inner()); g.get(&id).cloned() };
   if let Some(t) = target { t.do_async().await; }
   ```
   (`unwrap_or_else(|e| e.into_inner())` recovers from poisoning instead of panicking.)
2. Disk I/O in async code: `tokio::task::spawn_blocking(move || { ... }).await` and
   handle the `JoinError` (`map_err(|_| CoreError::Code(ErrorCode::Internal))`).
3. Every network wait has a timeout:
   ```rust
   let frame = tokio::time::timeout(HANDSHAKE_TIMEOUT, read_frame::<ClientMsg>(&mut recv))
       .await
       .map_err(|_| CoreError::Code(ErrorCode::Timeout))??;
   ```
4. Channels: `mpsc::channel(N)` for network-fed data; use `try_send` from the
   hub (never `.send().await` in the hub). Ignore send errors to receivers that
   may be gone: `let _ = tx.send(ev);`.
5. Cancellation: one `tokio_util::sync::CancellationToken` per room; child
   tokens per download. Loops use:
   ```rust
   loop {
       tokio::select! {
           _ = cancel.cancelled() => break,
           msg = rx.recv() => { let Some(msg) = msg else { break }; handle(msg); }
       }
   }
   ```
6. Spawned tasks: store `JoinHandle`s in `RoomInner.tasks` and abort them on
   close, or make them select on the room token. No task may outlive the room.

## Actor pattern (the hub)

```rust
pub(crate) fn spawn_hub(state: HubState) -> (mpsc::Sender<HubCmd>, JoinHandle<()>) {
    let (tx, mut rx) = mpsc::channel::<HubCmd>(4096);
    let handle = tokio::spawn(async move {
        let mut st = state;
        while let Some(cmd) = rx.recv().await {
            let stop = st.handle(cmd);       // sync, no .await inside
            st.process_disconnects();        // deferred removals
            if stop { break; }
        }
    });
    (tx, handle)
}
```

`handle` is a `match` that calls one small method per command. Side effects
that need `.await` (disk reads, opening streams) are `tokio::spawn`ed and
report back with a new `HubCmd` (e.g. `DirectDone`).

## Code style

- Small functions (≤ 60 lines), files ≤ 500 lines.
- `pub(crate)` by default; `pub` only for the documented API.
- Comments only for non-obvious "why". `// SAFETY:` on every `unsafe`.
- Tracing: `tracing::info!(target: "myshared::hub", member = id, "joined")` —
  ids only, never text/nicknames/names/paths/tickets.
- Constants come from `crate::limits`, never magic numbers.

## Clippy quick fixes

| Lint | Fix |
|---|---|
| `needless_return` | drop `return` at the end |
| `too_many_arguments` | group args in a struct (`ServeCtx { ... }`) |
| `large_enum_variant` | `Box` the big variant field |
| `manual_div_ceil` | `a.div_ceil(b)` |
| `let_underscore_future` | `.await` it or `drop(tokio::spawn(...))` |
| `await_holding_lock` | see Async rule 1 |

## Tests

- Unit tests at the bottom of the module: `#[cfg(test)] mod tests { use super::*; ... }`.
- Async tests: `#[tokio::test(flavor = "multi_thread", worker_threads = 4)]`.
- Timer tests: `#[tokio::test(start_paused = true)]` + `tokio::time::advance(...)`.
- Tests may `unwrap()`.
