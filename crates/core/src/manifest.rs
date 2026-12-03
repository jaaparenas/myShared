//! Transfer manifest and its CBOR encoding.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use crate::chunk::{self, Hash, MAX_CHUNK, MAX_FILES, MAX_TOTAL_SIZE, MIN_CHUNK};
use crate::serdebytes as sb;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileEntry {
    /// Relative path, `/`-separated.
    pub path: String,
    pub size: u64,
    /// First chunk that contains a byte of this file (`cum_before / chunk_size`).
    pub start_chunk: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SenderInfo {
    pub name: String,
    pub os: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Manifest {
    pub v: u16,
    pub created_at: u64,
    pub chunk_size: u32,
    pub total_size: u64,
    pub total_chunks: u64,
    #[serde(with = "sb::h32")]
    pub root: Hash,
    pub files: Vec<FileEntry>,
    pub sender: SenderInfo,
}

impl Manifest {
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut b = Vec::new();
        ciborium::ser::into_writer(self, &mut b)?;
        Ok(b)
    }

    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        let m: Manifest = ciborium::de::from_reader(b)?;
        m.validate()?;
        Ok(m)
    }

    pub fn validate(&self) -> Result<()> {
        if self.v != 1 {
            bail!("unsupported manifest version {}", self.v);
        }
        if !(MIN_CHUNK..=MAX_CHUNK).contains(&self.chunk_size) {
            bail!("invalid chunk_size {}", self.chunk_size);
        }
        if self.total_size > MAX_TOTAL_SIZE {
            bail!("transfer exceeds the 2 TiB limit");
        }
        if self.files.is_empty() || self.files.len() > MAX_FILES {
            bail!("invalid file count {}", self.files.len());
        }
        if self.total_chunks != chunk::n_chunks(self.total_size, self.chunk_size as u64) {
            bail!("total_chunks does not match total_size");
        }

        let cs = self.chunk_size as u64;
        let mut cum = 0u64;
        for f in &self.files {
            if f.path.is_empty() || f.path.len() > 3800 {
                bail!("invalid file path length");
            }
            if f.start_chunk != cum / cs {
                bail!("non-contiguous file table");
            }
            cum += f.size;
        }
        if cum != self.total_size {
            bail!("file table does not add up to total_size");
        }
        Ok(())
    }

    /// Byte offset at which each file starts in the logical concatenation.
    pub fn file_starts(&self) -> Vec<u64> {
        let mut v = Vec::with_capacity(self.files.len());
        let mut cum = 0u64;
        for f in &self.files {
            v.push(cum);
            cum += f.size;
        }
        v
    }
}

/// Maps a byte range of the logical stream onto one or more files.
///
/// Returns `(file_index, offset_in_file, offset_in_range, len)`.
pub fn map_range(
    files: &[FileEntry],
    starts: &[u64],
    range_start: u64,
    range_len: u64,
) -> Vec<(usize, u64, usize, usize)> {
    let mut out = Vec::new();
    let end = range_start + range_len;
    for (i, f) in files.iter().enumerate() {
        let fs = starts[i];
        if fs >= end {
            break;
        }
        let fe = fs + f.size;
        if fe <= range_start {
            continue;
        }
        let a = std::cmp::max(fs, range_start);
        let b = std::cmp::min(fe, end);
        if b <= a {
            continue;
        }
        out.push((i, a - fs, (a - range_start) as usize, (b - a) as usize));
        if b == end {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, size: u64, start_chunk: u64) -> FileEntry {
        FileEntry {
            path: path.into(),
            size,
            start_chunk,
        }
    }

    #[test]
    fn range_mapping_spans_files() {
        // A = 1.5 chunks, B = 0.5 chunk
        let files = vec![entry("a", 1500, 0), entry("b", 500, 1)];
        let starts = vec![0u64, 1500];
        let m = map_range(&files, &starts, 1000, 1000);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0], (0, 1000, 0, 500));
        assert_eq!(m[1], (1, 0, 500, 500));
    }
}
