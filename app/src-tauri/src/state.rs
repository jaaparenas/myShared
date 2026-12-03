//! Application state: at most one active room per process.

use std::sync::atomic::{AtomicU32, Ordering};

use myshared_core::Room;

pub struct ActiveRoom {
    #[allow(dead_code)] // kept for diagnostics; the envelope carries the seq
    pub seq: u32,
    pub room: Room,
    pub forwarder: tauri::async_runtime::JoinHandle<()>,
}

#[derive(Default)]
pub struct AppState {
    pub active: tokio::sync::Mutex<Option<ActiveRoom>>,
    pub seq: AtomicU32,
}

impl AppState {
    pub fn next_seq(&self) -> u32 {
        self.seq.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Leaves the current room (if any). Safe to call many times.
    pub async fn leave_current(&self) {
        let taken = self.active.lock().await.take();
        if let Some(a) = taken {
            a.room.leave().await;
            // The forwarder ends by itself after the Closed event; give it 2 s, then abort.
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), a.forwarder).await;
        }
    }
}
