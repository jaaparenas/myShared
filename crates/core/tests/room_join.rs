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
