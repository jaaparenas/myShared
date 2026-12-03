//! Public room API: configuration, events and the `Room` handle
//! (`docs/ARCHITECTURE.md` §3.3).

#[allow(dead_code)] // used by the hub from T21 on
pub(crate) mod bucket;
pub(crate) mod hub;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio_util::sync::CancellationToken;

use crate::error::{CoreError, ErrorCode};
use crate::proto::messages::{
    ChatMessage, ClientMsg, ErrorCode as Code, FileId, MemberId, MemberInfo,
};

pub type DownloadId = u64;

/// How the endpoint binds (`docs/ARCHITECTURE.md` §3.3).
#[derive(Clone, Debug)]
pub enum NetworkMode {
    /// Real internet: n0 relays + discovery (default for the app and CLI).
    Public,
    /// No relays, no discovery, bind to this address (tests, LAN debugging).
    /// Use "127.0.0.1:0" in tests.
    Local { bind: SocketAddr },
}

#[derive(Clone, Debug)]
pub struct RoomConfig {
    pub nickname: String,
    /// Where downloads go. The core creates it if missing. The app passes `<Downloads>/myshared`.
    pub download_dir: PathBuf,
    /// Base cache dir. The core uses `<cache_dir>/myshared/room-<hex>/` for index files.
    pub cache_dir: PathBuf,
    pub network: NetworkMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseReason {
    /// The local user called `leave()`.
    YouLeft,
    /// The host closed the room (guest only).
    HostClosed,
    /// Connection lost / timed out (guest only).
    ConnectionLost,
    /// The hub disconnected us (slow consumer or protocol error).
    Disconnected,
}

#[derive(Clone, Debug)]
pub enum RoomEvent {
    /// First event, always. Host: members = [host], history = [].
    Welcome {
        you: MemberId,
        members: Vec<MemberInfo>,
        history: Vec<ChatMessage>,
        gone_files: Vec<FileId>,
    },
    Message(ChatMessage),
    MemberJoined(MemberInfo),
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
    /// A send_text / share_file / set_nickname was rejected by the hub.
    ActionFailed {
        code: ErrorCode,
        client_msg_id: Option<String>,
    },
    ShareProgress {
        client_msg_id: String,
        hashed_bytes: u64,
        total_bytes: u64,
    },
    ShareFailed {
        client_msg_id: String,
        code: ErrorCode,
    },
    DownloadStarted {
        download_id: DownloadId,
        file_id: FileId,
        path: PathBuf,
    },
    DownloadProgress {
        download_id: DownloadId,
        file_id: FileId,
        done_bytes: u64,
        total_bytes: u64,
        bytes_per_sec: u64,
    },
    DownloadFinished {
        download_id: DownloadId,
        file_id: FileId,
        path: PathBuf,
    },
    DownloadFailed {
        download_id: DownloadId,
        file_id: FileId,
        code: ErrorCode,
    },
    DownloadCancelled {
        download_id: DownloadId,
        file_id: FileId,
    },
    /// Last event, always. After it the stream ends.
    Closed {
        reason: CloseReason,
    },
}

/// How local actions reach the hub.
#[allow(dead_code)] // wired up in T22/T23
pub(crate) enum Link {
    Host(tokio::sync::mpsc::Sender<hub::HubCmd>),
    Guest(tokio::sync::mpsc::Sender<ClientMsg>),
}

#[allow(dead_code)] // wired up in T22/T23
pub(crate) struct RoomInner {
    pub ticket: String,
    pub me: MemberId,
    pub is_host: bool,
    pub link: Link,
    pub events: UnboundedSender<RoomEvent>,
    pub cancel: CancellationToken,
    pub tasks: std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>,
    pub cfg: RoomConfig,
    pub room_cache: PathBuf,
    pub endpoint: iroh::endpoint::Endpoint,
    pub closed: AtomicBool,
}

#[derive(Clone)]
pub struct Room {
    pub(crate) inner: Arc<RoomInner>,
}

impl Room {
    #[allow(dead_code)] // used from T22 on
    pub(crate) fn new(inner: RoomInner) -> Self {
        Self {
            inner: Arc::new(inner),
        }
    }

    /// The invite code. Host: the room ticket. Guest: the ticket used to join.
    pub fn ticket(&self) -> String {
        self.inner.ticket.clone()
    }

    pub fn me(&self) -> MemberId {
        self.inner.me
    }

    pub fn is_host(&self) -> bool {
        self.inner.is_host
    }

    /// Fire-and-forget; the result arrives as `RoomEvent::Message` (echo) or `ActionFailed`.
    pub async fn send_text(&self, _client_msg_id: String, _text: String) -> Result<(), CoreError> {
        Err(CoreError::Code(Code::Internal))
    }

    pub async fn share_file(
        &self,
        _client_msg_id: String,
        _path: PathBuf,
    ) -> Result<(), CoreError> {
        Err(CoreError::Code(Code::Internal))
    }

    pub async fn set_nickname(&self, _nickname: String) -> Result<(), CoreError> {
        Err(CoreError::Code(Code::Internal))
    }

    pub async fn download(&self, _file_id: FileId) -> Result<DownloadId, CoreError> {
        Err(CoreError::Code(Code::Internal))
    }

    pub async fn cancel_download(&self, _download_id: DownloadId) -> Result<(), CoreError> {
        Err(CoreError::Code(Code::Internal))
    }

    /// Idempotent. Emits `Closed{YouLeft}`.
    pub async fn leave(&self) {}
}

pub async fn create_room(
    _cfg: RoomConfig,
) -> Result<(Room, UnboundedReceiver<RoomEvent>), CoreError> {
    Err(CoreError::Code(Code::Internal))
}

pub async fn join_room(
    _ticket: &str,
    _cfg: RoomConfig,
) -> Result<(Room, UnboundedReceiver<RoomEvent>), CoreError> {
    Err(CoreError::Code(Code::Internal))
}
