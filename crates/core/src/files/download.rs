//! Downloads: verification, retries and progress (`docs/ARCHITECTURE.md` §3.8).

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::error::ErrorCode;
use crate::files::naming::{finalize_download, reserve_download_path};
use crate::fsio;
use crate::limits::{
    CHUNK_RETRIES, CHUNK_SIZE, CHUNK_TIMEOUT, DOWNLOAD_WINDOW, MAX_VERIFY_FAILURES,
};
use crate::merkle::{self, Hash};
use crate::proto::messages::{ClientMsg, FileId, FileMeta};
use crate::room::{hub::HubCmd, DownloadId, RoomEvent};

/// Where chunk requests come from.
#[allow(dead_code)] // Host is used from T34 on
pub(crate) enum Requester {
    /// Guest: send ChunkRequest/ChunkCancel over the control stream.
    Guest(mpsc::Sender<ClientMsg>),
    /// Host: inject as if member 1 sent it.
    Host(mpsc::Sender<HubCmd>),
}

impl Requester {
    async fn request(&self, req_id: u64, file_id: FileId, index: u64) -> Result<(), ErrorCode> {
        let msg = ClientMsg::ChunkRequest {
            req_id,
            file_id,
            index,
        };
        match self {
            Requester::Guest(tx) => tx.send(msg).await.map_err(|_| ErrorCode::NotInRoom),
            Requester::Host(tx) => tx
                .send(HubCmd::FromMember {
                    member: crate::limits::HOST_MEMBER_ID,
                    msg,
                })
                .await
                .map_err(|_| ErrorCode::NotInRoom),
        }
    }

    async fn cancel(&self, req_id: u64) {
        let msg = ClientMsg::ChunkCancel { req_id };
        match self {
            Requester::Guest(tx) => {
                let _ = tx.try_send(msg);
            }
            Requester::Host(tx) => {
                let _ = tx.try_send(HubCmd::FromMember {
                    member: crate::limits::HOST_MEMBER_ID,
                    msg,
                });
            }
        }
    }
}

/// One delivered chunk: sibling hashes plus the raw data.
pub(crate) type ChunkResult = Result<(Vec<Hash>, Vec<u8>), ErrorCode>;

pub(crate) struct Pending {
    pub download_id: DownloadId,
    #[allow(dead_code)] // useful for diagnostics and used from T33 on
    pub file_id: FileId,
    pub index: u64,
    pub chunk_len: usize,
    pub tx: oneshot::Sender<ChunkResult>,
}

pub(crate) struct DownloadRegistry {
    pending: Mutex<HashMap<u64, Pending>>,
    next_req_id: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    }
}

impl DownloadRegistry {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            next_req_id: AtomicU64::new(1),
        }
    }

    pub fn register(&self, pending: Pending) -> u64 {
        let req_id = self.next_req_id.fetch_add(1, Ordering::SeqCst);
        lock(&self.pending).insert(req_id, pending);
        req_id
    }

    pub fn lookup_len(&self, req_id: u64) -> Option<(u64, usize)> {
        lock(&self.pending)
            .get(&req_id)
            .map(|p| (p.index, p.chunk_len))
    }

    pub fn deliver(&self, req_id: u64, index: u64, proof: Vec<Hash>, data: Vec<u8>) {
        let Some(pending) = lock(&self.pending).remove(&req_id) else {
            return;
        };
        if pending.index != index || pending.chunk_len != data.len() {
            let _ = pending.tx.send(Err(ErrorCode::Corrupted));
            return;
        }
        let _ = pending.tx.send(Ok((proof, data)));
    }

    pub fn fail(&self, req_id: u64, code: ErrorCode) {
        if let Some(pending) = lock(&self.pending).remove(&req_id) {
            let _ = pending.tx.send(Err(code));
        }
    }

    /// Fails every in-flight request of one download (used on `FileGone`).
    pub fn fail_download(&self, download_id: DownloadId, code: ErrorCode) {
        let ids: Vec<u64> = lock(&self.pending)
            .iter()
            .filter(|(_, p)| p.download_id == download_id)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.fail(id, code);
        }
    }

    pub fn forget(&self, req_id: u64) {
        lock(&self.pending).remove(&req_id);
    }
}

impl Default for DownloadRegistry {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) struct DownloadJob {
    pub download_id: DownloadId,
    pub file_id: FileId,
    pub meta: FileMeta,
    pub download_dir: PathBuf,
    pub events: UnboundedSender<RoomEvent>,
    pub registry: Arc<DownloadRegistry>,
    pub requester: Requester,
    pub cancel: CancellationToken,
}

enum Outcome {
    Finished(PathBuf),
    Cancelled,
    Failed(ErrorCode),
}

fn emit(events: &UnboundedSender<RoomEvent>, event: RoomEvent) {
    let _ = events.send(event);
}

pub(crate) async fn run_download(job: DownloadJob) {
    let download_id = job.download_id;
    let file_id = job.file_id;
    match download_inner(&job).await {
        Outcome::Finished(path) => emit(
            &job.events,
            RoomEvent::DownloadFinished {
                download_id,
                file_id,
                path,
            },
        ),
        Outcome::Cancelled => emit(
            &job.events,
            RoomEvent::DownloadCancelled {
                download_id,
                file_id,
            },
        ),
        Outcome::Failed(code) => emit(
            &job.events,
            RoomEvent::DownloadFailed {
                download_id,
                file_id,
                code,
            },
        ),
    }
}

async fn download_inner(job: &DownloadJob) -> Outcome {
    let meta = &job.meta;
    let size = meta.size;
    let n = meta.total_chunks;
    let chunk_size = u64::from(CHUNK_SIZE);

    let name = meta.name.clone();
    let (final_path, part, handle) = match reserve_download_path(&job.download_dir, &name) {
        Ok(v) => v,
        Err(_) => return Outcome::Failed(ErrorCode::Disk),
    };
    emit(
        &job.events,
        RoomEvent::DownloadStarted {
            download_id: job.download_id,
            file_id: job.file_id,
            path: final_path.clone(),
        },
    );
    let Ok(n_usize) = usize::try_from(n) else {
        drop(handle);
        let _ = std::fs::remove_file(&part);
        return Outcome::Failed(ErrorCode::Internal);
    };
    if handle.set_len(size).is_err() {
        drop(handle);
        let _ = std::fs::remove_file(&part);
        return Outcome::Failed(ErrorCode::Disk);
    }
    let handle = Arc::new(handle);

    let mut queue: VecDeque<u64> = (0..n).collect();
    let mut attempts: Vec<u32> = vec![0; n_usize];
    let mut delayed: Vec<(tokio::time::Instant, u64)> = Vec::new();
    let mut verify_failures: u32 = 0;
    let mut done_bytes: u64 = 0;
    let mut last_progress = tokio::time::Instant::now();
    let mut bytes_since = 0u64;
    let mut inflight: JoinSet<(u64, u64, ChunkResult)> = JoinSet::new();
    let mut inflight_ids: Vec<u64> = Vec::new();

    macro_rules! cleanup {
        () => {{
            for id in inflight_ids.iter() {
                job.requester.cancel(*id).await;
            }
            inflight.abort_all();
            while inflight.join_next().await.is_some() {}
            drop(handle);
            let _ = std::fs::remove_file(&part);
        }};
    }

    loop {
        if job.cancel.is_cancelled() {
            cleanup!();
            return Outcome::Cancelled;
        }

        // Retries whose backoff elapsed.
        let now = tokio::time::Instant::now();
        let mut i = 0;
        while i < delayed.len() {
            if delayed[i].0 <= now {
                let (_, idx) = delayed.remove(i);
                queue.push_back(idx);
            } else {
                i += 1;
            }
        }

        // Fill the window.
        while inflight.len() < DOWNLOAD_WINDOW {
            let Some(idx) = queue.pop_front() else { break };
            let len = merkle::chunk_len(size, chunk_size, idx);
            if len == 0 {
                continue;
            }
            let (tx, rx) = oneshot::channel();
            let req_id = job.registry.register(Pending {
                download_id: job.download_id,
                file_id: job.file_id,
                index: idx,
                chunk_len: len,
                tx,
            });
            if job
                .requester
                .request(req_id, job.file_id, idx)
                .await
                .is_err()
            {
                job.registry.forget(req_id);
                cleanup!();
                return Outcome::Failed(ErrorCode::NotInRoom);
            }
            inflight_ids.push(req_id);
            inflight.spawn(async move {
                let res = match tokio::time::timeout(CHUNK_TIMEOUT, rx).await {
                    Ok(Ok(res)) => res,
                    Ok(Err(_)) => Err(ErrorCode::Internal),
                    Err(_) => Err(ErrorCode::Timeout),
                };
                (idx, req_id, res)
            });
        }

        if inflight.is_empty() {
            if queue.is_empty() && delayed.is_empty() {
                break;
            }
            if let Some(next) = delayed.iter().map(|(t, _)| *t).min() {
                tokio::time::sleep_until(next).await;
            }
            continue;
        }

        let joined = tokio::select! {
            _ = job.cancel.cancelled() => {
                cleanup!();
                return Outcome::Cancelled;
            }
            joined = inflight.join_next() => joined,
        };
        let Some(joined) = joined else { continue };
        let Ok((idx, req_id, res)) = joined else {
            continue;
        };
        inflight_ids.retain(|id| *id != req_id);
        let expected = merkle::chunk_len(size, chunk_size, idx);

        match res {
            Ok((proof, data))
                if data.len() == expected
                    && merkle::verify_chunk(&meta.root, n, idx, &data, &proof) =>
            {
                let handle = handle.clone();
                let offset = idx.saturating_mul(chunk_size);
                let written = tokio::task::spawn_blocking(move || {
                    fsio::pwrite_all(&handle, &data, offset).map(|()| data.len())
                })
                .await;
                match written {
                    Ok(Ok(written)) => {
                        done_bytes += written as u64;
                        bytes_since += written as u64;
                        let elapsed = last_progress.elapsed();
                        if elapsed >= Duration::from_millis(250) || done_bytes >= size {
                            let secs = elapsed.as_secs_f64().max(0.001);
                            let bps = (bytes_since as f64 / secs) as u64;
                            last_progress = tokio::time::Instant::now();
                            bytes_since = 0;
                            emit(
                                &job.events,
                                RoomEvent::DownloadProgress {
                                    download_id: job.download_id,
                                    file_id: job.file_id,
                                    done_bytes,
                                    total_bytes: size,
                                    bytes_per_sec: bps,
                                },
                            );
                        }
                    }
                    _ => {
                        cleanup!();
                        return Outcome::Failed(ErrorCode::Disk);
                    }
                }
            }
            Ok(_) => {
                // Wrong length, wrong proof or tampered data.
                verify_failures += 1;
                if verify_failures >= MAX_VERIFY_FAILURES {
                    cleanup!();
                    return Outcome::Failed(ErrorCode::Corrupted);
                }
                queue.push_back(idx);
            }
            Err(ErrorCode::FileGone) => {
                cleanup!();
                return Outcome::Failed(ErrorCode::FileGone);
            }
            Err(ErrorCode::FileChanged) => {
                cleanup!();
                return Outcome::Failed(ErrorCode::FileChanged);
            }
            Err(_) => {
                job.registry.forget(req_id);
                let a = attempts.get_mut(usize::try_from(idx).unwrap_or(0));
                let attempts_for = match a {
                    Some(a) => a,
                    None => {
                        cleanup!();
                        return Outcome::Failed(ErrorCode::Internal);
                    }
                };
                *attempts_for += 1;
                if *attempts_for > CHUNK_RETRIES {
                    cleanup!();
                    return Outcome::Failed(ErrorCode::Timeout);
                }
                let backoff = Duration::from_millis(300u64 * (1 << (*attempts_for).min(4)));
                let backoff = backoff.min(Duration::from_secs(5));
                delayed.push((tokio::time::Instant::now() + backoff, idx));
            }
        }
    }

    if let Err(_err) = handle.sync_all() {
        drop(handle);
        let _ = std::fs::remove_file(&part);
        return Outcome::Failed(ErrorCode::Disk);
    }
    // Windows cannot rename an open file: drop every handle first.
    drop(handle);
    match finalize_download(&part, &final_path) {
        Ok(used) => Outcome::Finished(used),
        Err(_) => {
            let _ = std::fs::remove_file(&part);
            Outcome::Failed(ErrorCode::Disk)
        }
    }
}
