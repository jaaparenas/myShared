//! Error types shared by the core.

use serde::{Deserialize, Serialize};

/// Machine-readable error code: on the wire (`docs/PROTOCOL.md` §3) and in the
/// UI (`docs/SPEC.md` §6).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    BadTicket,
    UnsupportedVersion,
    ConnectFailed,
    BadSecret,
    RoomFull,
    BadNickname,
    Timeout,
    RateLimited,
    TextTooLong,
    FileEmpty,
    IsDirectory,
    FileTooLarge,
    FileGone,
    FileChanged,
    Corrupted,
    Disk,
    NotInRoom,
    Protocol,
    Internal,
}

/// Failures of the control-stream framing and the chunk-stream header.
#[derive(thiserror::Error, Debug)]
pub enum ProtoError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("frame too large: {0} bytes")]
    FrameTooLarge(usize),
    #[error("empty frame")]
    EmptyFrame,
    #[error("decode: {0}")]
    Decode(String),
    #[error("encode: {0}")]
    Encode(String),
    #[error("unexpected eof")]
    UnexpectedEof,
    #[error("bad chunk header: {0}")]
    BadChunkHeader(&'static str),
}

#[derive(thiserror::Error, Debug)]
pub enum CoreError {
    #[error("{0:?}")]
    Code(ErrorCode),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("protocol: {0}")]
    Proto(#[from] ProtoError),
}

impl CoreError {
    pub fn code(&self) -> ErrorCode {
        match self {
            CoreError::Code(c) => *c,
            CoreError::Io(_) => ErrorCode::Disk,
            CoreError::Proto(_) => ErrorCode::Protocol,
        }
    }
}

impl From<ErrorCode> for CoreError {
    fn from(c: ErrorCode) -> Self {
        CoreError::Code(c)
    }
}
