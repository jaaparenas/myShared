//! Adversarial tests with a hand-written raw client (`docs/TESTING.md` §3).

mod common;

use std::path::Path;
use std::time::Duration;

use common::{expect, guest, host, write_random_file};
use iroh::endpoint::{Connection, Endpoint, RecvStream, SendStream};
use myshared_core::index::Index;
use myshared_core::limits::{ALPN, CHUNK_SIZE, PROTOCOL_VERSION};
use myshared_core::merkle::{build_index, chunk_len, n_chunks};
use myshared_core::net;
use myshared_core::proto::chunk_stream::encode_header;
use myshared_core::proto::frame::{read_frame, write_frame};
use myshared_core::proto::messages::{ClientMsg, ErrorCode, FileMeta, MessageBody, ServerMsg};
use myshared_core::room::{NetworkMode, Room, RoomEvent};
use myshared_core::Ticket;

struct RawClient {
    conn: Connection,
    send: SendStream,
    recv: RecvStream,
    #[allow(dead_code)] // keeps the endpoint alive for the test
    endpoint: Endpoint,
}

async fn local_endpoint() -> Endpoint {
    let mode = NetworkMode::Local {
        bind: "127.0.0.1:0".parse().expect("addr"),
    };
    net::bind(&mode).await.expect("bind")
}

async fn connect(room: &Room, nick: &str) -> (RawClient, Ticket) {
    let ticket = Ticket::decode(&room.ticket()).expect("ticket");
    let endpoint = local_endpoint().await;
    let conn = endpoint
        .connect(ticket.addr().clone(), ALPN)
        .await
        .expect("connect");
    let (mut send, recv) = conn.open_bi().await.expect("open_bi");
    let join = ClientMsg::Join {
        version: PROTOCOL_VERSION,
        secret: ticket.secret(),
        nickname: nick.to_string(),
    };
    write_frame(&mut send, &join).await.expect("join");
    (
        RawClient {
            conn,
            send,
            recv,
            endpoint,
        },
        ticket,
    )
}

async fn raw_join(room: &Room, nick: &str) -> RawClient {
    let (mut raw, _ticket) = connect(room, nick).await;
    let first = tokio::time::timeout(
        Duration::from_secs(5),
        read_frame::<_, ServerMsg>(&mut raw.recv),
    )
    .await
    .expect("handshake timeout")
    .expect("read")
    .expect("frame");
    assert!(
        matches!(first, ServerMsg::Welcome { .. }),
        "expected Welcome, got {first:?}"
    );
    raw
}

impl RawClient {
    async fn send(&mut self, msg: &ClientMsg) {
        write_frame(&mut self.send, msg).await.expect("write frame");
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Tampered,
    WrongPosition,
}

/// Offers a real file and then serves every requested chunk dishonestly.
async fn offer_and_betray(raw: RawClient, dir: &Path, name: &str, len: usize, mode: Mode) {
    let src = write_random_file(dir, name, len);
    let msi = dir.join(format!("{name}.msi"));
    let root = build_index(&src, &msi, &mut |_, _| {}).expect("index");
    let meta = FileMeta {
        name: name.to_string(),
        size: len as u64,
        chunk_size: CHUNK_SIZE,
        total_chunks: n_chunks(len as u64, u64::from(CHUNK_SIZE)),
        root,
    };
    let mut raw = raw;
    raw.send(&ClientMsg::OfferFile {
        client_msg_id: "cid-evil-offer".to_string(),
        meta,
    })
    .await;

    tokio::spawn(async move {
        // Keep the endpoint alive for the whole task: dropping it kills the
        // connection (Rust 2021 captures disjoint fields, so be explicit).
        let RawClient {
            conn,
            send,
            recv,
            endpoint,
        } = raw;
        // Keep both the endpoint and the control send stream alive: dropping
        // either closes/finishes the connection from the client side.
        let _endpoint = endpoint;
        let _send = send;
        let mut recv = recv;
        let data = std::fs::read(&src).expect("read source");
        let index = Index::open(&msi).expect("open index");
        loop {
            let next = tokio::time::timeout(
                Duration::from_secs(10),
                read_frame::<_, ServerMsg>(&mut recv),
            )
            .await;
            let (relay_id, idx) = match next {
                Ok(Ok(Some(ServerMsg::ServeChunk {
                    relay_id,
                    file_id: _,
                    index,
                }))) => (relay_id, index),
                Ok(Ok(Some(_))) => continue,
                _ => break,
            };
            let serve_from = match mode {
                Mode::Tampered => idx,
                // Answer chunk 0 with chunk 1's data and proof (same length).
                Mode::WrongPosition if idx == 0 => 1,
                Mode::WrongPosition => idx,
            };
            let proof = index.proof(serve_from);
            let chunk = u64::from(CHUNK_SIZE);
            let start = usize::try_from(serve_from * chunk).expect("start");
            let want = chunk_len(data.len() as u64, chunk, serve_from);
            let end = start.saturating_add(want).min(data.len());
            let mut bytes = data[start..end].to_vec();
            if mode == Mode::Tampered {
                for b in bytes.iter_mut().take(64) {
                    *b ^= 0xFF;
                }
            }
            let Ok(mut s) = conn.open_uni().await else {
                break;
            };
            if s.write_all(&encode_header(relay_id, idx, &proof))
                .await
                .is_err()
            {
                break;
            }
            if s.write_all(&bytes).await.is_err() {
                break;
            }
            let _ = s.finish();
        }
    });
}

async fn wait_file(rx: &mut common::Events, name: &str) -> u64 {
    let ev = expect(rx, "file message", |e| {
        matches!(
            e,
            RoomEvent::Message(m) if matches!(&m.body, MessageBody::File { meta, .. } if meta.name == name)
        )
    })
    .await;
    match ev {
        RoomEvent::Message(m) => match m.body {
            MessageBody::File { file_id, .. } => file_id,
            _ => unreachable!(),
        },
        _ => unreachable!(),
    }
}

async fn download_must_fail(rx: &mut common::Events, code: ErrorCode) {
    let ev = expect(rx, "download result", |e| {
        matches!(
            e,
            RoomEvent::DownloadFinished { .. }
                | RoomEvent::DownloadFailed { .. }
                | RoomEvent::DownloadCancelled { .. }
        )
    })
    .await;
    match ev {
        RoomEvent::DownloadFailed { code: got, .. } => assert_eq!(got, code),
        other => panic!("expected DownloadFailed({code:?}), got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tampered_chunk_rejected() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    let (downloader, mut dl_rx) = guest(dir.path(), "A", &host_room.ticket()).await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut dl_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let raw = raw_join(&host_room, "Evil").await;
    offer_and_betray(
        raw,
        dir.path(),
        "evil.bin",
        2 * 1024 * 1024 + 5,
        Mode::Tampered,
    )
    .await;
    let file_id = wait_file(&mut dl_rx, "evil.bin").await;

    downloader.download(file_id).await.expect("download");
    download_must_fail(&mut dl_rx, ErrorCode::Corrupted).await;

    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wrong_position_chunk_rejected() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    let (downloader, mut dl_rx) = guest(dir.path(), "A", &host_room.ticket()).await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut dl_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let raw = raw_join(&host_room, "Evil").await;
    // Exactly three 1 MiB chunks, so a shifted answer has the right length.
    offer_and_betray(
        raw,
        dir.path(),
        "shifted.bin",
        3 * 1024 * 1024,
        Mode::WrongPosition,
    )
    .await;
    let file_id = wait_file(&mut dl_rx, "shifted.bin").await;

    downloader.download(file_id).await.expect("download");
    download_must_fail(&mut dl_rx, ErrorCode::Corrupted).await;

    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn oversize_frame_disconnects() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    let (g1, mut g1_rx) = guest(dir.path(), "A", &host_room.ticket()).await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut g1_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let ticket = Ticket::decode(&host_room.ticket()).expect("ticket");
    let endpoint = local_endpoint().await;
    let conn = endpoint
        .connect(ticket.addr().clone(), ALPN)
        .await
        .expect("connect");
    let (mut send, _recv) = conn.open_bi().await.expect("open_bi");
    // Announce a 2 MiB frame: above MAX_CONTROL_FRAME (1 MiB).
    send.write_all(&(2u32 * 1024 * 1024).to_le_bytes())
        .await
        .expect("write");
    let closed = tokio::time::timeout(Duration::from_secs(5), conn.closed()).await;
    assert!(closed.is_ok(), "host must close an oversize frame");

    // The host keeps working: another member can still chat.
    g1.send_text("after-oversize".to_string(), "still here".to_string())
        .await
        .expect("send");
    expect(
        &mut host_rx,
        "text after oversize",
        |e| matches!(e, RoomEvent::Message(m) if matches!(m.body, MessageBody::Text { .. })),
    )
    .await;

    endpoint.close().await;
    g1.leave().await;
    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn garbage_before_join_disconnects() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let ticket = Ticket::decode(&host_room.ticket()).expect("ticket");
    let endpoint = local_endpoint().await;
    let conn = endpoint
        .connect(ticket.addr().clone(), ALPN)
        .await
        .expect("connect");
    let (mut send, _recv) = conn.open_bi().await.expect("open_bi");
    // A perfectly valid frame, but not a Join.
    write_frame(
        &mut send,
        &ClientMsg::SendText {
            client_msg_id: "c1".to_string(),
            text: "hello".to_string(),
        },
    )
    .await
    .expect("write");
    let closed = tokio::time::timeout(Duration::from_secs(5), conn.closed()).await;
    assert!(closed.is_ok(), "host must close a non-Join first frame");

    endpoint.close().await;
    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stalled_handshake_does_not_block_others() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let ticket = Ticket::decode(&host_room.ticket()).expect("ticket");
    let endpoint = local_endpoint().await;
    let stalled = endpoint
        .connect(ticket.addr().clone(), ALPN)
        .await
        .expect("connect");
    // Never open a control stream or send Join.
    tokio::time::sleep(Duration::from_millis(100)).await;

    let started = std::time::Instant::now();
    let (_g1, mut g1_rx) = guest(dir.path(), "A", &host_room.ticket()).await;
    expect(&mut g1_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "a stalled handshake must not block new members"
    );

    stalled.close(0u32.into(), b"test");
    endpoint.close().await;
    host_room.leave().await;
}
