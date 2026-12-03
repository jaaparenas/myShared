//! Read side of the `.msi` Merkle index (`docs/PROTOCOL.md` §6.1).
//!
//! Memory-mapped, read-only, local only (never sent on the wire).

use std::fs::File;
use std::path::Path;

use memmap2::Mmap;

use crate::error::{CoreError, ErrorCode};
use crate::limits::CHUNK_SIZE;
use crate::merkle::{level_counts, Hash, HASH_LEN, HEADER_LEN, INDEX_VERSION, MAGIC};

pub struct Index {
    mmap: Mmap,
    n_chunks: u64,
    root: Hash,
    /// Offset of level 0 (first leaf hash) in the file.
    data_start: usize,
    /// Offset of each level's first hash.
    starts: Vec<usize>,
    counts: Vec<u64>,
}

fn invalid() -> CoreError {
    CoreError::Code(ErrorCode::Corrupted)
}

impl Index {
    pub fn open(path: &Path) -> Result<Self, CoreError> {
        let f = File::open(path)?;
        let len = f.metadata()?.len();
        if len < HEADER_LEN as u64 {
            return Err(invalid());
        }
        // SAFETY: the file is private to this process (a cache file we created
        // ourselves), opened read-only, and never truncated while mapped.
        let mmap = unsafe { Mmap::map(&f)? };

        if &mmap[0..4] != MAGIC {
            return Err(invalid());
        }
        if u16::from_le_bytes([mmap[4], mmap[5]]) != INDEX_VERSION {
            return Err(invalid());
        }
        if mmap[6] as usize != HASH_LEN {
            return Err(invalid());
        }
        if u32::from_le_bytes([mmap[8], mmap[9], mmap[10], mmap[11]]) != CHUNK_SIZE {
            return Err(invalid());
        }
        let n_chunks = u64::from_le_bytes(
            mmap[12..20]
                .try_into()
                .map_err(|_| CoreError::Code(ErrorCode::Internal))?,
        );
        if n_chunks == 0 {
            return Err(invalid());
        }
        let root: Hash = mmap[20..52]
            .try_into()
            .map_err(|_| CoreError::Code(ErrorCode::Internal))?;

        let counts = level_counts(n_chunks);
        let mut starts = Vec::with_capacity(counts.len());
        let mut offset = HEADER_LEN;
        for c in &counts {
            starts.push(offset);
            let bytes = usize::try_from(*c)
                .ok()
                .and_then(|c| c.checked_mul(HASH_LEN))
                .ok_or_else(invalid)?;
            offset = offset.checked_add(bytes).ok_or_else(invalid)?;
        }
        if len != offset as u64 {
            return Err(invalid());
        }

        Ok(Self {
            mmap,
            n_chunks,
            root,
            data_start: HEADER_LEN,
            starts,
            counts,
        })
    }

    fn hash_at(&self, level: usize, index: u64) -> Option<Hash> {
        let count = *self.counts.get(level)?;
        if index >= count {
            return None;
        }
        let off = *self.starts.get(level)?;
        let start = off.checked_add(usize::try_from(index).ok()?.checked_mul(HASH_LEN)?)?;
        let end = start.checked_add(HASH_LEN)?;
        let slice = self.mmap.get(start..end)?;
        slice.try_into().ok()
    }

    pub fn root(&self) -> Hash {
        self.root
    }

    pub fn n_chunks(&self) -> u64 {
        self.n_chunks
    }

    /// Sibling hashes for `index`, leaf level upward (`docs/PROTOCOL.md` §6).
    pub fn proof(&self, index: u64) -> Vec<Hash> {
        let mut proof = Vec::new();
        if index >= self.n_chunks {
            return proof;
        }
        let mut i = index;
        let mut level = 0usize;
        let mut count = self.n_chunks;
        while count > 1 {
            let sib = i ^ 1;
            if sib < count {
                match self.hash_at(level, sib) {
                    Some(h) => proof.push(h),
                    None => return Vec::new(),
                }
            }
            i >>= 1;
            count = count.div_ceil(2);
            level += 1;
        }
        proof
    }

    /// Offset (in the file) of the first leaf hash; kept for tests and tooling.
    pub fn data_offset(&self) -> usize {
        self.data_start
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merkle::{build_index, leaf_hash, verify_chunk};

    fn write_src(dir: &Path, len: usize, seed: u64) -> std::path::PathBuf {
        let mut s = seed | 1;
        let mut v = Vec::with_capacity(len);
        for _ in 0..len {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            v.push((s >> 33) as u8);
        }
        let p = dir.join("src.bin");
        std::fs::write(&p, &v).expect("write src");
        p
    }

    #[test]
    fn open_rejects_truncated() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = dir.path().join("x.msi");
        std::fs::write(&p, b"MSI").expect("write");
        assert!(Index::open(&p).is_err());
    }

    #[test]
    fn open_rejects_bad_magic() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = dir.path().join("x.msi");
        let mut fake = vec![0u8; HEADER_LEN];
        fake[0..4].copy_from_slice(b"XXXX");
        std::fs::write(&p, &fake).expect("write");
        assert!(Index::open(&p).is_err());
    }

    #[test]
    fn open_and_proof_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = write_src(dir.path(), 3 * CHUNK_SIZE as usize + 42, 11);
        let msi = dir.path().join("src.msi");
        let root = build_index(&src, &msi, &mut |_, _| {}).expect("index");
        let idx = Index::open(&msi).expect("open index");
        assert_eq!(idx.n_chunks(), 4);
        assert_eq!(idx.root(), root);
        assert_eq!(idx.data_offset(), HEADER_LEN);

        let data = std::fs::read(&src).expect("read src");
        let chunk = CHUNK_SIZE as usize;
        for i in 0..4u64 {
            let start = i as usize * chunk;
            let end = (start + chunk).min(data.len());
            let proof = idx.proof(i);
            assert!(verify_chunk(&root, 4, i, &data[start..end], &proof));
        }
        assert_eq!(leaf_hash(b"x").len(), 32);
        assert!(idx.proof(9).is_empty());
    }
}
