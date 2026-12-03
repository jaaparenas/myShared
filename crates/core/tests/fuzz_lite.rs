//! Deterministic "fuzz-lite": random and malformed input must return an error,
//! never panic. Not a substitute for cargo-fuzz, but catches the obvious.

use myshared_core::bitmap::Bitmap;
use myshared_core::chunk::{self, Hash};
use myshared_core::manifest::Manifest;
use myshared_core::ticket::Ticket;
use myshared_core::wire;

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

#[test]
fn random_manifest_bytes_never_panic() {
    let mut r = Lcg(1);
    for _ in 0..5000 {
        let n = (r.next() % 512) as usize;
        let b = r.bytes(n);
        let _ = Manifest::from_bytes(&b);
    }
}

#[test]
fn random_ticket_strings_never_panic() {
    let mut r = Lcg(2);
    for _ in 0..5000 {
        let n = (r.next() % 80) as usize;
        let s: String = (0..n)
            .map(|_| (b'a' + (r.next() % 26) as u8) as char)
            .collect();
        let _ = Ticket::decode(&s);
        let _ = Ticket::decode(&format!("myshared:v1:{s}"));
        let _ = Ticket::decode(&format!("myshared:v1:{}", s.to_uppercase()));
    }
}

#[test]
fn random_cbor_messages_never_panic() {
    let mut r = Lcg(3);
    for _ in 0..5000 {
        let n = (r.next() % 256) as usize;
        let b = r.bytes(n);
        let _: Result<wire::Hello, _> = wire::from_cbor(&b);
        let _: Result<wire::HelloOk, _> = wire::from_cbor(&b);
        let _: Result<wire::Req, _> = wire::from_cbor(&b);
        let _: Result<wire::Have, _> = wire::from_cbor(&b);
    }
}

#[test]
fn random_proofs_never_verify() {
    let root: Hash = [0u8; 32];
    let mut r = Lcg(4);
    for _ in 0..2000 {
        let proof_len = (r.next() % 10) as usize;
        let proof: Vec<Hash> = (0..proof_len)
            .map(|_| {
                let mut h = [0u8; 32];
                h[..8].copy_from_slice(&r.next().to_le_bytes());
                h
            })
            .collect();
        let data = r.bytes(64);
        let idx = r.next() % 100;
        let bits = r.next() as u32;
        assert!(!chunk::verify(&root, 100, idx, &data, bits, &proof));
        assert!(!chunk::verify(&root, 100, 100, &data, bits, &proof));
    }
}

#[test]
fn random_bitmap_bytes() {
    let mut r = Lcg(5);
    for _ in 0..5000 {
        let n = r.next() % 1000;
        let len = (r.next() % 200) as usize;
        let b = r.bytes(len);
        if let Some(bm) = Bitmap::from_bytes(b, n) {
            assert_eq!(bm.len(), n);
            assert!(bm.count() <= n);
        }
    }
}
