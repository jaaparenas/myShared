//! Chunk stream header (`docs/PROTOCOL.md` §5).
//!
//! One chunk per unidirectional stream: `kind | id | index | proof_len | proof`.

use tokio::io::{AsyncRead, AsyncReadExt};

use crate::error::ProtoError;
use crate::limits::MAX_PROOF_LEN;

pub const CHUNK_KIND: u8 = 0x01;
pub const CHUNK_HEADER_LEN: usize = 18;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkHeader {
    pub id: u64,
    pub index: u64,
    pub proof: Vec<[u8; 32]>,
}

pub fn encode_header(id: u64, index: u64, proof: &[[u8; 32]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(CHUNK_HEADER_LEN + 32 * proof.len());
    out.push(CHUNK_KIND);
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&index.to_le_bytes());
    // The caller must respect MAX_PROOF_LEN; truncating here would be worse
    // than sending a header the reader rejects.
    out.push(u8::try_from(proof.len()).unwrap_or(u8::MAX));
    for h in proof {
        out.extend_from_slice(h);
    }
    out
}

pub async fn read_header<R: AsyncRead + Unpin>(r: &mut R) -> Result<ChunkHeader, ProtoError> {
    let mut fixed = [0u8; CHUNK_HEADER_LEN];
    r.read_exact(&mut fixed).await?;
    if fixed[0] != CHUNK_KIND {
        return Err(ProtoError::BadChunkHeader("kind"));
    }
    let id = u64::from_le_bytes(
        fixed[1..9]
            .try_into()
            .map_err(|_| ProtoError::BadChunkHeader("id"))?,
    );
    let index = u64::from_le_bytes(
        fixed[9..17]
            .try_into()
            .map_err(|_| ProtoError::BadChunkHeader("index"))?,
    );
    let proof_len = usize::from(fixed[17]);
    if proof_len > MAX_PROOF_LEN {
        return Err(ProtoError::BadChunkHeader("proof_len"));
    }
    let mut raw = vec![0u8; proof_len * 32];
    r.read_exact(&mut raw).await?;
    let mut proof = Vec::with_capacity(proof_len);
    for chunk in raw.chunks_exact(32) {
        proof.push(
            chunk
                .try_into()
                .map_err(|_| ProtoError::BadChunkHeader("proof"))?,
        );
    }
    Ok(ChunkHeader { id, index, proof })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn header_roundtrip() {
        let proof = vec![[1u8; 32], [2u8; 32], [3u8; 32]];
        let bytes = encode_header(42, 7, &proof);
        assert_eq!(bytes.len(), CHUNK_HEADER_LEN + 3 * 32);
        let mut cur = bytes.as_slice();
        let h = read_header(&mut cur).await.expect("header");
        assert_eq!(
            h,
            ChunkHeader {
                id: 42,
                index: 7,
                proof
            }
        );
        // Extremes.
        let bytes = encode_header(u64::MAX, u64::MAX, &[]);
        let mut cur = bytes.as_slice();
        let h = read_header(&mut cur).await.expect("header");
        assert_eq!(h.id, u64::MAX);
        assert!(h.proof.is_empty());
    }

    #[tokio::test]
    async fn rejects_bad_kind() {
        let (mut a, mut b) = tokio::io::duplex(64);
        let mut bytes = encode_header(1, 2, &[]);
        bytes[0] = 0x02;
        a.write_all(&bytes).await.expect("write");
        assert!(matches!(
            read_header(&mut b).await,
            Err(ProtoError::BadChunkHeader("kind"))
        ));
    }

    #[tokio::test]
    async fn rejects_long_proof() {
        let (mut a, mut b) = tokio::io::duplex(64);
        let mut bytes = encode_header(1, 2, &[]);
        bytes[17] = u8::try_from(MAX_PROOF_LEN + 1).expect("fits");
        a.write_all(&bytes).await.expect("write");
        assert!(matches!(
            read_header(&mut b).await,
            Err(ProtoError::BadChunkHeader("proof_len"))
        ));
    }

    #[tokio::test]
    async fn rejects_truncated() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(&[CHUNK_KIND, 0, 0]).await.expect("write");
        drop(a);
        assert!(read_header(&mut b).await.is_err());

        let (mut a, mut b) = tokio::io::duplex(64);
        let mut bytes = encode_header(1, 2, &[[0u8; 32], [0u8; 32]]);
        bytes.truncate(CHUNK_HEADER_LEN + 10);
        a.write_all(&bytes).await.expect("write");
        drop(a);
        assert!(read_header(&mut b).await.is_err());
    }
}
