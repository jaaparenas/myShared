---
name: iroh-networking
description: Verified iroh 1.5 API cheat sheet for myshared - binding endpoints, connecting, accepting, bidirectional and unidirectional QUIC streams, closing, tickets and local test mode. Load for any networking code.
---

# iroh 1.5 for myshared

The workspace uses `iroh = { version = "1.5", features = ["tls-ring"] }`
(QUIC implementation crate: `noq` 1.5). Every API below was checked against
the sources in `~/.cargo/registry/src/*/iroh-1.5.0/` and `noq-1.5.0/`.
**If you need anything else, read those sources — do not guess.**

## Endpoints

```rust
use iroh::endpoint::{presets, Builder, Endpoint, QuicTransportConfig};
use iroh::{EndpointAddr, SecretKey};

// Public internet (relays + discovery):
let ep = Endpoint::builder(presets::N0)
    .alpns(vec![ALPN.to_vec()])
    .transport_config(QuicTransportConfig::builder().max_concurrent_uni_streams(256u32.into()).build())
    .bind().await?;
let _ = tokio::time::timeout(Duration::from_secs(10), ep.online()).await; // wait for relay/addr

// Local only (tests, LAN): no relay, no discovery
let ep = Builder::empty()
    .crypto_provider(iroh::tls::default_provider())
    .alpns(vec![ALPN.to_vec()])
    .bind_addr("127.0.0.1:0".parse::<SocketAddr>()?)?
    .bind().await?;

ep.id()               // EndpointId (public key)
ep.addr()             // EndpointAddr (id + known addrs + relay)
ep.bound_sockets()    // Vec<SocketAddr> actually bound
ep.close().await      // graceful close of everything
EndpointAddr::new(ep.id()).with_ip_addr(sock)   // build an address manually
SecretKey::generate().public()                  // random key (tests)
```

- Register **only** `myshared/2` as ALPN on both host and guest endpoints.
  (v1 bug: the room used an ALPN the endpoint did not register → TLS error 120
  "peer doesn't support any known protocol".)

## Host: accepting

```rust
while let Some(incoming) = ep.accept().await {
    tokio::spawn(async move {
        let Ok(Ok(conn)) = tokio::time::timeout(HANDSHAKE_TIMEOUT, incoming).await else { return };
        // conn: iroh::endpoint::Connection
        let (send, recv) = conn.accept_bi().await?;   // guest's control stream
        // ...
    });
}
```

Never `.await` the `incoming` handshake inside the accept loop itself — one
slow peer would block everyone.

## Guest: connecting

```rust
let conn = tokio::time::timeout(Duration::from_secs(20), ep.connect(ticket.addr().clone(), ALPN))
    .await.map_err(|_| ErrorCode::ConnectFailed)?.map_err(|_| ErrorCode::ConnectFailed)?;
let (mut send, mut recv) = conn.open_bi().await?;
write_frame(&mut send, &ClientMsg::Join { .. }).await?;   // write immediately!
```

A newly opened stream is **not visible to the peer until you write to it**.
The guest must write `Join` right away, otherwise the host's `accept_bi()`
never returns.

## Streams

```rust
// Unidirectional (chunk data)
let mut s = conn.open_uni().await?;            // SendStream
s.write_all(&header).await?; s.write_all(&data).await?;
s.finish()?;                                    // REQUIRED, otherwise the reader waits forever

let mut r = conn.accept_uni().await?;          // RecvStream
r.read_exact(&mut buf).await?;                 // noq ReadExactError on early end
r.stop(0u32.into())?;                          // tell the sender we don't want the rest
let rest = r.read_to_end(limit).await?;        // with a size limit (avoid for chunk data)
```

- `SendStream`/`RecvStream` implement tokio `AsyncWrite`/`AsyncRead`, so
  `tokio::io::AsyncReadExt/AsyncWriteExt` helpers and our generic
  `read_frame`/`write_frame`/`read_header` work on them directly.
- To detect "no extra bytes after the chunk": try to read 1 more byte; it must return 0 (EOF).
- `finish()` returns `Result<(), ClosedStream>`; ignore the error if the
  connection is already gone (`let _ = s.finish();`).

## Connections

```rust
conn.remote_id()                         // EndpointId of the peer
conn.close(3u32.into(), b"slow");        // VarInt code + reason; immediate
conn.closed().await                      // resolves when closed (returns ConnectionError)
conn.clone()                             // cheap handle clone (share between tasks)
```

Close codes are in `docs/PROTOCOL.md` §1.1. After `close`, pending writes are
dropped: to deliver a last message (`RoomClosed`, `Reject`), write it,
`finish()` the stream, wait briefly (≤ 1 s or `conn.closed()`), then close.

## Testing locally

- Use `NetworkMode::Local { bind: "127.0.0.1:0".parse().unwrap() }` for
  every endpoint in tests. The ticket then contains the bound IPv4 socket.
- No internet is needed; tests must never use `NetworkMode::Public`.
- Each test creates its own endpoints; close them (room `leave()`) at the end
  to avoid leaked tasks between tests.
