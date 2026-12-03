//! Room join tests (`docs/TESTING.md` §3).

mod common;

use common::{expect, host};
use myshared_core::room::RoomEvent;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_gets_welcome_first() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (_host, mut host_rx) = host(dir.path(), "Ana").await;
    match expect(&mut host_rx, "Welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await
    {
        RoomEvent::Welcome {
            you,
            members,
            history,
            gone_files,
        } => {
            assert_eq!(you, 1);
            assert_eq!(members.len(), 1);
            assert_eq!(members[0].nickname, "Ana");
            assert!(members[0].is_host);
            assert!(history.is_empty());
            assert!(gone_files.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn guest_joins_and_both_see_members() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, mut host_rx) = host(dir.path(), "Ana").await;
    expect(&mut host_rx, "host Welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let (guest, mut guest_rx) = common::guest(dir.path(), "Bea", &host.ticket()).await;
    match expect(&mut guest_rx, "guest Welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await
    {
        RoomEvent::Welcome { you, members, .. } => {
            assert_eq!(you, 2);
            assert_eq!(members.len(), 2);
            assert!(members
                .iter()
                .any(|m| m.nickname == "Ana" && m.is_host && m.id == 1));
            assert!(members
                .iter()
                .any(|m| m.nickname == "Bea" && !m.is_host && m.id == 2));
        }
        other => panic!("unexpected {other:?}"),
    }

    match expect(&mut host_rx, "MemberJoined", |e| {
        matches!(e, RoomEvent::MemberJoined(_))
    })
    .await
    {
        RoomEvent::MemberJoined(member) => {
            assert_eq!(member.id, 2);
            assert_eq!(member.nickname, "Bea");
            assert!(!member.is_host);
        }
        other => panic!("unexpected {other:?}"),
    }

    guest.leave().await;
    host.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wrong_secret_rejected() {
    use myshared_core::{ErrorCode, Ticket};

    let dir = tempfile::tempdir().expect("tempdir");
    let (host, mut host_rx) = host(dir.path(), "Ana").await;
    expect(&mut host_rx, "host Welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let real = Ticket::decode(&host.ticket()).expect("decode ticket");
    let forged = Ticket::new(real.addr().clone(), [0xAA; 32]).encode();
    let err = common::join_err(&forged, common::cfg(dir.path(), "Bea")).await;
    assert_eq!(err.code(), ErrorCode::BadSecret);

    host.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bad_nickname_rejected() {
    use myshared_core::ErrorCode;

    let dir = tempfile::tempdir().expect("tempdir");
    let (host, mut host_rx) = host(dir.path(), "Ana").await;
    expect(&mut host_rx, "host Welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let ticket = host.ticket();
    for bad in ["", "   ", &"x".repeat(33)] {
        let err = common::join_err(&ticket, common::cfg(dir.path(), bad)).await;
        assert_eq!(err.code(), ErrorCode::BadNickname, "nickname {bad:?}");
    }

    host.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn v1_ticket_rejected() {
    use myshared_core::ErrorCode;

    let dir = tempfile::tempdir().expect("tempdir");
    let err = common::join_err("myshared:v1:AAAAAAAA", common::cfg(dir.path(), "Bea")).await;
    assert_eq!(err.code(), ErrorCode::UnsupportedVersion);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn room_full() {
    use myshared_core::limits::MAX_MEMBERS;
    use myshared_core::ErrorCode;

    let dir = tempfile::tempdir().expect("tempdir");
    let (host, mut host_rx) = host(dir.path(), "Host").await;
    expect(&mut host_rx, "host Welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let ticket = host.ticket();
    let mut guests = Vec::new();
    for i in 1..MAX_MEMBERS {
        let (room, mut rx) = common::guest(dir.path(), &format!("g{i}"), &ticket).await;
        expect(&mut rx, "guest Welcome", |e| {
            matches!(e, RoomEvent::Welcome { .. })
        })
        .await;
        guests.push(room);
    }
    assert_eq!(guests.len(), MAX_MEMBERS - 1);

    let err = common::join_err(&ticket, common::cfg(dir.path(), "late")).await;
    assert_eq!(err.code(), ErrorCode::RoomFull);

    for g in guests {
        g.leave().await;
    }
    host.leave().await;
}
