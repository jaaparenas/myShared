//! Host side: accept loop and per-guest connection tasks
//! (`docs/ARCHITECTURE.md` §3.4).

use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{Connection, Endpoint, RecvStream, SendStream};
use tokio::sync::{mpsc, oneshot, Semaphore};
use tokio_util::sync::CancellationToken;

use crate::error::ErrorCode;
use crate::files::download::DownloadRegistry;
use crate::limits::{HANDSHAKE_TIMEOUT, OUTBOUND_QUEUE, PEER_TIMEOUT, PING_INTERVAL};
use crate::proto::chunk_stream::{encode_header, read_header};
use crate::proto::frame::{read_frame, write_frame};
use crate::proto::messages::{ClientMsg, ServerMsg};
use crate::room::hub::{HubCmd, RelayTarget};
use crate::util::ct_eq;

/// Pending handshakes allowed at the same time.
const MAX_PENDING_HANDSHAKES: usize = 64;

#[derive(Clone)]
pub(crate) struct HostCtx {
    pub secret: [u8; 32],
    pub host_downloads: std::sync::Arc<DownloadRegistry>,
}

pub(crate) async fn accept_loop(
    endpoint: Endpoint,
    secret: [u8; 32],
    hub_tx: mpsc::Sender<HubCmd>,
    host_downloads: std::sync::Arc<DownloadRegistry>,
    cancel: CancellationToken,
) {
    let ctx = HostCtx {
        secret,
        host_downloads,
    };
    let handshakes = Arc::new(Semaphore::new(MAX_PENDING_HANDSHAKES));
    loop {
        let incoming = tokio::select! {
            _ = cancel.cancelled() => break,
            inc = endpoint.accept() => match inc {
                Some(inc) => inc,
                None => break,
            },
        };
        let Ok(permit) = handshakes.clone().try_acquire_owned() else {
            // Too many pending handshakes: drop this one instead of blocking.
            continue;
        };
        let ctx = ctx.clone();
        let hub = hub_tx.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let conn = match tokio::time::timeout(HANDSHAKE_TIMEOUT, incoming).await {
                Ok(Ok(conn)) => conn,
                _ => return,
            };
            run_guest_conn(conn, ctx, hub).await;
        });
    }
}

async fn reject(mut send: SendStream, conn: Connection, code: ErrorCode) {
    let _ = write_frame(&mut send, &ServerMsg::Reject { code }).await;
    let _ = send.finish();
    // Give the peer a moment to read the reject before closing.
    let _ = tokio::time::timeout(Duration::from_secs(1), conn.closed()).await;
    conn.close(1u32.into(), b"rejected");
}

/// Steps 1–7 of ARCHITECTURE §3.4 for one guest connection.
async fn run_guest_conn(conn: Connection, ctx: HostCtx, hub_tx: mpsc::Sender<HubCmd>) {
    // 1. Control stream + first frame, both within the handshake timeout.
    let opened = tokio::time::timeout(HANDSHAKE_TIMEOUT, conn.accept_bi()).await;
    let Ok(Ok((send, mut recv))) = opened else {
        conn.close(4u32.into(), b"handshake");
        return;
    };
    let first =
        tokio::time::timeout(HANDSHAKE_TIMEOUT, read_frame::<_, ClientMsg>(&mut recv)).await;
    let first = match first {
        Ok(Ok(Some(msg))) => msg,
        _ => {
            conn.close(4u32.into(), b"handshake");
            return;
        }
    };

    let ClientMsg::Join {
        version,
        secret,
        nickname,
    } = first
    else {
        conn.close(2u32.into(), b"protocol");
        return;
    };

    // 2. Version and secret.
    if version != crate::limits::PROTOCOL_VERSION {
        reject(send, conn, ErrorCode::UnsupportedVersion).await;
        return;
    }
    if !ct_eq(&secret, &ctx.secret) {
        reject(send, conn, ErrorCode::BadSecret).await;
        return;
    }

    // 3. Ask the hub to register the member.
    let (out_tx, mut out_rx) = mpsc::channel::<ServerMsg>(OUTBOUND_QUEUE);
    let (reply_tx, reply_rx) = oneshot::channel();
    let join = HubCmd::Join {
        nickname,
        conn: conn.clone(),
        outbound: out_tx.clone(),
        reply: reply_tx,
    };
    if hub_tx.send(join).await.is_err() {
        conn.close(0u32.into(), b"room closed");
        return;
    }
    let member = match reply_rx.await {
        Ok(Ok(id)) => id,
        Ok(Err(code)) => {
            reject(send, conn, code).await;
            return;
        }
        Err(_) => {
            conn.close(0u32.into(), b"room closed");
            return;
        }
    };
    tracing::debug!(target: "myshared::hub", member, "guest connection ready");

    // 4. Writer task: outbound queue + keepalive.
    let mut send = send;
    let writer_conn = conn.clone();
    let writer = tokio::spawn(async move {
        let mut interval = tokio::time::interval(PING_INTERVAL);
        interval.tick().await; // the first tick is immediate
        let mut nonce = 0u64;
        loop {
            tokio::select! {
                msg = out_rx.recv() => match msg {
                    Some(ServerMsg::RoomClosed) => {
                        let _ = write_frame(&mut send, &ServerMsg::RoomClosed).await;
                        let _ = send.finish();
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        writer_conn.close(0u32.into(), b"room closed");
                        break;
                    }
                    Some(m) => {
                        if write_frame(&mut send, &m).await.is_err() {
                            break;
                        }
                    }
                    None => {
                        let _ = send.finish();
                        break;
                    }
                },
                _ = interval.tick() => {
                    nonce += 1;
                    if write_frame(&mut send, &ServerMsg::Ping { nonce }).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    // 5. Uni acceptor: chunk streams the owner opens for relayed requests.
    let uni_conn = conn.clone();
    let uni_hub = hub_tx.clone();
    let downloads = ctx.host_downloads.clone();
    let uni_acceptor = tokio::spawn(async move {
        while let Ok(stream) = uni_conn.accept_uni().await {
            let hub = uni_hub.clone();
            let downloads = downloads.clone();
            tokio::spawn(async move { relay_stream(stream, member, hub, downloads).await });
        }
    });

    // 6. Reader loop.
    let mut timed_out = false;
    loop {
        let next = tokio::time::timeout(PEER_TIMEOUT, read_frame::<_, ClientMsg>(&mut recv)).await;
        match next {
            Ok(Ok(Some(ClientMsg::Ping { nonce }))) => {
                let _ = out_tx.try_send(ServerMsg::Pong { nonce });
            }
            Ok(Ok(Some(ClientMsg::Pong { .. }))) => {}
            Ok(Ok(Some(ClientMsg::Leave))) => break,
            Ok(Ok(Some(ClientMsg::Join { .. }))) => {
                conn.close(2u32.into(), b"protocol");
                break;
            }
            Ok(Ok(Some(other))) => {
                if hub_tx
                    .send(HubCmd::FromMember { member, msg: other })
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Ok(Ok(None)) => break,
            Ok(Err(_)) => {
                conn.close(2u32.into(), b"protocol");
                break;
            }
            Err(_) => {
                timed_out = true;
                break;
            }
        }
    }

    // 7. Cleanup.
    let _ = hub_tx.send(HubCmd::MemberGone { member }).await;
    writer.abort();
    uni_acceptor.abort();
    if timed_out {
        conn.close(4u32.into(), b"timeout");
    } else {
        conn.close(0u32.into(), b"gone");
    }
}

/// Copies one relayed chunk stream to the requester (`docs/PROTOCOL.md` §4.5).
async fn relay_stream(
    mut stream: RecvStream,
    owner: u32,
    hub_tx: mpsc::Sender<HubCmd>,
    host_downloads: std::sync::Arc<DownloadRegistry>,
) {
    const COPY_BUF: usize = 64 * 1024;
    let header = match read_header(&mut stream).await {
        Ok(h) => h,
        Err(_) => {
            let _ = stream.stop(0u32.into());
            return;
        }
    };
    let (reply_tx, reply_rx) = oneshot::channel();
    let cmd = HubCmd::TakeRelay {
        relay_id: header.id,
        owner,
        reply: reply_tx,
    };
    if hub_tx.send(cmd).await.is_err() {
        let _ = stream.stop(0u32.into());
        return;
    }
    let target: Option<RelayTarget> = reply_rx.await.unwrap_or_default();
    let Some(target) = target else {
        let _ = stream.stop(0u32.into());
        return;
    };
    match target {
        RelayTarget::Remote {
            conn,
            req_id,
            index,
            chunk_len,
        } => {
            if header.index != index {
                let _ = stream.stop(0u32.into());
                return;
            }
            let mut send = match conn.open_uni().await {
                Ok(s) => s,
                Err(_) => {
                    let _ = stream.stop(0u32.into());
                    return;
                }
            };
            if send
                .write_all(&encode_header(req_id, index, &header.proof))
                .await
                .is_err()
            {
                let _ = stream.stop(0u32.into());
                return;
            }
            let mut buf = vec![0u8; COPY_BUF];
            let mut remaining = chunk_len;
            while remaining > 0 {
                let want = remaining.min(COPY_BUF);
                if tokio::io::AsyncReadExt::read_exact(&mut stream, &mut buf[..want])
                    .await
                    .is_err()
                {
                    let _ = send.finish();
                    return;
                }
                if send.write_all(&buf[..want]).await.is_err() {
                    let _ = stream.stop(0u32.into());
                    return;
                }
                remaining -= want;
            }
            let _ = send.finish();
        }
        RelayTarget::Local {
            req_id,
            index,
            chunk_len,
        } => {
            if header.index != index {
                let _ = stream.stop(0u32.into());
                return;
            }
            let mut data = vec![0u8; chunk_len];
            if tokio::io::AsyncReadExt::read_exact(&mut stream, &mut data)
                .await
                .is_err()
            {
                host_downloads.fail(req_id, ErrorCode::Timeout);
                return;
            }
            host_downloads.deliver(req_id, index, header.proof, data);
        }
    }
}

pub(crate) fn prepare_room_cache(
    cfg: &crate::room::RoomConfig,
) -> std::io::Result<std::path::PathBuf> {
    let base = cfg.cache_dir.join("myshared");
    std::fs::create_dir_all(&base)?;
    cleanup_stale_rooms(&base);
    let name = format!("room-{:016x}", rand::random::<u64>());
    let dir = base.join(name);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn cleanup_stale_rooms(base: &std::path::Path) {
    const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("room-") {
            continue;
        }
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > MAX_AGE);
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_dir_names_are_unique() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg = crate::room::RoomConfig {
            nickname: "Ana".to_string(),
            download_dir: dir.path().join("d"),
            cache_dir: dir.path().to_path_buf(),
            network: crate::room::NetworkMode::Local {
                bind: "127.0.0.1:0".parse().expect("addr"),
            },
        };
        let a = prepare_room_cache(&cfg).expect("a");
        let b = prepare_room_cache(&cfg).expect("b");
        assert_ne!(a, b);
        assert!(a.is_dir() && b.is_dir());
    }
}
