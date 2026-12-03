//! Files this member shares (`docs/ARCHITECTURE.md` §3.7).

use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::error::ErrorCode;
use crate::fsio;
use crate::index::Index;
use crate::limits::{CHUNK_SIZE, MAX_INFLIGHT_PER_OWNER};
use crate::merkle;
use crate::proto::chunk_stream::encode_header;
use crate::proto::messages::{FileId, FileMeta};

pub struct SharedFile {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: Option<SystemTime>,
    pub index: Index,
    pub index_path: PathBuf,
    pub meta: FileMeta,
    /// One open handle per shared file (positional reads, no reopening).
    pub handle: Arc<File>,
    /// Shared by all files of one owner (`MAX_INFLIGHT_PER_OWNER`).
    pub permits: Arc<Semaphore>,
}

impl std::fmt::Debug for SharedFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedFile")
            .field("size", &self.size)
            .field("index_path", &self.index_path)
            .finish_non_exhaustive()
    }
}

pub struct SharedFiles {
    /// `client_msg_id` → file until the hub echo binds it to a `FileId`.
    pending: Mutex<HashMap<String, Arc<SharedFile>>>,
    bound: Mutex<HashMap<FileId, Arc<SharedFile>>>,
    serve_permits: Arc<Semaphore>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    }
}

impl Default for SharedFiles {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedFiles {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            bound: Mutex::new(HashMap::new()),
            serve_permits: Arc::new(Semaphore::new(MAX_INFLIGHT_PER_OWNER)),
        }
    }

    pub fn add_pending(&self, client_msg_id: String, file: Arc<SharedFile>) {
        lock(&self.pending).insert(client_msg_id, file);
    }

    /// Moves the pending entry to the bound map once the echo arrives.
    pub fn bind(&self, client_msg_id: &str, file_id: FileId) -> Option<Arc<SharedFile>> {
        let file = lock(&self.pending).remove(client_msg_id)?;
        lock(&self.bound).insert(file_id, file.clone());
        Some(file)
    }

    pub fn get(&self, file_id: FileId) -> Option<Arc<SharedFile>> {
        lock(&self.bound).get(&file_id).cloned()
    }

    /// Removes and returns the `.msi` path so the caller can delete it.
    pub fn remove(&self, file_id: FileId) -> Option<Arc<SharedFile>> {
        lock(&self.bound).remove(&file_id)
    }

    pub fn clear(&self) {
        lock(&self.pending).clear();
        lock(&self.bound).clear();
    }

    /// The per-owner serve semaphore, stored in every `SharedFile`.
    pub fn permits(&self) -> Arc<Semaphore> {
        self.serve_permits.clone()
    }
}

/// Reads chunk `index`, checks the file is unchanged, then writes
/// header + proof + data on a new unidirectional stream.
pub async fn serve_chunk(
    conn: &iroh::endpoint::Connection,
    stream_id: u64,
    file: Arc<SharedFile>,
    index: u64,
) -> Result<(), ErrorCode> {
    let meta = std::fs::metadata(&file.path).map_err(|_| ErrorCode::FileGone)?;
    if meta.len() != file.size {
        return Err(ErrorCode::FileChanged);
    }
    if let (Some(recorded), Ok(current)) = (file.mtime, meta.modified()) {
        if current != recorded {
            return Err(ErrorCode::FileChanged);
        }
    }
    let chunk_size = u64::from(CHUNK_SIZE);
    let len = merkle::chunk_len(file.size, chunk_size, index);
    if len == 0 || index >= file.index.n_chunks() {
        return Err(ErrorCode::Internal);
    }
    let proof = file.index.proof(index);
    let offset = index.saturating_mul(chunk_size);

    let _permit: OwnedSemaphorePermit = file
        .permits
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| ErrorCode::Internal)?;

    let handle = file.handle.clone();
    let data = tokio::task::spawn_blocking(move || {
        let mut buf = vec![0u8; len];
        fsio::pread_exact(&handle, &mut buf, offset)?;
        Ok::<Vec<u8>, std::io::Error>(buf)
    })
    .await
    .map_err(|_| ErrorCode::Disk)?
    .map_err(|_| ErrorCode::Disk)?;

    let mut send = conn.open_uni().await.map_err(|_| ErrorCode::FileGone)?;
    send.write_all(&encode_header(stream_id, index, &proof))
        .await
        .map_err(|_| ErrorCode::FileGone)?;
    send.write_all(&data)
        .await
        .map_err(|_| ErrorCode::FileGone)?;
    let _ = send.finish();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy(cid: &str) -> Arc<SharedFile> {
        // Build a real (tiny) index so `Index::open` succeeds.
        let dir = tempfile::tempdir().expect("tempdir");
        let src = dir.path().join("a.bin");
        std::fs::write(&src, b"hello").expect("write");
        let msi = dir.path().join("a.msi");
        let root = crate::merkle::build_index(&src, &msi, &mut |_, _| {}).expect("index");
        let index = Index::open(&msi).expect("open");
        let handle = Arc::new(File::open(&src).expect("open"));
        Arc::new(SharedFile {
            path: src,
            size: 5,
            mtime: None,
            index,
            index_path: msi,
            handle,
            permits: Arc::new(Semaphore::new(MAX_INFLIGHT_PER_OWNER)),
            meta: FileMeta {
                name: cid.to_string(),
                size: 5,
                chunk_size: crate::limits::CHUNK_SIZE,
                total_chunks: 1,
                root,
            },
        })
    }

    #[test]
    fn bind_moves_pending_to_bound() {
        let shared = SharedFiles::new();
        let file = dummy("cid-1");
        shared.add_pending("cid-1".to_string(), file.clone());
        assert!(shared.get(7).is_none());
        assert!(shared.bind("cid-1", 7).is_some());
        assert!(shared.get(7).is_some());
        assert!(
            shared.bind("cid-1", 7).is_none(),
            "pending entry is consumed"
        );
        assert!(shared.remove(7).is_some());
        assert!(shared.get(7).is_none());
    }
}
