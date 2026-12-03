//! File sharing and downloading integration tests (`docs/TESTING.md` §3).

mod common;

use common::{expect, guest, host, write_random_file};
use myshared_core::proto::messages::MessageBody;
use myshared_core::room::RoomEvent;
use myshared_core::ErrorCode;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn share_rejects_dir_and_empty() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let sub = dir.path().join("folder");
    std::fs::create_dir_all(&sub).expect("mkdir");
    let err = host_room
        .share_file("cid-dir".to_string(), sub)
        .await
        .expect_err("directories cannot be shared");
    assert_eq!(err.code(), ErrorCode::IsDirectory);

    let empty = dir.path().join("empty.bin");
    std::fs::write(&empty, b"").expect("write");
    let err = host_room
        .share_file("cid-empty".to_string(), empty)
        .await
        .expect_err("empty files cannot be shared");
    assert_eq!(err.code(), ErrorCode::FileEmpty);

    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn offer_reaches_everyone() {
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

    let path = write_random_file(dir.path(), "foto.jpg", 300_000);
    g1.share_file("cid-share".to_string(), path)
        .await
        .expect("share");

    for rx in [&mut g1_rx, &mut host_rx] {
        let ev = expect(rx, "file message", |e| {
            matches!(
                e,
                RoomEvent::Message(m) if matches!(&m.body, MessageBody::File { .. })
            )
        })
        .await;
        match ev {
            RoomEvent::Message(m) => {
                assert_eq!(m.from, 2);
                assert_eq!(m.client_msg_id.as_deref(), Some("cid-share"));
                match m.body {
                    MessageBody::File { file_id, meta } => {
                        assert_eq!(file_id, 1);
                        assert_eq!(meta.name, "foto.jpg");
                        assert_eq!(meta.size, 300_000);
                        assert_eq!(meta.chunk_size, myshared_core::limits::CHUNK_SIZE);
                        assert_eq!(meta.total_chunks, 1);
                    }
                    other => panic!("unexpected body {other:?}"),
                }
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    g1.leave().await;
    host_room.leave().await;
}
