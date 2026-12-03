//! Property tests for Merkle verification (`docs/TESTING.md` §3).

use myshared_core::index::Index;
use myshared_core::limits::CHUNK_SIZE;
use myshared_core::merkle::{build_index, chunk_len, n_chunks, verify_chunk};
use proptest::prelude::*;

/// Deterministic, fast pseudo-random content.
fn fill(len: usize, seed: u64) -> Vec<u8> {
    let mut v = vec![0u8; len];
    let mut s = seed | 1;
    for word in v.chunks_mut(8) {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let bytes = s.to_le_bytes();
        word.copy_from_slice(&bytes[..word.len()]);
    }
    v
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    #[test]
    fn proptest_verify(
        size in 1usize..=5 * 1024 * 1024,
        index_seed in any::<u64>(),
        flip in 0usize..=7,
        seed in any::<u64>(),
    ) {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = dir.path().join("src.bin");
        let msi = dir.path().join("src.msi");
        let data = fill(size, seed);
        std::fs::write(&src, &data).expect("write");

        let root = build_index(&src, &msi, &mut |_, _| {}).expect("index");
        let idx_file = Index::open(&msi).expect("open index");
        let n = n_chunks(size as u64, u64::from(CHUNK_SIZE));
        let index = index_seed % n;

        let chunk_size = u64::from(CHUNK_SIZE);
        let start = usize::try_from(index * chunk_size).expect("start");
        let len = chunk_len(size as u64, chunk_size, index);
        let chunk = &data[start..start + len];
        let proof = idx_file.proof(index);
        prop_assert!(verify_chunk(&root, n, index, chunk, &proof));

        // One flipped bit must be rejected.
        let mut bad = chunk.to_vec();
        let pos = flip % bad.len();
        if let Some(byte) = bad.get_mut(pos) {
            *byte ^= 0x01;
        }
        prop_assert!(!verify_chunk(&root, n, index, &bad, &proof));

        // The same data at another position must be rejected.
        if n > 1 {
            let wrong = (index + 1) % n;
            prop_assert!(!verify_chunk(&root, n, wrong, chunk, &proof));
        }
    }
}
