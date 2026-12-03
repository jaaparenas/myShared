//! Progress events. The core never prints; it emits these.

use tokio::sync::broadcast;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Indexing,
    Waiting,
    Connecting,
    Transfer,
    Verifying,
    Finalizing,
}

#[derive(Clone, Debug)]
pub enum TransferEvent {
    Phase(Phase),
    Progress {
        phase: Phase,
        done_bytes: u64,
        total_bytes: u64,
        bps: u64,
        eta_secs: Option<u64>,
    },
    Done {
        elapsed_secs: f64,
        avg_bps: u64,
    },
}

#[derive(Clone)]
pub struct Progress {
    tx: Option<broadcast::Sender<TransferEvent>>,
}

impl Progress {
    pub fn silent() -> Self {
        Self { tx: None }
    }

    pub fn channel() -> (Self, broadcast::Receiver<TransferEvent>) {
        let (tx, rx) = broadcast::channel(256);
        (Self { tx: Some(tx) }, rx)
    }

    pub fn emit(&self, ev: TransferEvent) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(ev);
        }
    }

    pub fn phase(&self, p: Phase) {
        self.emit(TransferEvent::Phase(p));
    }
}
