//! On-disk transfer state, used to resume after a crash or a restart.
//!
//! Layout (single file):
//!   `<dest>.part`          partial data
//!   `<dest>.myshared/`     meta.cbor + have.bin
//!
//! The bitmap is only ever written **after** the data file has been fsynced, so
//! a bit set on disk always means "these bytes are durable".

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::bitmap::Bitmap;
use crate::chunk::Hash;
use crate::serdebytes as sb;

#[derive(Serialize, Deserialize)]
struct Meta {
    v: u16,
    #[serde(with = "sb::h32")]
    mh: Hash,
    n_chunks: u64,
    chunk_size: u32,
    total_size: u64,
    dest: String,
}

pub struct TransferState {
    dir: PathBuf,
    pub bitmap: Bitmap,
}

impl TransferState {
    pub fn part_path(dest: &Path) -> PathBuf {
        with_suffix(dest, ".part")
    }

    pub fn dir_for(dest: &Path) -> PathBuf {
        with_suffix(dest, ".myshared")
    }

    /// Removes the partial data and the state directory, if any.
    pub fn wipe(dest: &Path) {
        let _ = fs::remove_dir_all(Self::dir_for(dest));
        let _ = fs::remove_file(Self::part_path(dest));
    }

    /// Creates fresh state in `dir`.
    pub fn create(
        dir: &Path,
        dest: &Path,
        mh: &Hash,
        n_chunks: u64,
        chunk_size: u32,
        total_size: u64,
    ) -> Result<Self> {
        if dir.exists() {
            fs::remove_dir_all(dir).ok();
        }
        fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        let meta = Meta {
            v: 1,
            mh: *mh,
            n_chunks,
            chunk_size,
            total_size,
            dest: dest.display().to_string(),
        };
        let mut buf = Vec::new();
        ciborium::ser::into_writer(&meta, &mut buf)?;
        write_atomic(&dir.join("meta.cbor"), &buf)?;

        let state = Self {
            dir: dir.to_path_buf(),
            bitmap: Bitmap::new(n_chunks),
        };
        state.save()?;
        Ok(state)
    }

    /// Loads existing state. Returns `None` when there is nothing to resume.
    pub fn open(dir: &Path, mh: &Hash, n_chunks: u64) -> Result<Option<Self>> {
        let meta_path = dir.join("meta.cbor");
        if !meta_path.exists() {
            return Ok(None);
        }
        let raw = fs::read(&meta_path).with_context(|| format!("read {}", meta_path.display()))?;
        let meta: Meta = match ciborium::de::from_reader(raw.as_slice()) {
            Ok(m) => m,
            Err(_) => return Ok(None),
        };
        if meta.v != 1 || meta.mh != *mh || meta.n_chunks != n_chunks {
            return Ok(None);
        }
        let bytes = fs::read(dir.join("have.bin")).unwrap_or_default();
        let bitmap = Bitmap::from_bytes(bytes, n_chunks).unwrap_or_else(|| Bitmap::new(n_chunks));
        Ok(Some(Self {
            dir: dir.to_path_buf(),
            bitmap,
        }))
    }

    pub fn save(&self) -> Result<()> {
        write_atomic(&self.dir.join("have.bin"), self.bitmap.as_bytes())
    }

    pub fn remove_dir(&self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

/// write tmp -> fsync -> rename, so a crash never leaves a half-written bitmap.
fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = with_suffix(path, ".tmp");
    {
        use std::io::Write;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}
