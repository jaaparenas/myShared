//! Chunk hashing and the binary Merkle tree over chunks.
//!
//! leaf(i)   = BLAKE3(0x00 || chunk_i)
//! node(l,r) = BLAKE3(0x01 || l || r)
//!
//! Odd node counts promote the last element to the next level unchanged.
//!
//! A chunk is 1 MiB of the *logical concatenation* of all files, so a chunk may
//! span two files.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rayon::prelude::*;

use crate::fsio;

pub const LEAF_DOMAIN: u8 = 0x00;
pub const NODE_DOMAIN: u8 = 0x01;
pub const EMPTY_DOMAIN: u8 = 0x02;

pub const HEADER_LEN: usize = 52;
pub const HASH_LEN: usize = 32;
pub const MAX_TOTAL_SIZE: u64 = 2 * 1024 * 1024 * 1024 * 1024; // 2 TiB
pub const MIN_CHUNK: u32 = 64 * 1024;
pub const MAX_CHUNK: u32 = 16 * 1024 * 1024;
pub const MAX_FILES: usize = 10_000;

pub type Hash = [u8; 32];

pub fn leaf_hash(data: &[u8]) -> Hash {
    let mut h = blake3::Hasher::new();
    h.update(&[LEAF_DOMAIN]);
    h.update(data);
    *h.finalize().as_bytes()
}

pub fn node_hash(left: &Hash, right: &Hash) -> Hash {
    let mut h = blake3::Hasher::new();
    h.update(&[NODE_DOMAIN]);
    h.update(left);
    h.update(right);
    *h.finalize().as_bytes()
}

pub fn empty_root() -> Hash {
    let mut h = blake3::Hasher::new();
    h.update(&[EMPTY_DOMAIN]);
    *h.finalize().as_bytes()
}

pub fn n_chunks(total_size: u64, chunk_size: u64) -> u64 {
    if total_size == 0 {
        0
    } else {
        total_size.div_ceil(chunk_size)
    }
}

/// Length in bytes of chunk `idx`.
pub fn chunk_len(total_size: u64, chunk_size: u64, idx: u64) -> usize {
    let off = idx * chunk_size;
    if off >= total_size {
        return 0;
    }
    std::cmp::min(chunk_size, total_size - off) as usize
}

pub fn header_bytes(chunk_size: u32, n: u64, root: &Hash) -> [u8; HEADER_LEN] {
    let mut b = [0u8; HEADER_LEN];
    b[0..4].copy_from_slice(b"MSIX");
    b[4..6].copy_from_slice(&1u16.to_le_bytes());
    b[6] = HASH_LEN as u8;
    b[7] = 0;
    b[8..12].copy_from_slice(&chunk_size.to_le_bytes());
    b[12..20].copy_from_slice(&n.to_le_bytes());
    b[20..52].copy_from_slice(root);
    b
}

/// Sequential reader over the logical concatenation of several files.
struct ConcatReader {
    sources: Vec<(PathBuf, u64)>,
    idx: usize,
    off: u64,
    total: u64,
}

impl ConcatReader {
    fn new(sources: &[(PathBuf, u64)]) -> Result<Self> {
        let total: u64 = sources.iter().map(|(_, s)| *s).sum();
        if total > MAX_TOTAL_SIZE {
            bail!("transfer exceeds the 2 TiB limit");
        }
        if sources.len() > MAX_FILES {
            bail!("too many files (max {MAX_FILES})");
        }
        // Validate that every source is readable and has the advertised size.
        for (p, size) in sources {
            let meta = std::fs::metadata(p).with_context(|| format!("stat {}", p.display()))?;
            if meta.len() != *size {
                bail!("{} changed size while indexing", p.display());
            }
        }
        Ok(Self {
            sources: sources.to_vec(),
            idx: 0,
            off: 0,
            total,
        })
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
        let mut done = 0usize;
        while done < buf.len() {
            if self.idx >= self.sources.len() {
                bail!("unexpected end of concatenated sources");
            }
            let (path, size) = &self.sources[self.idx];
            if self.off >= *size {
                self.idx += 1;
                self.off = 0;
                continue;
            }
            let want = std::cmp::min((buf.len() - done) as u64, size - self.off) as usize;
            let f = File::open(path).with_context(|| format!("open {}", path.display()))?;
            fsio::pread_exact(&f, &mut buf[done..done + want], self.off)?;
            self.off += want as u64;
            done += want;
            if self.off >= *size {
                self.idx += 1;
                self.off = 0;
            }
        }
        Ok(())
    }

    fn total(&self) -> u64 {
        self.total
    }
}

/// Builds the `.msi` index for a single file.
pub fn build_msi(src: &Path, chunk_size: u32, out: &Path) -> Result<Hash> {
    let size = std::fs::metadata(src)?.len();
    build_msi_multi(&[(src.to_path_buf(), size)], chunk_size, out)
}

/// Builds the `.msi` index over the logical concatenation of `sources`.
pub fn build_msi_multi(sources: &[(PathBuf, u64)], chunk_size: u32, out: &Path) -> Result<Hash> {
    if chunk_size == 0 || chunk_size > MAX_CHUNK {
        bail!("invalid chunk_size: {chunk_size}");
    }
    let mut reader = ConcatReader::new(sources)?;
    let total = reader.total();
    let cs = chunk_size as usize;
    let n = n_chunks(total, chunk_size as u64);

    let mut w = File::create(out).with_context(|| format!("create {}", out.display()))?;
    if n == 0 {
        let root = empty_root();
        w.write_all(&header_bytes(chunk_size, 0, &root))?;
        w.sync_all()?;
        return Ok(root);
    }

    // Header placeholder; level 0 starts at HEADER_LEN.
    w.write_all(&[0u8; HEADER_LEN])?;

    // --- level 0: hash 16 chunks at a time ---
    let mut buf = vec![0u8; cs * 16];
    let mut remaining = total;
    while remaining > 0 {
        let want = std::cmp::min(buf.len() as u64, remaining) as usize;
        reader.read_exact(&mut buf[..want])?;
        let hashes: Vec<Hash> = buf[..want].par_chunks(cs).map(leaf_hash).collect();
        for h in &hashes {
            w.write_all(h)?;
        }
        remaining -= want as u64;
    }
    w.flush()?;

    // --- level sizes and offsets ---
    let mut counts = vec![n];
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
    w.set_len(cur)?;
    drop(w);

    let rw = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(out)
        .with_context(|| format!("reopen {}", out.display()))?;

    // --- reduce levels ---
    let mut pair = [0u8; 64];
    for level in 1..counts.len() {
        let prev_n = counts[level - 1];
        let prev_off = starts[level - 1];
        let dst_off = starts[level];
        for i in 0..prev_n.div_ceil(2) {
            let a = prev_off + (2 * i) * HASH_LEN as u64;
            fsio::pread_exact(&rw, &mut pair[..HASH_LEN], a)?;
            let left: Hash = pair[..HASH_LEN].try_into().unwrap();
            let h = if 2 * i + 1 < prev_n {
                fsio::pread_exact(&rw, &mut pair[HASH_LEN..], a + HASH_LEN as u64)?;
                let right: Hash = pair[HASH_LEN..].try_into().unwrap();
                node_hash(&left, &right)
            } else {
                left
            };
            fsio::pwrite_all(&rw, &h, dst_off + i * HASH_LEN as u64)?;
        }
    }

    let top = counts.len() - 1;
    let mut root = [0u8; 32];
    fsio::pread_exact(&rw, &mut root, starts[top])?;
    fsio::pwrite_all(&rw, &header_bytes(chunk_size, n, &root), 0)?;
    rw.sync_all()?;
    Ok(root)
}

/// Verifies one chunk against the root using a proof produced by `Index::proof`.
pub fn verify(root: &Hash, n: u64, idx: u64, data: &[u8], bits: u32, proof: &[Hash]) -> bool {
    if n == 0 || idx >= n {
        return false;
    }
    let mut h = leaf_hash(data);
    for (k, sibling) in proof.iter().enumerate() {
        h = if bits & (1u32 << k) != 0 {
            node_hash(sibling, &h)
        } else {
            node_hash(&h, sibling)
        };
    }
    h == *root
}

/// Recomputes the Merkle root of the files on disk and compares it.
/// `--verify`: end-to-end check of the bytes that ended up in the destination.
pub fn verify_files(sources: &[(PathBuf, u64)], chunk_size: u32, root: &Hash) -> Result<bool> {
    let mut reader = ConcatReader::new(sources)?;
    let total = reader.total();
    let n = n_chunks(total, chunk_size as u64);
    if n == 0 {
        return Ok(*root == empty_root());
    }
    let cs = chunk_size as usize;
    let mut buf = vec![0u8; cs * 16];
    let mut remaining = total;
    let mut leaves: Vec<Hash> = Vec::with_capacity(n as usize);

    while remaining > 0 {
        let want = std::cmp::min(buf.len() as u64, remaining) as usize;
        reader.read_exact(&mut buf[..want])?;
        leaves.extend(
            buf[..want]
                .par_chunks(cs)
                .map(leaf_hash)
                .collect::<Vec<_>>(),
        );
        remaining -= want as u64;
    }

    let mut level = leaves;
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            if pair.len() == 2 {
                next.push(node_hash(&pair[0], &pair[1]));
            } else {
                next.push(pair[0]);
            }
        }
        level = next;
    }
    Ok(level[0] == *root)
}
