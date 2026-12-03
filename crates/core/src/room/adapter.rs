//! Local adapter: turns the local member's `ServerMsg` stream into `RoomEvent`s
//! (`docs/ARCHITECTURE.md` §3.6).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc::UnboundedSender;

use crate::error::ErrorCode;
use crate::files::download::DownloadRegistry;
use crate::files::shared::SharedFiles;
use crate::proto::messages::{FileId, FileMeta, MemberId, MessageBody, ServerMsg};
use crate::room::{DownloadId, RoomEvent};
use tokio_util::sync::CancellationToken;

/// Context of the local member (host or guest).
#[allow(dead_code)] // files/downloads fields arrive in M3
#[derive(Clone)]
pub(crate) struct LocalCtx {
    pub me: MemberId,
    pub events: UnboundedSender<RoomEvent>,
    pub shared: Arc<SharedFiles>,
    pub files_seen: Arc<Mutex<HashMap<FileId, (MemberId, FileMeta)>>>,
    pub registry: Arc<DownloadRegistry>,
    pub downloads: Arc<Mutex<HashMap<DownloadId, (FileId, CancellationToken)>>>,
}

fn seen(ctx: &LocalCtx) -> std::sync::MutexGuard<'_, HashMap<FileId, (MemberId, FileMeta)>> {
    match ctx.files_seen.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

fn track_message(ctx: &LocalCtx, msg: &crate::proto::messages::ChatMessage) {
    if let MessageBody::File { file_id, meta } = &msg.body {
        seen(ctx).insert(*file_id, (msg.from, meta.clone()));
    }
}

impl LocalCtx {
    fn emit(&self, event: RoomEvent) {
        let _ = self.events.send(event);
    }
}

pub(crate) fn handle(ctx: &LocalCtx, msg: ServerMsg) {
    match msg {
        ServerMsg::Welcome {
            you,
            members,
            history,
            gone_files,
        } => {
            for msg in &history {
                track_message(ctx, msg);
            }
            for file_id in &gone_files {
                seen(ctx).remove(file_id);
            }
            ctx.emit(RoomEvent::Welcome {
                you,
                members,
                history,
                gone_files,
            })
        }
        ServerMsg::Message { msg } => {
            track_message(ctx, &msg);
            // Our own offer came back: bind the client id to the assigned FileId.
            if msg.from == ctx.me {
                if let (MessageBody::File { file_id, .. }, Some(cid)) =
                    (&msg.body, msg.client_msg_id.as_deref())
                {
                    let _ = ctx.shared.bind(cid, *file_id);
                }
            }
            ctx.emit(RoomEvent::Message(msg))
        }
        ServerMsg::MemberJoined { member } => ctx.emit(RoomEvent::MemberJoined(member)),
        ServerMsg::MemberLeft { member_id } => ctx.emit(RoomEvent::MemberLeft { member_id }),
        ServerMsg::MemberUpdated {
            member,
            old_nickname,
        } => ctx.emit(RoomEvent::MemberUpdated {
            member,
            old_nickname,
        }),
        ServerMsg::FileGone { file_id } => {
            seen(ctx).remove(&file_id);
            if let Some(file) = ctx.shared.remove(file_id) {
                let _ = std::fs::remove_file(&file.index_path);
            }
            let downloads = match ctx.downloads.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            for (id, (fid, _token)) in downloads.iter() {
                if *fid == file_id {
                    // Fail the in-flight requests, not the download token: the
                    // download must end as `DownloadFailed{FileGone}`.
                    ctx.registry.fail_download(*id, ErrorCode::FileGone);
                }
            }
            drop(downloads);
            ctx.emit(RoomEvent::FileGone { file_id })
        }
        ServerMsg::Error {
            code,
            client_msg_id,
        } => ctx.emit(RoomEvent::ActionFailed {
            code,
            client_msg_id,
        }),
        ServerMsg::ChunkError { req_id, code } => ctx.registry.fail(req_id, code),
        // Handled by the connection tasks, or not local to this member.
        ServerMsg::Reject { .. }
        | ServerMsg::ServeChunk { .. }
        | ServerMsg::CancelServe { .. }
        | ServerMsg::Ping { .. }
        | ServerMsg::Pong { .. }
        | ServerMsg::RoomClosed => {}
    }
}
