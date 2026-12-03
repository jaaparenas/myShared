---
name: protocol
description: How to implement, extend or debug the myshared v2 wire protocol (CBOR frames, ClientMsg/ServerMsg, chunk streams, validation, compatibility). Load when touching crates/core/src/proto or message handling.
---

# Working with the myshared protocol

Source of truth: `docs/PROTOCOL.md`. Code: `crates/core/src/proto/`.

## Golden rules

1. The enums `ClientMsg` and `ServerMsg` are a **contract** between builds.
   Never rename, reorder or remove variants/fields. Adding a new variant or
   field requires: updating `docs/PROTOCOL.md` first, asking the user, and
   (for fields) `#[serde(default)]` so older peers still decode.
2. Every incoming message is validated **before** use (PROTOCOL §3.1). If
   validation fails, follow the table's "On failure" column exactly.
3. Sizes are checked before allocation: frame length ≤ `MAX_CONTROL_FRAME`,
   `proof_len` ≤ `MAX_PROOF_LEN`, chunk data length computed from the known
   `FileMeta`, never from the peer.
4. Chunk position is derived from the index (`merkle::verify_chunk`); never
   accept direction bits from the peer.

## Adding handling for a message (checklist)

- [ ] Variant exists in `proto/messages.rs` exactly as in PROTOCOL §3.
- [ ] Hub (`room/hub.rs`) has a `match` arm calling a small helper method.
- [ ] Validation per PROTOCOL §3.1, rate limit if listed.
- [ ] Response/broadcast uses `send_to` (never awaits).
- [ ] Adapter (`room/adapter.rs`) converts the resulting `ServerMsg` into a `RoomEvent` if the UI needs it.
- [ ] Bridge `EventDto` and TS `RoomEvent` updated if a new event appears (contract change → ask first).
- [ ] Roundtrip test in `proto::frame` tests includes the variant.
- [ ] Integration test covering the behaviour.

## Frame helpers

```rust
write_frame(&mut send, &ServerMsg::Message { msg }).await?;
match read_frame::<_, ClientMsg>(&mut recv).await? {
    None => { /* clean EOF: peer finished */ }
    Some(ClientMsg::SendText { client_msg_id, text }) => { ... }
    Some(other) => { ... }
}
```

(Adjust the generic parameter order to the signature you implemented.)

## Chunk stream helpers

```rust
// sender side
let hdr = encode_header(stream_id, index, &proof);
let mut s = conn.open_uni().await?;
s.write_all(&hdr).await?; s.write_all(&data).await?; let _ = s.finish();

// receiver side
let h = read_header(&mut r).await?;                    // validates kind + proof_len
let (expected_index, len) = registry.lookup_len(h.id).ok_or(...)?;
if h.index != expected_index { let _ = r.stop(0u32.into()); return; }
let mut data = vec![0u8; len]; r.read_exact(&mut data).await?;
```

## Debugging tips

- `RUST_LOG=myshared=debug cargo test -p myshared-core --test room_files -- --nocapture`
- A test that hangs usually means: a stream was not `finish()`ed, the guest
  did not write after `open_bi()`, a `oneshot` sender was dropped without
  sending, or a task waits on a channel whose sender is kept alive by itself.
- CBOR decode errors between two builds usually mean the enums diverged from
  PROTOCOL §3 — diff them against the doc.
