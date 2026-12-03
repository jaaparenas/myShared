//! Text chat integration tests (`docs/TESTING.md` §3).

mod common;

use std::time::Duration;

use common::{expect, guest, host, Events};
use myshared_core::room::{Room, RoomEvent};

/// Sends `n` messages, pacing after the initial burst so the token bucket
/// (10/s, burst 20) does not reject any.
async fn pump(room: &Room, n: usize, tag: &str) {
    for i in 0..n {
        if i >= 15 {
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        room.send_text(format!("c-{tag}-{i}"), format!("m {i}"))
            .await
            .expect("send_text");
    }
}

async fn collect_ids(rx: &mut Events, n: usize) -> Vec<u64> {
    let mut ids = Vec::new();
    while ids.len() < n {
        if let RoomEvent::Message(m) =
            expect(rx, "Message", |e| matches!(e, RoomEvent::Message(_))).await
        {
            ids.push(m.id);
        }
    }
    ids
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn text_broadcast_same_order() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    let (g1, mut g1_rx) = guest(dir.path(), "A", &host_room.ticket()).await;
    let (g2, mut g2_rx) = guest(dir.path(), "B", &host_room.ticket()).await;
    // Let the joins settle so no welcome events are pending in Message form.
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

    tokio::join!(
        pump(&host_room, 20, "h"),
        pump(&g1, 20, "a"),
        pump(&g2, 20, "b")
    );

    let h = collect_ids(&mut host_rx, 60).await;
    let a = collect_ids(&mut g1_rx, 60).await;
    let b = collect_ids(&mut g2_rx, 60).await;
    assert_eq!(h, a, "host and guest A must agree");
    assert_eq!(a, b, "both guests must agree");
    assert_eq!(h.len(), 60);
    // Message ids are allocated in one place, so they must be 1..=60 with no gaps.
    let mut sorted = h.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (1..=60).collect::<Vec<u64>>());

    g2.leave().await;
    g1.leave().await;
    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn echo_has_client_msg_id() {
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

    g1.send_text("my-cid-1".to_string(), "hola".to_string())
        .await
        .expect("send");
    match expect(&mut g1_rx, "echo", |e| matches!(e, RoomEvent::Message(_))).await {
        RoomEvent::Message(m) => {
            assert_eq!(m.client_msg_id.as_deref(), Some("my-cid-1"));
            assert_eq!(m.from, 2);
        }
        other => panic!("unexpected {other:?}"),
    }
    match expect(&mut host_rx, "host copy", |e| {
        matches!(e, RoomEvent::Message(_))
    })
    .await
    {
        RoomEvent::Message(m) => assert_eq!(m.client_msg_id.as_deref(), Some("my-cid-1")),
        other => panic!("unexpected {other:?}"),
    }

    g1.leave().await;
    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn history_for_late_joiner() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    for i in 0..10 {
        host_room
            .send_text(format!("c{i}"), format!("m {i}"))
            .await
            .expect("send");
    }

    let (_g, mut g_rx) = guest(dir.path(), "Late", &host_room.ticket()).await;
    match expect(&mut g_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await
    {
        RoomEvent::Welcome { history, .. } => {
            assert_eq!(history.len(), 10);
            assert_eq!(history.first().map(|m| m.id), Some(1));
            assert_eq!(history.last().map(|m| m.id), Some(10));
        }
        other => panic!("unexpected {other:?}"),
    }

    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn history_capped_at_500() {
    use myshared_core::limits::HISTORY_LEN;

    let dir = tempfile::tempdir().expect("tempdir");
    let (host_room, mut host_rx) = host(dir.path(), "Host").await;
    expect(&mut host_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await;

    let mut guests = Vec::new();
    for i in 0..4 {
        let (g, mut rx) = guest(dir.path(), &format!("g{i}"), &host_room.ticket()).await;
        expect(&mut rx, "welcome", |e| {
            matches!(e, RoomEvent::Welcome { .. })
        })
        .await;
        guests.push(g);
    }

    let total = HISTORY_LEN + 10; // 510
    let per = total / 5; // 102 each from host + 4 guests
    tokio::join!(
        pump(&host_room, per, "h"),
        pump(&guests[0], per, "a"),
        pump(&guests[1], per, "b"),
        pump(&guests[2], per, "c"),
        pump(&guests[3], per, "d"),
    );

    let (_late, mut late_rx) = guest(dir.path(), "Late", &host_room.ticket()).await;
    match expect(&mut late_rx, "welcome", |e| {
        matches!(e, RoomEvent::Welcome { .. })
    })
    .await
    {
        RoomEvent::Welcome { history, .. } => {
            assert_eq!(history.len(), HISTORY_LEN);
            assert_eq!(history.first().map(|m| m.id), Some(11));
            assert_eq!(history.last().map(|m| m.id), Some(510));
        }
        other => panic!("unexpected {other:?}"),
    }

    for g in guests {
        g.leave().await;
    }
    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rate_limited() {
    use myshared_core::ErrorCode;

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

    for i in 0..40 {
        let _ = g1.send_text(format!("c{i}"), format!("spam {i}")).await;
    }
    let mut limited = false;
    for _ in 0..80 {
        if let RoomEvent::ActionFailed { code, .. } = expect(&mut g1_rx, "limit", |e| {
            matches!(e, RoomEvent::ActionFailed { .. })
        })
        .await
        {
            assert_eq!(code, ErrorCode::RateLimited);
            limited = true;
            break;
        }
    }
    assert!(limited, "expected at least one RateLimited failure");

    g1.leave().await;
    host_room.leave().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nickname_change_broadcast() {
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

    g1.set_nickname("Ana".to_string()).await.expect("nick");
    match expect(&mut host_rx, "MemberUpdated", |e| {
        matches!(e, RoomEvent::MemberUpdated { .. })
    })
    .await
    {
        RoomEvent::MemberUpdated {
            member,
            old_nickname,
        } => {
            assert_eq!(member.nickname, "Ana");
            assert_eq!(old_nickname, "A");
        }
        other => panic!("unexpected {other:?}"),
    }

    g1.leave().await;
    host_room.leave().await;
}
