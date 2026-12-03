//! Guest client: connect, join and keep the connection alive
//! (`docs/ARCHITECTURE.md` §3.5).

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use iroh::endpoint::{Connection, RecvStream, SendStream};

use std::collections::HashMap;

use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio_util::sync::CancellationToken;

use crate::error::{CoreError, ErrorCode};
use crate::files::download::DownloadRegistry;
use crate::limits::{ALPN, HANDSHAKE_TIMEOUT, PEER_TIMEOUT, PING_INTERVAL, PROTOCOL_VERSION};
use crate::net;
use crate::proto::chunk_stream::read_header;
use crate::proto::frame::{read_frame, write_frame};
use crate::proto::messages::{ClientMsg, ServerMsg};
use crate::room::adapter::{self, LocalCtx};
use crate::room::{CloseReason, Link, Room, RoomConfig, RoomEvent, RoomInner};
use crate::ticket::Ticket;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

pub(crate) async fn join(
    ticket: &str,
    cfg: RoomConfig,
) -> Result<(Room, UnboundedReceiver<RoomEvent>), CoreError> {
    let nickname = crate::util::normalize_nickname(&cfg.nickname)
        .ok_or(CoreError::Code(ErrorCode::BadNickname))?;
    let ticket = Ticket::decode(ticket)?;
    std::fs::create_dir_all(&cfg.download_dir)?;
    let room_cache = crate::room::host::prepare_room_cache(&cfg)?;

    let endpoint = net::bind(&cfg.network).await?;
    let conn = connect(&endpoint, ticket.addr(), &nickname, ticket.secret()).await?;

    let (mut send, mut recv) = conn
        .open_bi()
        .await
        .map_err(|_| CoreError::Code(ErrorCode::ConnectFailed))?;
    let join_msg = ClientMsg::Join {
        version: PROTOCOL_VERSION,
        secret: ticket.secret(),
        nickname,
    };
    write_frame(&mut send, &join_msg).await?;

    let first = tokio::time::timeout(HANDSHAKE_TIMEOUT, read_frame::<_, ServerMsg>(&mut recv))
        .await
        .map_err(|_| CoreError::Code(ErrorCode::Timeout))?;
    let first = match first {
        Ok(Some(msg)) => msg,
        Ok(None) => return Err(fail(endpoint, conn, ErrorCode::Timeout).await),
        Err(_) => return Err(fail(endpoint, conn, ErrorCode::Protocol).await),
    };

    let (you, members, history, gone_files) = match first {
        ServerMsg::Reject { code } => {
            let _ = tokio::time::timeout(Duration::from_secs(1), conn.closed()).await;
            conn.close(1u32.into(), b"rejected");
            let _ = endpoint.close().await;
            return Err(CoreError::Code(code));
        }
        ServerMsg::Welcome {
            you,
            members,
            history,
            gone_files,
        } => (you, members, history, gone_files),
        other => {
            tracing::debug!(target: "myshared::guest", "unexpected first frame");
            let _ = other;
            return Err(fail(endpoint, conn, ErrorCode::Protocol).await);
        }
    };

    let (events_tx, events_rx) = mpsc::unbounded_channel();
    let (client_tx, client_rx) = mpsc::channel::<ClientMsg>(1024);
    let cancel = CancellationToken::new();
    let shared = std::sync::Arc::new(crate::files::shared::SharedFiles::new());
    let files_seen = std::sync::Arc::new(std::sync::Mutex::new(HashMap::new()));
    let registry = std::sync::Arc::new(DownloadRegistry::new());
    let downloads = std::sync::Arc::new(std::sync::Mutex::new(HashMap::new()));

    let ctx = LocalCtx {
        me: you,
        events: events_tx.clone(),
        shared: shared.clone(),
        files_seen: files_seen.clone(),
        registry: registry.clone(),
        downloads: downloads.clone(),
    };
    adapter::handle(
        &ctx,
        ServerMsg::Welcome {
            you,
            members,
            history,
            gone_files,
        },
    );

    let room = Room::new(RoomInner {
        ticket: ticket.encode(),
        me: you,
        is_host: false,
        link: Link::Guest(client_tx.clone()),
        events: events_tx.clone(),
        cancel: cancel.clone(),
        tasks: std::sync::Mutex::new(Vec::new()),
        cfg,
        room_cache,
        shared: shared.clone(),
        files_seen,
        registry: registry.clone(),
        downloads,
        next_download_id: std::sync::atomic::AtomicU64::new(1),
        endpoint: endpoint.clone(),
        conn: Some(conn.clone()),
        closed: std::sync::atomic::AtomicBool::new(false),
    });

    let weak: Weak<RoomInner> = Arc::downgrade(&room.inner);
    let writer = tokio::spawn(writer_task(client_rx, send, cancel.clone()));
    let reader = tokio::spawn(reader_task(
        recv,
        weak.clone(),
        ctx.clone(),
        client_tx,
        conn.clone(),
        cancel.clone(),
    ));
    let uni = tokio::spawn(uni_acceptor(conn, registry, cancel));

    if let Ok(mut tasks) = room.inner.tasks.lock() {
        tasks.extend([writer, reader, uni]);
    }
    tracing::info!(target: "myshared::guest", member = you, "joined room");
    Ok((room, events_rx))
}

async fn connect(
    endpoint: &iroh::endpoint::Endpoint,
    addr: &iroh::EndpointAddr,
    _nickname: &str,
    _secret: [u8; 32],
) -> Result<Connection, CoreError> {
    tokio::time::timeout(CONNECT_TIMEOUT, endpoint.connect(addr.clone(), ALPN))
        .await
        .map_err(|_| CoreError::Code(ErrorCode::ConnectFailed))?
        .map_err(|_| CoreError::Code(ErrorCode::ConnectFailed))
}

async fn fail(endpoint: iroh::endpoint::Endpoint, conn: Connection, code: ErrorCode) -> CoreError {
    conn.close(2u32.into(), b"protocol");
    let _ = tokio::time::timeout(Duration::from_secs(1), endpoint.close()).await;
    CoreError::Code(code)
}

async fn writer_task(
    mut rx: mpsc::Receiver<ClientMsg>,
    mut send: SendStream,
    cancel: CancellationToken,
) {
    let mut interval = tokio::time::interval(PING_INTERVAL);
    interval.tick().await; // the first tick is immediate
    let mut nonce = 0u64;
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            msg = rx.recv() => match msg {
                Some(m) => {
                    if write_frame(&mut send, &m).await.is_err() {
                        break;
                    }
                }
                None => break,
            },
            _ = interval.tick() => {
                nonce += 1;
                if write_frame(&mut send, &ClientMsg::Ping { nonce }).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = send.finish();
}

fn close_once(weak: &Weak<RoomInner>, reason: CloseReason) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    if !inner.closed.swap(true, Ordering::SeqCst) {
        inner.cancel.cancel();
        let _ = inner.events.send(RoomEvent::Closed { reason });
    }
}

async fn reader_task(
    mut recv: RecvStream,
    weak: Weak<RoomInner>,
    ctx: LocalCtx,
    client_tx: mpsc::Sender<ClientMsg>,
    conn: Connection,
    cancel: CancellationToken,
) {
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => break,
            r = tokio::time::timeout(PEER_TIMEOUT, read_frame::<_, ServerMsg>(&mut recv)) => r,
        };
        match next {
            Ok(Ok(Some(ServerMsg::RoomClosed))) => {
                close_once(&weak, CloseReason::HostClosed);
                break;
            }
            Ok(Ok(Some(ServerMsg::Ping { nonce }))) => {
                let _ = client_tx.try_send(ClientMsg::Pong { nonce });
            }
            Ok(Ok(Some(ServerMsg::Pong { .. }))) => {}
            Ok(Ok(Some(ServerMsg::ServeChunk {
                relay_id,
                file_id,
                index,
            }))) => {
                // Another guest wants a chunk of one of our files: serve it to
                // the host, which copies it to the requester.
                let shared = ctx.shared.clone();
                let conn = conn.clone();
                let tx = client_tx.clone();
                tokio::spawn(async move {
                    let Some(file) = shared.get(file_id) else {
                        let _ = tx
                            .send(ClientMsg::ServeError {
                                relay_id,
                                code: crate::error::ErrorCode::FileGone,
                            })
                            .await;
                        return;
                    };
                    if let Err(code) =
                        crate::files::shared::serve_chunk(&conn, relay_id, file, index).await
                    {
                        let _ = tx.send(ClientMsg::ServeError { relay_id, code }).await;
                    }
                });
            }
            Ok(Ok(Some(ServerMsg::CancelServe { .. }))) => {}
            Ok(Ok(Some(msg))) => adapter::handle(&ctx, msg),
            Ok(Ok(None)) => {
                close_once(&weak, CloseReason::ConnectionLost);
                break;
            }
            Ok(Err(_)) => {
                close_once(&weak, CloseReason::ConnectionLost);
                break;
            }
            Err(_) => {
                close_once(&weak, CloseReason::ConnectionLost);
                break;
            }
        }
    }
}

/// Reads incoming chunk streams and hands the data to the download registry.
async fn uni_acceptor(
    conn: Connection,
    registry: Arc<DownloadRegistry>,
    cancel: CancellationToken,
) {
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            r = conn.accept_uni() => match r {
                Ok(stream) => {
                    let reg = registry.clone();
                    tokio::spawn(async move { handle_chunk_stream(stream, reg).await });
                }
                Err(_) => break,
            },
        }
    }
}

async fn handle_chunk_stream(
    mut stream: iroh::endpoint::RecvStream,
    registry: Arc<DownloadRegistry>,
) {
    let header = match read_header(&mut stream).await {
        Ok(h) => h,
        Err(_) => {
            let _ = stream.stop(0u32.into());
            return;
        }
    };
    let Some((index, len)) = registry.lookup_len(header.id) else {
        let _ = stream.stop(0u32.into());
        return;
    };
    if header.index != index {
        let _ = stream.stop(0u32.into());
        return;
    }
    let mut data = vec![0u8; len];
    if tokio::io::AsyncReadExt::read_exact(&mut stream, &mut data)
        .await
        .is_err()
    {
        let _ = stream.stop(0u32.into());
        return;
    }
    // No extra bytes allowed after the chunk.
    let mut extra = [0u8; 1];
    match tokio::io::AsyncReadExt::read(&mut stream, &mut extra).await {
        Ok(0) => {}
        _ => {
            let _ = stream.stop(0u32.into());
            return;
        }
    }
    registry.deliver(header.id, index, header.proof, data);
}
