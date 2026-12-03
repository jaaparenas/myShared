//! Property-based tests for the Merkle tree.
//!
//! These exercise the real code path (`build_msi` -> `Index::proof` ->
//! `chunk::verify`) over arbitrary data sizes, chunk sizes, indices and
//! single-bit corruptions.

use std::path::Path;

use proptest::prelude::*;

use myshared_core::chunk::{self, Hash};
use myshared_core::index::Index;

const CHUNK_SIZES: [u32; 4] = [1024, 4096, 65_536, 1_048_576];

fn build(dir: &Path, data: &[u8], cs: u32) -> (Hash, Index) {
    let src = dir.join("src.bin");
    std::fs::write(&src, data).unwrap();
    let msi = dir.join("idx.msi");
    let root = chunk::build_msi(&src, cs, &msi).unwrap();
    let index = Index::open(&msi).unwrap();
    (root, index)
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        max_shrink_iters: 2000,
        .. ProptestConfig::default()
    })]

    /// For any data and chunk size, every chunk's inclusion proof verifies
    /// against the root, and the reported n_chunks matches the arithmetic.
    #[test]
    fn every_proof_verifies(
        data in prop::collection::vec(any::<u8>(), 0..150_000),
        cs in prop::sample::select(CHUNK_SIZES.to_vec()),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let (root, index) = build(dir.path(), &data, cs);
        let n = index.n_chunks();
        prop_assert_eq!(n, (data.len() as u64).div_ceil(cs as u64));
        prop_assert_eq!(index.root(), root);

        for i in 0..n {
            let off = (i * cs as u64) as usize;
            let len = std::cmp::min(cs as usize, data.len() - off);
            let (bits, proof) = index.proof(i);
            prop_assert!(
                chunk::verify(&root, n, i, &data[off..off + len], bits, &proof),
                "chunk {} of {} ({} bytes, cs {})",
                i, n, data.len(), cs
            );
        }

        // The last chunk must not be claimable by an out-of-range index.
        prop_assert!(!chunk::verify(&root, n, n, b"", 0, &[]));
    }

    /// Flipping any single bit in a chunk makes its proof fail.
    #[test]
    fn single_bit_flip_is_rejected(
        data in prop::collection::vec(any::<u8>(), 1..100_000),
        cs in prop::sample::select(CHUNK_SIZES.to_vec()),
        pos in any::<prop::sample::Index>(),
        bit in 0u8..8,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let (root, index) = build(dir.path(), &data, cs);
        let n = index.n_chunks();

        let byte = pos.index(data.len());
        let idx = (byte / cs as usize) as u64;
        let start = (idx * cs as u64) as usize;
        let len = std::cmp::min(cs as usize, data.len() - start);
        let slice = &data[start..start + len];
        let (bits, proof) = index.proof(idx);

        prop_assert!(chunk::verify(&root, n, idx, slice, bits, &proof));

        let mut bad = slice.to_vec();
        bad[byte - start] ^= 1u8 << bit;
        prop_assert!(!chunk::verify(&root, n, idx, &bad, bits, &proof));
    }

    /// A file that fits in one chunk has the chunk hash as its root.
    #[test]
    fn single_chunk_root_is_leaf(data in prop::collection::vec(any::<u8>(), 0..4096)) {
        let dir = tempfile::tempdir().unwrap();
        let (root, index) = build(dir.path(), &data, 65_536);
        prop_assert_eq!(index.n_chunks(), if data.is_empty() { 0 } else { 1 });
        let expected = if data.is_empty() {
            chunk::empty_root()
        } else {
            chunk::leaf_hash(&data)
        };
        prop_assert_eq!(root, expected);
    }
}
