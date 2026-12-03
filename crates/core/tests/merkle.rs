use std::path::Path;

use myshared_core::chunk::{self, Hash};
use myshared_core::index::Index;

fn build(dir: &Path, data: &[u8], cs: u32) -> (Hash, Index) {
    let src = dir.join("src.bin");
    std::fs::write(&src, data).unwrap();
    let msi = dir.join("idx.msi");
    let root = chunk::build_msi(&src, cs, &msi).unwrap();
    let idx = Index::open(&msi).unwrap();
    (root, idx)
}

#[test]
fn empty_file() {
    let dir = tempfile::tempdir().unwrap();
    let (root, idx) = build(dir.path(), &[], 1024);
    assert_eq!(idx.n_chunks(), 0);
    assert_eq!(root, chunk::empty_root());
}

#[test]
fn single_chunk() {
    let dir = tempfile::tempdir().unwrap();
    let data = vec![7u8; 100];
    let (root, idx) = build(dir.path(), &data, 1024);
    assert_eq!(idx.n_chunks(), 1);
    assert_eq!(root, chunk::leaf_hash(&data));
    let (bits, proof) = idx.proof(0);
    assert!(proof.is_empty() && bits == 0);
    assert!(chunk::verify(&root, 1, 0, &data, bits, &proof));
}

#[test]
fn all_proofs_verify() {
    let dir = tempfile::tempdir().unwrap();
    let cs = 1024u32;

    for &total in &[
        1usize, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 100, 1023, 1024, 1025, 4097,
    ] {
        let data: Vec<u8> = (0..total).map(|i| (i * 37 % 251) as u8).collect();
        let (root, idx) = build(dir.path(), &data, cs);
        let n = idx.n_chunks();
        assert_eq!(n, (total as u64).div_ceil(cs as u64), "size {total}");

        for i in 0..n {
            let off = (i * cs as u64) as usize;
            let len = std::cmp::min(cs as usize, total - off);
            let slice = &data[off..off + len];
            let (bits, proof) = idx.proof(i);
            assert!(
                chunk::verify(&root, n, i, slice, bits, &proof),
                "size {total} chunk {i}"
            );
        }
    }
}

#[test]
fn corrupted_chunk_fails() {
    let dir = tempfile::tempdir().unwrap();
    let cs = 64u32;
    let data: Vec<u8> = (0..200).map(|i| i as u8).collect();
    let (root, idx) = build(dir.path(), &data, cs);

    let i = 1u64;
    let off = (i * cs as u64) as usize;
    let mut slice = data[off..off + cs as usize].to_vec();
    let (bits, proof) = idx.proof(i);
    assert!(chunk::verify(
        &root,
        idx.n_chunks(),
        i,
        &slice,
        bits,
        &proof
    ));

    slice[10] ^= 0x01;
    assert!(!chunk::verify(
        &root,
        idx.n_chunks(),
        i,
        &slice,
        bits,
        &proof
    ));
}

#[test]
fn root_is_deterministic_and_order_sensitive() {
    let dir = tempfile::tempdir().unwrap();
    let a = vec![1u8; 5000];
    let b = vec![2u8; 5000];
    let (ra, _) = build(dir.path(), &a, 1024);
    let (ra2, _) = build(dir.path(), &a, 1024);
    let (rb, _) = build(dir.path(), &b, 1024);
    assert_eq!(ra, ra2);
    assert_ne!(ra, rb);
}
