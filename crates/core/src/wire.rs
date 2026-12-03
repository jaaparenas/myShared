//! Wire protocol: framing and message payloads.
//!
//! Control stream frame: `u32 len (LE) | u8 type | CBOR payload`
//! where `len` counts `type + payload`.
//!
//! Data stream frame: `u32 req_id | u64 idx | u32 proof_bits |
//! u16 proof_len | proof_len*32 bytes | payload`.

use anyhow::{bail, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::chunk::Hash;
use crate::serdebytes as sb;

pub const ALPN: &[u8] = b"myshared/1";
pub const ROOM_ALPN: &[u8] = b"myshared-room/1";
pub const VERSION: u16 = 1;
pub const MAX_FRAME: usize = 16 * 1024 * 1024;
pub const DATA_HEADER_LEN: usize = 4 + 8 + 4 + 2;

pub mod msg {
    pub const HELLO: u8 = 0x01;
    pub const HELLO_OK: u8 = 0x02;
    pub const ERROR: u8 = 0x03;
    pub const HAVE: u8 = 0x04;
    pub const REQ: u8 = 0x10;
    pub const DATA: u8 = 0x11;
    pub const CANCEL: u8 = 0x12;
    pub const DONE: u8 = 0x20;
    pub const BYE: u8 = 0x21;

    // Room protocol (separate ALPN).
    pub const ROOM_HELLO: u8 = 0x40;
    pub const ROOM_STATE: u8 = 0x41;
    pub const CHAT: u8 = 0x42;
    pub const CHAT_SEND: u8 = 0x43;
    pub const RENAME: u8 = 0x44;
    pub const SET_ACL: u8 = 0x45;
    pub const KICKED: u8 = 0x46;
}

pub mod code {
    pub const UNKNOWN_SESSION: u16 = 0x01;
    pub const MANIFEST_MISMATCH: u16 = 0x02;
    pub const BAD_VERSION: u16 = 0x03;
    pub const TOO_MANY_CONNS: u16 = 0x04;
    pub const RATE_LIMIT: u16 = 0x05;
    pub const INDEX_OUT_OF_RANGE: u16 = 0x10;
    pub const BAD_PROOF: u16 = 0x11;
    pub const CHUNK_UNAVAILABLE: u16 = 0x12;
    pub const LIMIT_EXCEEDED: u16 = 0x13;
    pub const DISK: u16 = 0x20;
    pub const FORBIDDEN: u16 = 0x21;
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Hello {
    pub ver: u16,
    #[serde(with = "sb::h16")]
    pub sid: [u8; 16],
    #[serde(with = "sb::h32")]
    pub mh: Hash,
    #[serde(with = "serde_bytes")]
    pub have: Vec<u8>,
    /// Room membership token, 0 for a plain ticket transfer.
    #[serde(default)]
    pub room_token: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RoomHello {
    pub ver: u16,
    #[serde(with = "sb::h16")]
    pub sid: [u8; 16],
    pub name: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Member {
    pub slot: u32,
    pub name: String,
    pub allowed: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RoomState {
    pub you: u32,
    pub members: Vec<Member>,
    pub files: Vec<String>,
    pub total_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Chat {
    pub slot: u32,
    pub name: String,
    pub text: String,
    pub ts: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ChatSend {
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rename {
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SetAcl {
    pub slot: u32,
    pub allowed: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HelloOk {
    #[serde(with = "serde_bytes")]
    pub manifest: Vec<u8>,
    #[serde(with = "sb::h32")]
    pub root: Hash,
    pub total_chunks: u64,
    pub chunk_size: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ErrorMsg {
    pub code: u16,
    pub msg: String,
}

/// Sent right after `HELLO_OK` when resuming, so the sender can log/report it.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Have {
    #[serde(with = "serde_bytes")]
    pub have: Vec<u8>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct Req {
    pub req_id: u32,
    pub idx: u64,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct Cancel {
    pub req_id: u32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct Done {
    pub n_have: u64,
}

pub fn to_cbor<T: Serialize>(v: &T) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    ciborium::ser::into_writer(v, &mut b)?;
    Ok(b)
}

pub fn from_cbor<T: DeserializeOwned>(b: &[u8]) -> Result<T> {
    Ok(ciborium::de::from_reader(b)?)
}

pub async fn write_msg<W: AsyncWrite + Unpin>(w: &mut W, ty: u8, payload: &[u8]) -> Result<()> {
    let len = payload.len() + 1;
    if len > MAX_FRAME {
        bail!("frame too large: {len}");
    }
    w.write_all(&(len as u32).to_le_bytes()).await?;
    w.write_all(&[ty]).await?;
    if !payload.is_empty() {
        w.write_all(payload).await?;
    }
    w.flush().await?;
    Ok(())
}

/// Reads one control frame. Returns `Ok(None)` on a clean EOF.
pub async fn read_msg<R: AsyncRead + Unpin>(r: &mut R) -> Result<Option<(u8, Vec<u8>)>> {
    let mut len_buf = [0u8; 4];
    match r.read(&mut len_buf[..1]).await {
        Ok(0) => return Ok(None),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    r.read_exact(&mut len_buf[1..]).await?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > MAX_FRAME {
        bail!("bad frame length {len}");
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).await?;
    let ty = buf[0];
    buf.remove(0);
    Ok(Some((ty, buf)))
}
