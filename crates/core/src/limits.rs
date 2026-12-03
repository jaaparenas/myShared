//! Every numeric limit of the protocol (`docs/SPEC.md` §8).
//!
//! Single source of truth: do not duplicate these numbers anywhere else.

use std::time::Duration;

pub const PROTOCOL_VERSION: u16 = 2;
pub const ALPN: &[u8] = b"myshared/2";
pub const TICKET_PREFIX: &str = "myshared:v2:";
pub const HOST_MEMBER_ID: u32 = 1;
pub const MAX_MEMBERS: usize = 32;
pub const MAX_NICK_CHARS: usize = 32;
pub const MAX_TEXT_CHARS: usize = 8000;
pub const HISTORY_LEN: usize = 500;
pub const MAX_CONTROL_FRAME: usize = 1_048_576;
pub const CHUNK_SIZE: u32 = 1_048_576;
pub const MAX_FILE_SIZE: u64 = 2_199_023_255_552;
pub const MAX_FILE_NAME_BYTES: usize = 255;
pub const MAX_PROOF_LEN: usize = 40;
pub const DOWNLOAD_WINDOW: usize = 8;
pub const MAX_INFLIGHT_PER_REQUESTER: usize = 16;
pub const MAX_INFLIGHT_PER_OWNER: usize = 32;
pub const CHUNK_TIMEOUT: Duration = Duration::from_secs(30);
pub const CHUNK_RETRIES: u32 = 5;
pub const MAX_VERIFY_FAILURES: u32 = 3;
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
pub const PING_INTERVAL: Duration = Duration::from_secs(10);
pub const PEER_TIMEOUT: Duration = Duration::from_secs(30);
pub const OUTBOUND_QUEUE: usize = 1024;
pub const RATE_PER_SEC: f64 = 10.0;
pub const RATE_BURST: f64 = 20.0;
pub const PENDING_ECHO_TIMEOUT: Duration = Duration::from_secs(10);
