//! Read side of the `.msi` Merkle index (memory mapped).

use std::fs::File;
use std::path::Path;

use anyhow::{bail, Context, Result};
use memmap2::Mmap;

use crate::chunk::{Hash, HASH_LEN, HEADER_LEN};

pub struct Index {
    mmap: Mmap,
    chunk_size: u32,
    n_chunks: u64,
    root: Hash,
    counts: Vec<u64>,
    starts: Vec<u64>,
}

impl Index {
    pub fn open(path: &Path) -> Result<Self> {
        let f = File::open(path).with_context(|| format!("open {}", path.display()))?;
        let len = f.metadata()?.len();
        if len < HEADER_LEN as u64 {
            bail!("index too short");
        }
        // SAFETY: read-only mapping of a file we own; no other writer.
        let mmap = unsafe { Mmap::map(&f)? };

        if &mmap[0..4] != b"MSIX" {
            bail!("bad index magic");
        }
        let version = u16::from_le_bytes([mmap[4], mmap[5]]);
        if version != 1 {
            bail!("unsupported index version {version}");
        }
        if mmap[6] as usize != HASH_LEN {
            bail!("unsupported hash length");
        }
        let chunk_size = u32::from_le_bytes(mmap[8..12].try_into().unwrap());
        let n_chunks = u64::from_le_bytes(mmap[12..20].try_into().unwrap());
        let root: Hash = mmap[20..52].try_into().unwrap();

        if n_chunks == 0 {
            return Ok(Self {
                mmap,
                chunk_size,
                n_chunks,
                root,
                counts: vec![0],
                starts: vec![HEADER_LEN as u64],
            });
        }
        if n_chunks > u32::MAX as u64 {
            bail!("too many chunks");
        }

        let mut counts = vec![n_chunks];
        while *counts.last().unwrap() > 1 {
            let prev = *counts.last().unwrap();
            counts.push(prev.div_ceil(2));
        }
        let mut starts = Vec::with_capacity(counts.len());
        let mut cur = HEADER_LEN as u64;
        for &c in &counts {
            starts.push(cur);
            cur += c * HASH_LEN as u64;
        }
        if len < cur {
            bail!("index truncated: expected {} bytes, got {len}", cur);
        }

        Ok(Self {
            mmap,
            chunk_size,
            n_chunks,
            root,
            counts,
            starts,
        })
    }

    pub fn n_chunks(&self) -> u64 {
        self.n_chunks
    }

    pub fn chunk_size(&self) -> u32 {
        self.chunk_size
    }

    pub fn root(&self) -> Hash {
        self.root
    }

    pub fn levels(&self) -> usize {
        self.counts.len()
    }

    pub fn count(&self, level: usize) -> u64 {
        self.counts[level]
    }

    fn hash(&self, level: usize, i: u64) -> Hash {
        let off = self.starts[level] + i * HASH_LEN as u64;
        self.mmap[off as usize..off as usize + HASH_LEN]
            .try_into()
            .unwrap()
    }

    /// Returns `(side_bits, siblings)`. Bit `k` set means sibling `k` is on the left.
    pub fn proof(&self, idx: u64) -> (u32, Vec<Hash>) {
        let mut bits = 0u32;
        let mut out = Vec::new();
        if self.n_chunks == 0 {
            return (0, out);
        }
        let mut i = idx;
        for level in 0..self.counts.len().saturating_sub(1) {
            let n = self.counts[level];
            let sib = i ^ 1;
            if sib < n {
                if i & 1 == 1 {
                    bits |= 1u32 << out.len();
                }
                out.push(self.hash(level, sib));
            }
            i /= 2;
        }
        (bits, out)
    }
}
