//! Local adapter: turns the local member's `ServerMsg` stream into `RoomEvent`s
//! (`docs/ARCHITECTURE.md` §3.6).

use tokio::sync::mpsc::UnboundedSender;

use crate::proto::messages::{MemberId, ServerMsg};
use crate::room::RoomEvent;

/// Context of the local member (host or guest).
#[allow(dead_code)] // files/downloads fields arrive in M3
#[derive(Clone)]
pub(crate) struct LocalCtx {
    pub me: MemberId,
    pub events: UnboundedSender<RoomEvent>,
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
        } => ctx.emit(RoomEvent::Welcome {
            you,
            members,
            history,
            gone_files,
        }),
        ServerMsg::Message { msg } => ctx.emit(RoomEvent::Message(msg)),
        ServerMsg::MemberJoined { member } => ctx.emit(RoomEvent::MemberJoined(member)),
        ServerMsg::MemberLeft { member_id } => ctx.emit(RoomEvent::MemberLeft { member_id }),
        ServerMsg::MemberUpdated {
            member,
            old_nickname,
        } => ctx.emit(RoomEvent::MemberUpdated {
            member,
            old_nickname,
        }),
        ServerMsg::FileGone { file_id } => ctx.emit(RoomEvent::FileGone { file_id }),
        ServerMsg::Error {
            code,
            client_msg_id,
        } => ctx.emit(RoomEvent::ActionFailed {
            code,
            client_msg_id,
        }),
        // Handled by the connection tasks, or not local to this member.
        ServerMsg::Reject { .. }
        | ServerMsg::ServeChunk { .. }
        | ServerMsg::CancelServe { .. }
        | ServerMsg::ChunkError { .. }
        | ServerMsg::Ping { .. }
        | ServerMsg::Pong { .. }
        | ServerMsg::RoomClosed => {}
    }
}
