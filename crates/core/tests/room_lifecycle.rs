//! Room lifecycle integration tests (`docs/TESTING.md` §3).

mod common;

use common::{expect, guest, host};
use myshared_core::room::{CloseReason, RoomEvent};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn guest_leave_notifies_others() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    let (g1, mut g1_rx) = guest(dir.path(), "A", &host_room.ticket()).await;
    let (g2, mut g2_rx) = guest(dir.path(), "B", &host_room.ticket()).await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut g1_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut g2_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    g1.leave().await;

    for rx in [&mut host_rx, &mut g2_rx] {
        let ev = expect(rx, "MemberLeft", |e| {
            matches!(e, RoomEvent::MemberLeft { .. })
        })
        .await;
        match ev {
            RoomEvent::MemberLeft { member_id } => assert_eq!(member_id, 2),
            other => panic!("unexpected {other:?}"),
        }
    }

    g2.leave().await;
    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_close_ends_room_for_all() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    let (_g1, mut g1_rx) = guest(dir.path(), "A", &host_room.ticket()).await;
    let (_g2, mut g2_rx) = guest(dir.path(), "B", &host_room.ticket()).await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut g1_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;
    expect(&mut g2_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    host_room.leave().await;

    let ev = expect(&mut host_rx, "Closed", |e| {
        matches!(e, RoomEvent::Closed { .. })
    })
    .await;
    match ev {
        RoomEvent::Closed { reason } => assert_eq!(reason, CloseReason::YouLeft),
        other => panic!("unexpected {other:?}"),
    }
    for rx in [&mut g1_rx, &mut g2_rx] {
        let ev = expect(rx, "Closed", |e| matches!(e, RoomEvent::Closed { .. })).await;
        match ev {
            RoomEvent::Closed { reason } => assert_eq!(reason, CloseReason::HostClosed),
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_crash_detected() {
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

    host_room.abort_for_test();

    let ev = expect(&mut g1_rx, "Closed", |e| {
        matches!(e, RoomEvent::Closed { .. })
    })
    .await;
    match ev {
        RoomEvent::Closed { reason } => assert_eq!(reason, CloseReason::ConnectionLost),
        other => panic!("unexpected {other:?}"),
    }
    g1.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cache_dir_cleaned_on_close() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let src = dir.path().join("x.bin");
    std::fs::write(&src, b"hello cache").expect("write");
    host_room
        .share_file("cid-cache".to_string(), src)
        .await
        .expect("share");
    expect(&mut host_rx, "file message", |e| {
        matches!(e, RoomEvent::Message(_))
    })
    .await;

    let cache_base = dir.path().join("Host").join("cache").join("myshared");
    let before: Vec<_> = std::fs::read_dir(&cache_base)
        .expect("cache dir")
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(!before.is_empty(), "the room cache dir should exist");

    host_room.leave().await;

    let after: Vec<_> = std::fs::read_dir(&cache_base)
        .map(|entries| entries.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(after.is_empty(), "room cache dirs left: {after:?}");
}
