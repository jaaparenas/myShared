//! Public room API: configuration, events and the `Room` handle
//! (`docs/ARCHITECTURE.md` §3.3).

pub(crate) mod adapter;
#[allow(dead_code)] // used by the hub
pub(crate) mod bucket;
pub(crate) mod guest;
pub(crate) mod host;
pub(crate) mod hub;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio_util::sync::CancellationToken;

use crate::error::{CoreError, ErrorCode};
use crate::limits::HOST_MEMBER_ID;
use crate::net;
use crate::proto::messages::{
    ChatMessage, ClientMsg, ErrorCode as Code, FileId, MemberId, MemberInfo,
};
use crate::ticket::Ticket;
use crate::util::{normalize_nickname, normalize_text};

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
pub(crate) enum Link {
    Host(tokio::sync::mpsc::Sender<hub::HubCmd>),
    #[allow(dead_code)] // constructed by join_room in T23
    Guest(tokio::sync::mpsc::Sender<ClientMsg>),
}

pub(crate) struct RoomInner {
    pub ticket: String,
    pub me: MemberId,
    pub is_host: bool,
    pub link: Link,
    pub events: UnboundedSender<RoomEvent>,
    pub cancel: CancellationToken,
    pub tasks: std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>,
    #[allow(dead_code)] // read by the guest client in T23
    pub cfg: RoomConfig,
    pub room_cache: PathBuf,
    pub endpoint: iroh::endpoint::Endpoint,
    /// Guest only: the control connection, used by `leave()`.
    #[allow(dead_code)]
    pub conn: Option<iroh::endpoint::Connection>,
    pub closed: AtomicBool,
}

#[derive(Clone)]
pub struct Room {
    pub(crate) inner: Arc<RoomInner>,
}

impl Room {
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

    fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::SeqCst)
    }

    fn take_tasks(&self) -> Vec<tokio::task::JoinHandle<()>> {
        let mut guard = match self.inner.tasks.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        std::mem::take(&mut *guard)
    }

    /// Fire-and-forget; the result arrives as `RoomEvent::Message` (echo) or `ActionFailed`.
    pub async fn send_text(&self, client_msg_id: String, text: String) -> Result<(), CoreError> {
        if self.is_closed() {
            return Err(ErrorCode::NotInRoom.into());
        }
        let text = normalize_text(&text)
            .map_err(CoreError::Code)?
            .ok_or(CoreError::Code(ErrorCode::TextTooLong))?;
        match &self.inner.link {
            Link::Host(tx) => {
                let msg = ClientMsg::SendText {
                    client_msg_id,
                    text,
                };
                tx.send(hub::HubCmd::FromMember {
                    member: HOST_MEMBER_ID,
                    msg,
                })
                .await
                .map_err(|_| CoreError::Code(ErrorCode::NotInRoom))?;
                Ok(())
            }
            Link::Guest(tx) => match tx.try_send(ClientMsg::SendText {
                client_msg_id,
                text,
            }) {
                Ok(()) => Ok(()),
                Err(mpsc::error::TrySendError::Full(_)) => {
                    let _ = self.inner.events.send(RoomEvent::ActionFailed {
                        code: ErrorCode::RateLimited,
                        client_msg_id: None,
                    });
                    Ok(())
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    Err(CoreError::Code(ErrorCode::NotInRoom))
                }
            },
        }
    }

    /// Validates the path, spawns indexing (ShareProgress events), then sends the offer.
    pub async fn share_file(
        &self,
        _client_msg_id: String,
        _path: PathBuf,
    ) -> Result<(), CoreError> {
        Err(CoreError::Code(Code::Internal))
    }

    pub async fn set_nickname(&self, nickname: String) -> Result<(), CoreError> {
        if self.is_closed() {
            return Err(ErrorCode::NotInRoom.into());
        }
        let nickname =
            normalize_nickname(&nickname).ok_or(CoreError::Code(ErrorCode::BadNickname))?;
        match &self.inner.link {
            Link::Host(tx) => {
                tx.send(hub::HubCmd::FromMember {
                    member: HOST_MEMBER_ID,
                    msg: ClientMsg::SetNickname { nickname },
                })
                .await
                .map_err(|_| CoreError::Code(ErrorCode::NotInRoom))?;
                Ok(())
            }
            Link::Guest(tx) => match tx.try_send(ClientMsg::SetNickname { nickname }) {
                Ok(()) => Ok(()),
                Err(mpsc::error::TrySendError::Full(_)) => {
                    let _ = self.inner.events.send(RoomEvent::ActionFailed {
                        code: ErrorCode::RateLimited,
                        client_msg_id: None,
                    });
                    Ok(())
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    Err(CoreError::Code(ErrorCode::NotInRoom))
                }
            },
        }
    }

    pub async fn download(&self, _file_id: FileId) -> Result<DownloadId, CoreError> {
        Err(CoreError::Code(Code::Internal))
    }

    pub async fn cancel_download(&self, _download_id: DownloadId) -> Result<(), CoreError> {
        Err(CoreError::Code(Code::Internal))
    }

    /// Host: closes the room for everyone. Guest: leaves. Idempotent.
    pub async fn leave(&self) {
        let already_closed = self.inner.closed.swap(true, Ordering::SeqCst);
        match &self.inner.link {
            Link::Host(tx) => {
                let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                if tx
                    .send(hub::HubCmd::Close { reply: reply_tx })
                    .await
                    .is_ok()
                {
                    let _ = tokio::time::timeout(Duration::from_secs(3), reply_rx).await;
                    // Let every guest writer flush `RoomClosed` before the
                    // endpoint (and with it all connections) is closed.
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
            }
            Link::Guest(tx) => {
                let _ = tx.try_send(ClientMsg::Leave);
                tokio::time::sleep(Duration::from_millis(50)).await;
                if let Some(conn) = &self.inner.conn {
                    conn.close(0u32.into(), b"leave");
                }
            }
        }
        let _ = tokio::time::timeout(Duration::from_secs(3), self.inner.endpoint.close()).await;
        self.inner.cancel.cancel();
        for task in self.take_tasks() {
            task.abort();
        }
        let _ = std::fs::remove_dir_all(&self.inner.room_cache);
        if !already_closed {
            let _ = self.inner.events.send(RoomEvent::Closed {
                reason: CloseReason::YouLeft,
            });
        }
    }

    /// Test-only: kills every host task and the endpoint without sending
    /// `RoomClosed`, simulating a host crash.
    #[doc(hidden)]
    pub fn abort_for_test(&self) {
        self.inner.closed.store(true, Ordering::SeqCst);
        self.inner.cancel.cancel();
        for task in self.take_tasks() {
            task.abort();
        }
        let endpoint = self.inner.endpoint.clone();
        tokio::spawn(async move { endpoint.close().await });
    }
}

pub async fn create_room(
    cfg: RoomConfig,
) -> Result<(Room, UnboundedReceiver<RoomEvent>), CoreError> {
    let nickname =
        normalize_nickname(&cfg.nickname).ok_or(CoreError::Code(ErrorCode::BadNickname))?;
    std::fs::create_dir_all(&cfg.download_dir)?;
    let room_cache = host::prepare_room_cache(&cfg)?;
    let endpoint = net::bind(&cfg.network).await?;
    let secret: [u8; 32] = rand::random();
    let ticket = Ticket::new(net::ticket_addr(&endpoint, &cfg.network), secret).encode();

    let (events_tx, events_rx) = mpsc::unbounded_channel();
    let (host_out_tx, mut host_out_rx) = mpsc::unbounded_channel();
    let (hub_tx, hub_task) = hub::spawn_hub(secret, nickname, host_out_tx);

    let ctx = adapter::LocalCtx {
        me: HOST_MEMBER_ID,
        events: events_tx.clone(),
    };
    let adapter_task = tokio::spawn(async move {
        while let Some(msg) = host_out_rx.recv().await {
            adapter::handle(&ctx, msg);
        }
    });

    let cancel = CancellationToken::new();
    let accept_task = tokio::spawn(host::accept_loop(
        endpoint.clone(),
        secret,
        hub_tx.clone(),
        cancel.clone(),
    ));

    let inner = RoomInner {
        ticket,
        me: HOST_MEMBER_ID,
        is_host: true,
        link: Link::Host(hub_tx),
        events: events_tx,
        cancel,
        tasks: std::sync::Mutex::new(vec![hub_task, adapter_task, accept_task]),
        cfg,
        room_cache,
        endpoint,
        conn: None,
        closed: AtomicBool::new(false),
    };
    tracing::info!(target: "myshared::hub", "room created");
    Ok((Room::new(inner), events_rx))
}

pub async fn join_room(
    ticket: &str,
    cfg: RoomConfig,
) -> Result<(Room, UnboundedReceiver<RoomEvent>), CoreError> {
    guest::join(ticket, cfg).await
}
