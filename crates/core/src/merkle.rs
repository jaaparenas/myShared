//! Merkle tree over file chunks (`docs/PROTOCOL.md` §6).
//!
//! Leaves are chunks of `CHUNK_SIZE` bytes. Position is always derived from the
//! chunk index, never from the sender (ADR-006).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use rayon::prelude::*;

use crate::error::{CoreError, ErrorCode};
use crate::limits::{CHUNK_SIZE, MAX_FILE_SIZE};

pub type Hash = [u8; 32];

/// Size of the `.msi` header (see §6.1).
pub const HEADER_LEN: usize = 52;
pub const MAGIC: &[u8; 4] = b"MSIX";
pub const INDEX_VERSION: u16 = 2;
pub const HASH_LEN: usize = 32;

/// Read buffer used while hashing a source file (16 MiB).
const READ_BUF: usize = 16 * 1024 * 1024;

pub fn leaf_hash(data: &[u8]) -> Hash {
    let mut h = blake3::Hasher::new();
    h.update(&[0x00]);
    h.update(data);
    *h.finalize().as_bytes()
}

pub fn node_hash(left: &Hash, right: &Hash) -> Hash {
    let mut h = blake3::Hasher::new();
    h.update(&[0x01]);
    h.update(left);
    h.update(right);
    *h.finalize().as_bytes()
}

/// Number of chunks for a file of `size` bytes; 0 for an empty file.
pub fn n_chunks(size: u64, chunk_size: u64) -> u64 {
    if size == 0 || chunk_size == 0 {
        return 0;
    }
    size.div_ceil(chunk_size)
}

/// Length of chunk `index` (the last one may be shorter).
pub fn chunk_len(size: u64, chunk_size: u64, index: u64) -> usize {
    let n = n_chunks(size, chunk_size);
    if index >= n {
        return 0;
    }
    let start = index.saturating_mul(chunk_size);
    let remaining = size.saturating_sub(start);
    usize::try_from(remaining.min(chunk_size)).unwrap_or(0)
}

/// `[n, ceil(n/2), ..., 1]`; empty for `n == 0`.
pub fn level_counts(n: u64) -> Vec<u64> {
    let mut counts = Vec::new();
    let mut c = n;
    while c > 0 {
        counts.push(c);
        if c == 1 {
            break;
        }
        c = c.div_ceil(2);
    }
    counts
}

fn write_hashes(f: &mut File, hashes: &[Hash]) -> Result<(), CoreError> {
    let mut buf = Vec::with_capacity(hashes.len() * HASH_LEN);
    for h in hashes {
        buf.extend_from_slice(h);
    }
    f.write_all(&buf)?;
    Ok(())
}

fn header_bytes(chunk_size: u32, n: u64, root: &Hash) -> [u8; HEADER_LEN] {
    let mut b = [0u8; HEADER_LEN];
    b[0..4].copy_from_slice(MAGIC);
    b[4..6].copy_from_slice(&INDEX_VERSION.to_le_bytes());
    b[6] = HASH_LEN as u8;
    b[7] = 0;
    b[8..12].copy_from_slice(&chunk_size.to_le_bytes());
    b[12..20].copy_from_slice(&n.to_le_bytes());
    b[20..52].copy_from_slice(root);
    b
}

/// Hashes `src` into an index file at `out` and returns the root hash.
pub fn build_index(
    src: &Path,
    out: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Hash, CoreError> {
    let chunk_size = u64::from(CHUNK_SIZE);
    let before = std::fs::metadata(src)?;
    let total = before.len();
    if total == 0 {
        return Err(ErrorCode::FileEmpty.into());
    }
    if total > MAX_FILE_SIZE {
        return Err(ErrorCode::FileTooLarge.into());
    }
    let n = n_chunks(total, chunk_size);
    let cap = usize::try_from(n).map_err(|_| CoreError::Code(ErrorCode::FileTooLarge))?;

    let mut fin = File::open(src)?;
    let mut fout = File::create(out)?;
    fout.write_all(&[0u8; HEADER_LEN])?;

    let chunk_bytes = CHUNK_SIZE as usize;
    let mut buf = vec![0u8; READ_BUF];
    let mut level0: Vec<Hash> = Vec::with_capacity(cap);
    let mut hashed: u64 = 0;
    let mut last_report: u64 = 0;

    loop {
        let mut filled = 0usize;
        while filled < buf.len() {
            let r = fin.read(&mut buf[filled..])?;
            if r == 0 {
                break;
            }
            filled += r;
        }
        if filled == 0 {
            break;
        }
        let leaves: Vec<Hash> = buf[..filled]
            .par_chunks(chunk_bytes)
            .map(leaf_hash)
            .collect();
        write_hashes(&mut fout, &leaves)?;
        level0.extend_from_slice(&leaves);
        hashed += filled as u64;
        if hashed - last_report >= READ_BUF as u64 {
            progress(hashed, total);
            last_report = hashed;
        }
    }

    // Upper levels: odd node is promoted unchanged (no duplication).
    let mut level = level0;
    while level.len() > 1 {
        let count = level.len().div_ceil(2);
        let next: Vec<Hash> = (0..count)
            .into_par_iter()
            .map(|i| {
                let left = level[2 * i];
                match level.get(2 * i + 1) {
                    Some(right) => node_hash(&left, right),
                    None => left,
                }
            })
            .collect();
        write_hashes(&mut fout, &next)?;
        level = next;
    }
    let root = *level.first().ok_or(CoreError::Code(ErrorCode::Internal))?;

    let header = header_bytes(CHUNK_SIZE, n, &root);
    fout.seek(SeekFrom::Start(0))?;
    fout.write_all(&header)?;
    fout.sync_all()?;

    let after = std::fs::metadata(src)?;
    if after.len() != total {
        return Err(ErrorCode::FileChanged.into());
    }
    progress(total, total);
    Ok(root)
}

/// Verifies chunk data at an exact position (`docs/PROTOCOL.md` §6).
pub fn verify_chunk(root: &Hash, n: u64, index: u64, data: &[u8], proof: &[Hash]) -> bool {
    if n == 0 || index >= n {
        return false;
    }
    let mut h = leaf_hash(data);
    let mut i = index;
    let mut count = n;
    let mut k = 0usize;
    while count > 1 {
        let sib = i ^ 1;
        if sib < count {
            let Some(s) = proof.get(k) else {
                return false;
            };
            h = if i & 1 == 1 {
                node_hash(s, &h)
            } else {
                node_hash(&h, s)
            };
            k += 1;
        }
        i >>= 1;
        count = count.div_ceil(2);
    }
    k == proof.len() && h == *root
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_levels(leaves: &[Hash]) -> Vec<Vec<Hash>> {
        let mut levels = vec![leaves.to_vec()];
        while levels.last().map(|l| l.len()).unwrap_or(0) > 1 {
            let cur = levels.last().expect("level");
            let next: Vec<Hash> = (0..cur.len().div_ceil(2))
                .map(|i| match cur.get(2 * i + 1) {
                    Some(right) => node_hash(&cur[2 * i], right),
                    None => cur[2 * i],
                })
                .collect();
            levels.push(next);
        }
        levels
    }

    fn proof_of(levels: &[Vec<Hash>], mut i: u64) -> Vec<Hash> {
        let mut proof = Vec::new();
        let mut level = 0usize;
        while let Some(cur) = levels.get(level) {
            if cur.len() <= 1 {
                break;
            }
            let sib = i ^ 1;
            if sib < cur.len() as u64 {
                proof.push(cur[sib as usize]);
            }
            i >>= 1;
            level += 1;
        }
        proof
    }

    fn leaves_of(n: usize) -> Vec<Hash> {
        (0..n)
            .map(|i| leaf_hash(format!("chunk-{i}").as_bytes()))
            .collect()
    }

    /// Deterministic pseudo-random bytes (xorshift-ish LCG).
    fn pseudo_random(len: usize, seed: u64) -> Vec<u8> {
        let mut s = seed | 1;
        let mut v = Vec::with_capacity(len);
        for _ in 0..len {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            v.push((s >> 33) as u8);
        }
        v
    }

    #[test]
    fn root_single_chunk() {
        let data = b"hello merkle";
        assert_eq!(leaf_hash(data), leaf_hash(data));
        assert_ne!(
            leaf_hash(data),
            node_hash(&leaf_hash(data), &leaf_hash(data))
        );
    }

    #[test]
    fn root_matches_manual_tree_5_chunks() {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = dir.path().join("a.bin");
        let out = dir.path().join("a.msi");
        let chunk = CHUNK_SIZE as usize;
        let mut data = pseudo_random(4 * chunk + chunk / 2, 7);
        data.truncate(4 * chunk + chunk / 2);
        std::fs::write(&src, &data).expect("write");
        let root = build_index(&src, &out, &mut |_, _| {}).expect("index");

        let leaves: Vec<Hash> = data.par_chunks(chunk).map(leaf_hash).collect();
        assert_eq!(leaves.len(), 5);
        let levels = build_levels(&leaves);
        assert_eq!(levels.last().expect("root level")[0], root);
    }

    #[test]
    fn verify_accepts_every_index() {
        for n in 1..=17usize {
            let leaves = leaves_of(n);
            let levels = build_levels(&leaves);
            let root = levels.last().expect("root")[0];
            for (idx, leaf) in leaves.iter().enumerate() {
                let proof = proof_of(&levels, idx as u64);
                assert_eq!(*leaf, leaf_hash(format!("chunk-{idx}").as_bytes()));
                let data = format!("chunk-{idx}");
                assert!(
                    verify_chunk(&root, n as u64, idx as u64, data.as_bytes(), &proof),
                    "n={n} index={idx} should verify"
                );
            }
        }
    }

    #[test]
    fn verify_rejects_wrong_position() {
        // Regression for the v1 bug: chunk 3's data + chunk 3's proof must not
        // be accepted at any other position.
        for n in 4..=17usize {
            let leaves = leaves_of(n);
            let levels = build_levels(&leaves);
            let root = levels.last().expect("root")[0];
            let proof3 = proof_of(&levels, 3);
            let data3 = b"chunk-3";
            for index in 0..n as u64 {
                let ok = verify_chunk(&root, n as u64, index, data3, &proof3);
                assert_eq!(ok, index == 3, "n={n} index={index}");
            }
        }
    }

    #[test]
    fn verify_rejects_flipped_bit() {
        let leaves = leaves_of(5);
        let levels = build_levels(&leaves);
        let root = levels.last().expect("root")[0];
        let proof = proof_of(&levels, 2);
        assert!(verify_chunk(&root, 5, 2, b"chunk-2", &proof));
        assert!(!verify_chunk(&root, 5, 2, b"chunk-3", &proof));
        let mut data = *b"chunk-2";
        data[0] ^= 0x01;
        assert!(!verify_chunk(&root, 5, 2, &data, &proof));
    }

    #[test]
    fn verify_rejects_extra_or_missing_proof() {
        let leaves = leaves_of(6);
        let levels = build_levels(&leaves);
        let root = levels.last().expect("root")[0];
        let proof = proof_of(&levels, 4);
        assert!(verify_chunk(&root, 6, 4, b"chunk-4", &proof));
        let mut extra = proof.clone();
        extra.push([0u8; 32]);
        assert!(!verify_chunk(&root, 6, 4, b"chunk-4", &extra));
        let mut missing = proof.clone();
        missing.pop();
        assert!(!verify_chunk(&root, 6, 4, b"chunk-4", &missing));
    }

    #[test]
    fn chunk_len_last_chunk() {
        let cs = u64::from(CHUNK_SIZE);
        assert_eq!(chunk_len(1, cs, 0), 1);
        assert_eq!(chunk_len(cs, cs, 0), CHUNK_SIZE as usize);
        assert_eq!(chunk_len(cs + 1, cs, 0), CHUNK_SIZE as usize);
        assert_eq!(chunk_len(cs + 1, cs, 1), 1);
        assert_eq!(chunk_len(0, cs, 0), 0);
        assert_eq!(n_chunks(0, cs), 0);
        assert_eq!(n_chunks(1, cs), 1);
        assert_eq!(n_chunks(cs, cs), 1);
        assert_eq!(n_chunks(cs + 1, cs), 2);
        assert_eq!(level_counts(5), vec![5, 3, 2, 1]);
    }
}
