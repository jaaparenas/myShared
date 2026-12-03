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

/// Waits for the file offer of `name` on `rx` and returns its id.
async fn wait_file(
    rx: &mut common::Events,
    name: &str,
) -> (u64, myshared_core::proto::messages::FileMeta) {
    let ev = expect(rx, "file message", |e| {
        matches!(
            e,
            RoomEvent::Message(m) if matches!(&m.body, MessageBody::File { meta, .. } if meta.name == name)
        )
    })
    .await;
    match ev {
        RoomEvent::Message(m) => match m.body {
            MessageBody::File { file_id, meta } => (file_id, meta),
            _ => unreachable!(),
        },
        _ => unreachable!(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_file_to_guest() {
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

    let src = write_random_file(dir.path(), "big.bin", 5 * 1024 * 1024 + 123);
    host_room
        .share_file("cid-big".to_string(), src.clone())
        .await
        .expect("share");

    let (file_id, meta) = wait_file(&mut g1_rx, "big.bin").await;
    assert_eq!(meta.size, 5 * 1024 * 1024 + 123);
    assert_eq!(meta.total_chunks, 6);

    g1.download(file_id).await.expect("download");

    let ev = expect(&mut g1_rx, "download done", |e| {
        matches!(
            e,
            RoomEvent::DownloadFinished { .. }
                | RoomEvent::DownloadFailed { .. }
                | RoomEvent::DownloadCancelled { .. }
        )
    })
    .await;
    match ev {
        RoomEvent::DownloadFinished {
            path, file_id: fid, ..
        } => {
            assert_eq!(fid, file_id);
            assert_eq!(common::sha(&path), common::sha(&src));
            assert!(path.starts_with(dir.path().join("A").join("downloads")));
            assert_eq!(path.file_name().and_then(|n| n.to_str()), Some("big.bin"));
        }
        other => panic!("download failed: {other:?}"),
    }

    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_downloads_same_name_dont_overwrite() {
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

    let src = write_random_file(dir.path(), "foto.jpg", 400_000);
    host_room
        .share_file("cid-f".to_string(), src.clone())
        .await
        .expect("share");
    let (file_id, _meta) = wait_file(&mut g1_rx, "foto.jpg").await;

    let mut paths = Vec::new();
    for _ in 0..2 {
        g1.download(file_id).await.expect("download");
        let ev = expect(&mut g1_rx, "download done", |e| {
            matches!(
                e,
                RoomEvent::DownloadFinished { .. } | RoomEvent::DownloadFailed { .. }
            )
        })
        .await;
        match ev {
            RoomEvent::DownloadFinished { path, .. } => paths.push(path),
            other => panic!("download failed: {other:?}"),
        }
    }
    assert_eq!(
        paths[0].file_name().and_then(|n| n.to_str()),
        Some("foto.jpg")
    );
    assert_eq!(
        paths[1].file_name().and_then(|n| n.to_str()),
        Some("foto (1).jpg")
    );
    assert_ne!(paths[0], paths[1]);
    assert_eq!(common::sha(&paths[0]), common::sha(&paths[1]));

    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_download_removes_part() {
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

    let src = write_random_file(dir.path(), "huge.bin", 64 * 1024 * 1024);
    host_room
        .share_file("cid-h".to_string(), src)
        .await
        .expect("share");
    let (file_id, _meta) = wait_file(&mut g1_rx, "huge.bin").await;

    let download_id = g1.download(file_id).await.expect("download");
    // Cancel right after the start event: a 64 MiB transfer cannot be done yet.
    let ev = expect(&mut g1_rx, "started", |e| {
        matches!(
            e,
            RoomEvent::DownloadStarted { .. }
                | RoomEvent::DownloadProgress { .. }
                | RoomEvent::DownloadFinished { .. }
        )
    })
    .await;
    assert!(
        matches!(
            ev,
            RoomEvent::DownloadStarted { .. } | RoomEvent::DownloadProgress { .. }
        ),
        "download finished before it could be cancelled: {ev:?}"
    );
    g1.cancel_download(download_id).await.expect("cancel");

    let ev = expect(&mut g1_rx, "cancelled", |e| {
        matches!(
            e,
            RoomEvent::DownloadCancelled { .. } | RoomEvent::DownloadFailed { .. }
        )
    })
    .await;
    match ev {
        RoomEvent::DownloadCancelled {
            download_id: id, ..
        } => assert_eq!(id, download_id),
        other => panic!("unexpected {other:?}"),
    }

    let downloads = dir.path().join("A").join("downloads");
    let leftovers: Vec<_> = std::fs::read_dir(&downloads)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".part"))
                .collect()
        })
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "part files left: {leftovers:?}");

    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn guest_file_to_guest_via_relay() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    let (owner, mut owner_rx) = guest(dir.path(), "Owner", &host_room.ticket()).await;
    let (downloader, mut downloader_rx) = guest(dir.path(), "Luis", &host_room.ticket()).await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut owner_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut downloader_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let src = write_random_file(dir.path(), "relay.bin", 3 * 1024 * 1024 + 7);
    owner
        .share_file("cid-relay".to_string(), src.clone())
        .await
        .expect("share");
    let (file_id, meta) = wait_file(&mut downloader_rx, "relay.bin").await;
    assert_eq!(meta.total_chunks, 4);

    downloader.download(file_id).await.expect("download");
    let ev = expect(&mut downloader_rx, "download done", |e| {
        matches!(
            e,
            RoomEvent::DownloadFinished { .. }
                | RoomEvent::DownloadFailed { .. }
                | RoomEvent::DownloadCancelled { .. }
        )
    })
    .await;
    match ev {
        RoomEvent::DownloadFinished { path, .. } => {
            assert_eq!(common::sha(&path), common::sha(&src));
        }
        other => panic!("relayed download failed: {other:?}"),
    }

    downloader.leave().await;
    owner.leave().await;
    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn guest_file_to_host() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    let (owner, mut owner_rx) = guest(dir.path(), "Owner", &host_room.ticket()).await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut owner_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let src = write_random_file(dir.path(), "for-host.bin", 2 * 1024 * 1024 + 11);
    owner
        .share_file("cid-host".to_string(), src.clone())
        .await
        .expect("share");
    let (file_id, _meta) = wait_file(&mut host_rx, "for-host.bin").await;

    host_room.download(file_id).await.expect("download");
    let ev = expect(&mut host_rx, "download done", |e| {
        matches!(
            e,
            RoomEvent::DownloadFinished { .. }
                | RoomEvent::DownloadFailed { .. }
                | RoomEvent::DownloadCancelled { .. }
        )
    })
    .await;
    match ev {
        RoomEvent::DownloadFinished { path, .. } => {
            assert_eq!(common::sha(&path), common::sha(&src));
        }
        other => panic!("host download failed: {other:?}"),
    }

    owner.leave().await;
    host_room.leave().await;
}

fn part_files(downloads: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(downloads)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".part"))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn owner_leaves_mid_download() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    let (owner, mut owner_rx) = guest(dir.path(), "Owner", &host_room.ticket()).await;
    let (downloader, mut downloader_rx) = guest(dir.path(), "Luis", &host_room.ticket()).await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut owner_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut downloader_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let src = write_random_file(dir.path(), "vanishing.bin", 64 * 1024 * 1024);
    owner
        .share_file("cid-gone".to_string(), src)
        .await
        .expect("share");
    let (file_id, _meta) = wait_file(&mut downloader_rx, "vanishing.bin").await;

    downloader.download(file_id).await.expect("download");
    let started = expect(&mut downloader_rx, "started", |e| {
        matches!(
            e,
            RoomEvent::DownloadStarted { .. } | RoomEvent::DownloadProgress { .. }
        )
    })
    .await;
    assert!(matches!(
        started,
        RoomEvent::DownloadStarted { .. } | RoomEvent::DownloadProgress { .. }
    ));

    owner.leave().await;

    let gone = expect(&mut downloader_rx, "FileGone", |e| {
        matches!(e, RoomEvent::FileGone { .. })
    })
    .await;
    match gone {
        RoomEvent::FileGone { file_id: fid } => assert_eq!(fid, file_id),
        other => panic!("unexpected {other:?}"),
    }

    let ev = expect(&mut downloader_rx, "download failed", |e| {
        matches!(
            e,
            RoomEvent::DownloadFailed { .. } | RoomEvent::DownloadCancelled { .. }
        )
    })
    .await;
    match ev {
        RoomEvent::DownloadFailed { code, .. } => assert_eq!(code, ErrorCode::FileGone),
        other => panic!("expected DownloadFailed(FileGone), got {other:?}"),
    }

    let leftovers = part_files(&dir.path().join("Luis").join("downloads"));
    assert!(leftovers.is_empty(), "part files left: {leftovers:?}");

    downloader.leave().await;
    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn file_changed_detected() {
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

    let src = write_random_file(dir.path(), "changing.bin", 2 * 1024 * 1024);
    host_room
        .share_file("cid-change".to_string(), src.clone())
        .await
        .expect("share");
    let (file_id, _meta) = wait_file(&mut g1_rx, "changing.bin").await;

    // The owner modifies the file after offering: size and mtime no longer match.
    let mut bytes = std::fs::read(&src).expect("read");
    bytes.extend_from_slice(b"tampered");
    std::fs::write(&src, &bytes).expect("write");

    g1.download(file_id).await.expect("download");
    let ev = expect(&mut g1_rx, "download result", |e| {
        matches!(
            e,
            RoomEvent::DownloadFinished { .. } | RoomEvent::DownloadFailed { .. }
        )
    })
    .await;
    match ev {
        RoomEvent::DownloadFailed { code, .. } => assert_eq!(code, ErrorCode::FileChanged),
        other => panic!("expected DownloadFailed(FileChanged), got {other:?}"),
    }

    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn room_close_cancels_downloads() {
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

    let src = write_random_file(dir.path(), "closing.bin", 64 * 1024 * 1024);
    host_room
        .share_file("cid-close".to_string(), src)
        .await
        .expect("share");
    let (file_id, _meta) = wait_file(&mut g1_rx, "closing.bin").await;

    g1.download(file_id).await.expect("download");
    let _started = expect(&mut g1_rx, "started", |e| {
        matches!(
            e,
            RoomEvent::DownloadStarted { .. } | RoomEvent::DownloadProgress { .. }
        )
    })
    .await;

    host_room.leave().await;

    let mut stopped = false;
    let mut closed = false;
    while !(stopped && closed) {
        let ev = expect(&mut g1_rx, "download stopped / closed", |e| {
            matches!(
                e,
                RoomEvent::DownloadFailed { .. }
                    | RoomEvent::DownloadCancelled { .. }
                    | RoomEvent::Closed { .. }
            )
        })
        .await;
        match ev {
            RoomEvent::Closed { .. } => closed = true,
            _ => stopped = true,
        }
    }

    let leftovers = part_files(&dir.path().join("A").join("downloads"));
    assert!(leftovers.is_empty(), "part files left: {leftovers:?}");
}
