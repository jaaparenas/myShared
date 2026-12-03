//! Merkle tree over file chunks.
//!
//! Rewritten for v2 in T12 (`docs/PROTOCOL.md` §6). This module currently only
//! defines the shared types so the crate compiles.

pub type Hash = [u8; 32];
