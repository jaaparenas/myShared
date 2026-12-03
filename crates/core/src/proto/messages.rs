//! Message types of the control stream (`docs/PROTOCOL.md` §3).
//!
//! Field names and order are part of the wire format: do not change them.

use serde::{Deserialize, Serialize};

pub use crate::error::ErrorCode;

pub type MemberId = u32;
pub type MessageId = u64;
pub type FileId = u64;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct MemberInfo {
    pub id: MemberId,
    pub nickname: String,
    pub is_host: bool,
    /// Unix time in milliseconds.
    pub joined_at: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct FileMeta {
    /// Sanitised file name only (never a path). See §7.
    pub name: String,
    pub size: u64,
    pub chunk_size: u32,
    pub total_chunks: u64,
    #[serde(with = "crate::serdebytes::h32")]
    pub root: [u8; 32],
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum MessageBody {
    Text { text: String },
    File { file_id: FileId, meta: FileMeta },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub id: MessageId,
    pub from: MemberId,
    /// Nickname of the sender at the time of sending.
    pub from_nickname: String,
    /// Unix time in milliseconds, assigned by the hub.
    pub ts: u64,
    /// Echo of the sender's client id (only meaningful to the sender).
    pub client_msg_id: Option<String>,
    pub body: MessageBody,
}

/// Guest → host.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum ClientMsg {
    Join {
        version: u16,
        #[serde(with = "crate::serdebytes::h32")]
        secret: [u8; 32],
        nickname: String,
    },
    SendText {
        client_msg_id: String,
        text: String,
    },
    OfferFile {
        client_msg_id: String,
        meta: FileMeta,
    },
    SetNickname {
        nickname: String,
    },
    /// Requester asks for chunk `index` of `file_id`.
    ChunkRequest {
        req_id: u64,
        file_id: FileId,
        index: u64,
    },
    /// Requester no longer wants it.
    ChunkCancel {
        req_id: u64,
    },
    /// Owner cannot serve a relayed request.
    ServeError {
        relay_id: u64,
        code: ErrorCode,
    },
    Ping {
        nonce: u64,
    },
    Pong {
        nonce: u64,
    },
    Leave,
}

/// Host → guest.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum ServerMsg {
    Welcome {
        you: MemberId,
        members: Vec<MemberInfo>,
        history: Vec<ChatMessage>,
        /// FileIds in `history` that are no longer available.
        gone_files: Vec<FileId>,
    },
    Reject {
        code: ErrorCode,
    },
    Message {
        msg: ChatMessage,
    },
    MemberJoined {
        member: MemberInfo,
    },
    MemberLeft {
        member_id: MemberId,
    },
    MemberUpdated {
        member: MemberInfo,
        old_nickname: String,
    },
    FileGone {
        file_id: FileId,
    },
    /// Answer to an action of this member that failed.
    Error {
        code: ErrorCode,
        client_msg_id: Option<String>,
    },
    /// Host asks the owner to send chunk `index` of `file_id` with stream id `relay_id`.
    ServeChunk {
        relay_id: u64,
        file_id: FileId,
        index: u64,
    },
    /// Host no longer needs relay `relay_id`.
    CancelServe {
        relay_id: u64,
    },
    /// A ChunkRequest of this member failed.
    ChunkError {
        req_id: u64,
        code: ErrorCode,
    },
    Ping {
        nonce: u64,
    },
    Pong {
        nonce: u64,
    },
    RoomClosed,
}
