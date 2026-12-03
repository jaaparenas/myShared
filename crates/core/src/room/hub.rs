//! Hub actor: all room state lives in one task (`docs/ARCHITECTURE.md` §3.4).
#![allow(dead_code)] // wired into the host connection tasks from T22 on

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::Duration;

use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::sync::oneshot;

use crate::error::ErrorCode;
use crate::files::download::DownloadRegistry;
use crate::files::naming::sanitize_file_name;
use crate::files::shared::SharedFiles;
use crate::limits::{
    CHUNK_SIZE, HISTORY_LEN, HOST_MEMBER_ID, MAX_FILE_SIZE, MAX_INFLIGHT_PER_REQUESTER, MAX_MEMBERS,
};
use crate::merkle;
use crate::proto::messages::{
    ChatMessage, ClientMsg, FileId, FileMeta, MemberId, MemberInfo, MessageBody, MessageId,
    ServerMsg,
};
use crate::room::bucket::TokenBucket;
use crate::util::{normalize_nickname, normalize_text, now_ms, valid_client_msg_id};

pub(crate) enum Outbound {
    Local(UnboundedSender<ServerMsg>),
    Remote(mpsc::Sender<ServerMsg>),
}

pub(crate) struct MemberSlot {
    pub info: MemberInfo,
    pub outbound: Outbound,
    pub conn: Option<iroh::endpoint::Connection>,
    pub bucket: TokenBucket,
}

pub(crate) struct FileEntry {
    pub owner: MemberId,
    pub meta: FileMeta,
    pub gone: bool,
}

pub(crate) struct RelayEntry {
    pub requester: MemberId,
    pub req_id: u64,
    pub owner: MemberId,
    pub file_id: FileId,
    pub index: u64,
    pub created: tokio::time::Instant,
}

#[allow(dead_code)] // used from T33 on
pub(crate) enum RelayTarget {
    /// Forward to a guest: open a uni stream on `conn` with id = req_id.
    Remote {
        conn: iroh::endpoint::Connection,
        req_id: u64,
        index: u64,
        chunk_len: usize,
    },
    /// The host itself requested it: read the whole chunk and deliver to host_downloads.
    Local {
        req_id: u64,
        index: u64,
        chunk_len: usize,
    },
}

#[allow(dead_code)] // file/chunk arms are wired in M3
pub(crate) enum HubCmd {
    Join {
        nickname: String,
        conn: iroh::endpoint::Connection,
        outbound: mpsc::Sender<ServerMsg>,
        reply: oneshot::Sender<Result<MemberId, ErrorCode>>,
    },
    FromMember {
        member: MemberId,
        msg: ClientMsg,
    },
    MemberGone {
        member: MemberId,
    },
    TakeRelay {
        relay_id: u64,
        owner: MemberId,
        reply: oneshot::Sender<Option<RelayTarget>>,
    },
    DirectDone {
        requester: MemberId,
        req_id: u64,
        error: Option<ErrorCode>,
    },
    Tick,
    Close {
        reply: oneshot::Sender<()>,
    },
}

pub(crate) struct HubState {
    pub secret: [u8; 32],
    pub members: BTreeMap<MemberId, MemberSlot>,
    pub next_member_id: MemberId,
    pub history: VecDeque<ChatMessage>,
    pub next_message_id: MessageId,
    pub files: HashMap<FileId, FileEntry>,
    pub next_file_id: FileId,
    pub relays: HashMap<u64, RelayEntry>,
    pub next_relay_id: u64,
    pub direct_inflight: HashMap<MemberId, usize>,
    /// Files the host itself shares.
    pub shared: std::sync::Arc<SharedFiles>,
    /// In-flight chunk requests of the host itself.
    pub host_downloads: std::sync::Arc<DownloadRegistry>,
    /// Sender to our own command channel (used by spawned serve tasks).
    pub hub_tx: mpsc::Sender<HubCmd>,
    pub closed: bool,
}

impl HubState {
    pub fn new(
        secret: [u8; 32],
        host_nickname: String,
        host_outbound: UnboundedSender<ServerMsg>,
        shared: std::sync::Arc<SharedFiles>,
        host_downloads: std::sync::Arc<DownloadRegistry>,
        hub_tx: mpsc::Sender<HubCmd>,
    ) -> Self {
        let host = MemberInfo {
            id: HOST_MEMBER_ID,
            nickname: host_nickname,
            is_host: true,
            joined_at: now_ms(),
        };
        let welcome = ServerMsg::Welcome {
            you: HOST_MEMBER_ID,
            members: vec![host.clone()],
            history: Vec::new(),
            gone_files: Vec::new(),
        };
        let _ = host_outbound.send(welcome);
        let mut members = BTreeMap::new();
        members.insert(
            HOST_MEMBER_ID,
            MemberSlot {
                info: host,
                outbound: Outbound::Local(host_outbound),
                conn: None,
                bucket: TokenBucket::new(),
            },
        );
        Self {
            secret,
            members,
            next_member_id: HOST_MEMBER_ID + 1,
            history: VecDeque::new(),
            next_message_id: 1,
            files: HashMap::new(),
            next_file_id: 1,
            relays: HashMap::new(),
            next_relay_id: 1,
            direct_inflight: HashMap::new(),
            shared,
            host_downloads,
            hub_tx,
            closed: false,
        }
    }

    fn take_token(&mut self, member: MemberId) -> bool {
        match self.members.get_mut(&member) {
            Some(slot) => slot.bucket.try_take(),
            None => false,
        }
    }

    /// Sends one message; returns the member id when its queue is unusable.
    fn send_to(&mut self, member: MemberId, msg: ServerMsg) -> Option<MemberId> {
        let slot = self.members.get(&member)?;
        match &slot.outbound {
            Outbound::Local(tx) => {
                let _ = tx.send(msg);
                None
            }
            Outbound::Remote(tx) => match tx.try_send(msg) {
                Ok(()) => None,
                Err(mpsc::error::TrySendError::Full(_))
                | Err(mpsc::error::TrySendError::Closed(_)) => Some(member),
            },
        }
    }

    fn broadcast(&mut self, msg: ServerMsg, deferred: &mut Vec<MemberId>) {
        let ids: Vec<MemberId> = self.members.keys().copied().collect();
        for id in ids {
            if let Some(dead) = self.send_to(id, msg.clone()) {
                deferred.push(dead);
            }
        }
    }

    fn broadcast_except(&mut self, skip: MemberId, msg: ServerMsg, deferred: &mut Vec<MemberId>) {
        let ids: Vec<MemberId> = self.members.keys().copied().collect();
        for id in ids {
            if id == skip {
                continue;
            }
            if let Some(dead) = self.send_to(id, msg.clone()) {
                deferred.push(dead);
            }
        }
    }

    fn send_error(
        &mut self,
        member: MemberId,
        code: ErrorCode,
        client_msg_id: Option<String>,
        deferred: &mut Vec<MemberId>,
    ) {
        if let Some(dead) = self.send_to(
            member,
            ServerMsg::Error {
                code,
                client_msg_id,
            },
        ) {
            deferred.push(dead);
        }
    }

    fn protocol_violation(&mut self, member: MemberId, deferred: &mut Vec<MemberId>) {
        if let Some(conn) = self.members.get(&member).and_then(|s| s.conn.as_ref()) {
            conn.close(2u32.into(), b"protocol");
        }
        deferred.push(member);
    }

    fn push_history(&mut self, msg: ChatMessage) {
        self.history.push_back(msg);
        while self.history.len() > HISTORY_LEN {
            self.history.pop_front();
        }
    }

    fn join(
        &mut self,
        nickname: String,
        conn: iroh::endpoint::Connection,
        outbound: mpsc::Sender<ServerMsg>,
        deferred: &mut Vec<MemberId>,
    ) -> Result<MemberId, ErrorCode> {
        if self.closed {
            return Err(ErrorCode::NotInRoom);
        }
        let nick = normalize_nickname(&nickname).ok_or(ErrorCode::BadNickname)?;
        if self.members.len() >= MAX_MEMBERS {
            return Err(ErrorCode::RoomFull);
        }
        let id = self.next_member_id;
        let info = MemberInfo {
            id,
            nickname: nick,
            is_host: false,
            joined_at: now_ms(),
        };
        let mut members: Vec<MemberInfo> = self.members.values().map(|s| s.info.clone()).collect();
        members.push(info.clone());
        let welcome = ServerMsg::Welcome {
            you: id,
            members,
            history: self.history.iter().cloned().collect(),
            gone_files: self
                .files
                .iter()
                .filter(|(_, e)| e.gone)
                .map(|(f, _)| *f)
                .collect(),
        };
        outbound
            .try_send(welcome)
            .map_err(|_| ErrorCode::Internal)?;
        self.next_member_id = id + 1;
        self.members.insert(
            id,
            MemberSlot {
                info: info.clone(),
                outbound: Outbound::Remote(outbound),
                conn: Some(conn),
                bucket: TokenBucket::new(),
            },
        );
        self.broadcast_except(id, ServerMsg::MemberJoined { member: info }, deferred);
        tracing::info!(target: "myshared::hub", member = id, "member joined");
        Ok(id)
    }

    fn on_member_msg(&mut self, member: MemberId, msg: ClientMsg, deferred: &mut Vec<MemberId>) {
        if !self.members.contains_key(&member) {
            return;
        }
        match msg {
            ClientMsg::SendText {
                client_msg_id,
                text,
            } => self.on_send_text(member, client_msg_id, text, deferred),
            ClientMsg::SetNickname { nickname } => self.on_set_nickname(member, nickname, deferred),
            ClientMsg::OfferFile {
                client_msg_id,
                meta,
            } => self.on_offer_file(member, client_msg_id, meta, deferred),
            ClientMsg::Leave => self.remove_member(member, deferred),
            ClientMsg::ChunkRequest {
                req_id,
                file_id,
                index,
            } => self.on_chunk_request(member, req_id, file_id, index, deferred),
            ClientMsg::ChunkCancel { req_id } => self.on_chunk_cancel(member, req_id, deferred),
            ClientMsg::ServeError { relay_id, code } => {
                self.on_serve_error(member, relay_id, code, deferred)
            }
            // Keepalive is handled by the connection tasks.
            ClientMsg::Ping { .. } | ClientMsg::Pong { .. } => {}
            ClientMsg::Join { .. } => self.protocol_violation(member, deferred),
        }
    }

    fn on_send_text(
        &mut self,
        member: MemberId,
        client_msg_id: String,
        text: String,
        deferred: &mut Vec<MemberId>,
    ) {
        if !valid_client_msg_id(&client_msg_id) {
            self.protocol_violation(member, deferred);
            return;
        }
        if !self.take_token(member) {
            self.send_error(
                member,
                ErrorCode::RateLimited,
                Some(client_msg_id),
                deferred,
            );
            return;
        }
        let text = match normalize_text(&text) {
            Ok(Some(t)) => t,
            Ok(None) => return,
            Err(code) => {
                self.send_error(member, code, Some(client_msg_id), deferred);
                return;
            }
        };
        let Some(nick) = self.members.get(&member).map(|s| s.info.nickname.clone()) else {
            return;
        };
        let msg = ChatMessage {
            id: self.next_message_id,
            from: member,
            from_nickname: nick,
            ts: now_ms(),
            client_msg_id: Some(client_msg_id),
            body: MessageBody::Text { text },
        };
        self.next_message_id += 1;
        self.push_history(msg.clone());
        self.broadcast(ServerMsg::Message { msg }, deferred);
    }

    fn chunk_error(
        &mut self,
        member: MemberId,
        req_id: u64,
        code: ErrorCode,
        deferred: &mut Vec<MemberId>,
    ) {
        let msg = ServerMsg::ChunkError { req_id, code };
        if let Some(dead) = self.send_to(member, msg) {
            deferred.push(dead);
        }
    }

    fn relays_of(&self, requester: MemberId) -> usize {
        self.relays
            .values()
            .filter(|r| r.requester == requester)
            .count()
    }

    fn on_chunk_request(
        &mut self,
        member: MemberId,
        req_id: u64,
        file_id: FileId,
        index: u64,
        deferred: &mut Vec<MemberId>,
    ) {
        let Some(entry) = self.files.get(&file_id) else {
            self.chunk_error(member, req_id, ErrorCode::FileGone, deferred);
            return;
        };
        if entry.gone {
            self.chunk_error(member, req_id, ErrorCode::FileGone, deferred);
            return;
        }
        let owner = entry.owner;
        let total_chunks = entry.meta.total_chunks;
        if owner == member {
            self.chunk_error(member, req_id, ErrorCode::Internal, deferred);
            return;
        }
        if index >= total_chunks {
            self.protocol_violation(member, deferred);
            return;
        }
        let inflight =
            self.direct_inflight.get(&member).copied().unwrap_or(0) + self.relays_of(member);
        if inflight >= MAX_INFLIGHT_PER_REQUESTER {
            self.chunk_error(member, req_id, ErrorCode::RateLimited, deferred);
            return;
        }

        if owner != HOST_MEMBER_ID {
            // Guest-owned file: allocate a relay and ask the owner to serve it.
            if !self.members.contains_key(&owner) {
                self.chunk_error(member, req_id, ErrorCode::FileGone, deferred);
                return;
            }
            let relay_id = self.next_relay_id;
            self.next_relay_id += 1;
            self.relays.insert(
                relay_id,
                RelayEntry {
                    requester: member,
                    req_id,
                    owner,
                    file_id,
                    index,
                    created: tokio::time::Instant::now(),
                },
            );
            let msg = ServerMsg::ServeChunk {
                relay_id,
                file_id,
                index,
            };
            if let Some(dead) = self.send_to(owner, msg) {
                deferred.push(dead);
            }
            return;
        }

        let Some(file) = self.shared.get(file_id) else {
            self.chunk_error(member, req_id, ErrorCode::FileGone, deferred);
            return;
        };
        let Some(conn) = self.members.get(&member).and_then(|s| s.conn.clone()) else {
            self.chunk_error(member, req_id, ErrorCode::FileGone, deferred);
            return;
        };
        *self.direct_inflight.entry(member).or_insert(0) += 1;
        let hub_tx = self.hub_tx.clone();
        tokio::spawn(async move {
            let error = crate::files::shared::serve_chunk(&conn, req_id, file, index)
                .await
                .err();
            let _ = hub_tx
                .send(HubCmd::DirectDone {
                    requester: member,
                    req_id,
                    error,
                })
                .await;
        });
    }

    fn on_chunk_cancel(&mut self, member: MemberId, req_id: u64, deferred: &mut Vec<MemberId>) {
        let matching: Vec<u64> = self
            .relays
            .iter()
            .filter(|(_, r)| r.requester == member && r.req_id == req_id)
            .map(|(id, _)| *id)
            .collect();
        for relay_id in matching {
            if let Some(relay) = self.relays.remove(&relay_id) {
                let msg = ServerMsg::CancelServe { relay_id };
                if let Some(dead) = self.send_to(relay.owner, msg) {
                    deferred.push(dead);
                }
            }
        }
    }

    fn on_serve_error(
        &mut self,
        owner: MemberId,
        relay_id: u64,
        code: ErrorCode,
        deferred: &mut Vec<MemberId>,
    ) {
        let Some(relay) = self.relays.get(&relay_id) else {
            return;
        };
        if relay.owner != owner {
            return;
        }
        let Some(relay) = self.relays.remove(&relay_id) else {
            return;
        };
        self.chunk_error(relay.requester, relay.req_id, code, deferred);
    }

    fn on_direct_done(
        &mut self,
        requester: MemberId,
        req_id: u64,
        error: Option<ErrorCode>,
        deferred: &mut Vec<MemberId>,
    ) {
        if let Some(count) = self.direct_inflight.get_mut(&requester) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.direct_inflight.remove(&requester);
            }
        }
        if let Some(code) = error {
            self.chunk_error(requester, req_id, code, deferred);
        }
    }

    fn on_offer_file(
        &mut self,
        member: MemberId,
        client_msg_id: String,
        meta: FileMeta,
        deferred: &mut Vec<MemberId>,
    ) {
        if !valid_client_msg_id(&client_msg_id) {
            self.protocol_violation(member, deferred);
            return;
        }
        if !self.take_token(member) {
            self.send_error(
                member,
                ErrorCode::RateLimited,
                Some(client_msg_id),
                deferred,
            );
            return;
        }
        // A name that does not survive sanitising unchanged is a protocol violation.
        if sanitize_file_name(&meta.name).as_deref() != Some(meta.name.as_str()) {
            self.protocol_violation(member, deferred);
            return;
        }
        if meta.chunk_size != CHUNK_SIZE {
            self.protocol_violation(member, deferred);
            return;
        }
        if meta.size == 0 {
            self.send_error(member, ErrorCode::FileEmpty, Some(client_msg_id), deferred);
            return;
        }
        if meta.size > MAX_FILE_SIZE {
            self.send_error(
                member,
                ErrorCode::FileTooLarge,
                Some(client_msg_id),
                deferred,
            );
            return;
        }
        if meta.total_chunks != merkle::n_chunks(meta.size, u64::from(meta.chunk_size)) {
            self.protocol_violation(member, deferred);
            return;
        }
        let Some(nick) = self.members.get(&member).map(|s| s.info.nickname.clone()) else {
            return;
        };
        let file_id = self.next_file_id;
        self.next_file_id += 1;
        self.files.insert(
            file_id,
            FileEntry {
                owner: member,
                meta: meta.clone(),
                gone: false,
            },
        );
        let msg = ChatMessage {
            id: self.next_message_id,
            from: member,
            from_nickname: nick,
            ts: now_ms(),
            client_msg_id: Some(client_msg_id),
            body: MessageBody::File { file_id, meta },
        };
        self.next_message_id += 1;
        self.push_history(msg.clone());
        self.broadcast(ServerMsg::Message { msg }, deferred);
    }

    fn on_set_nickname(
        &mut self,
        member: MemberId,
        nickname: String,
        deferred: &mut Vec<MemberId>,
    ) {
        if !self.take_token(member) {
            self.send_error(member, ErrorCode::RateLimited, None, deferred);
            return;
        }
        let Some(nick) = normalize_nickname(&nickname) else {
            self.send_error(member, ErrorCode::BadNickname, None, deferred);
            return;
        };
        let Some(slot) = self.members.get_mut(&member) else {
            return;
        };
        let old = std::mem::replace(&mut slot.info.nickname, nick);
        let info = slot.info.clone();
        self.broadcast(
            ServerMsg::MemberUpdated {
                member: info,
                old_nickname: old,
            },
            deferred,
        );
    }

    fn remove_member(&mut self, member: MemberId, deferred: &mut Vec<MemberId>) {
        if member == HOST_MEMBER_ID {
            return;
        }
        if self.members.remove(&member).is_none() {
            return;
        }
        tracing::info!(target: "myshared::hub", member, "member left");
        self.broadcast(ServerMsg::MemberLeft { member_id: member }, deferred);

        let mut gone = Vec::new();
        for (fid, entry) in self.files.iter_mut() {
            if entry.owner == member && !entry.gone {
                entry.gone = true;
                gone.push(*fid);
            }
        }
        gone.sort_unstable();
        for file_id in gone {
            self.broadcast(ServerMsg::FileGone { file_id }, deferred);
        }

        let owned: Vec<u64> = self
            .relays
            .iter()
            .filter(|(_, r)| r.owner == member)
            .map(|(id, _)| *id)
            .collect();
        for id in owned {
            if let Some(relay) = self.relays.remove(&id) {
                let msg = ServerMsg::ChunkError {
                    req_id: relay.req_id,
                    code: ErrorCode::FileGone,
                };
                if let Some(dead) = self.send_to(relay.requester, msg) {
                    deferred.push(dead);
                }
            }
        }

        let requested: Vec<u64> = self
            .relays
            .iter()
            .filter(|(_, r)| r.requester == member)
            .map(|(id, _)| *id)
            .collect();
        for id in requested {
            if let Some(relay) = self.relays.remove(&id) {
                let msg = ServerMsg::CancelServe { relay_id: id };
                if let Some(dead) = self.send_to(relay.owner, msg) {
                    deferred.push(dead);
                }
            }
        }
        self.direct_inflight.remove(&member);
    }

    fn flush_disconnects(&mut self, mut deferred: Vec<MemberId>) {
        let mut budget = MAX_MEMBERS * 2 + 8;
        while let Some(id) = deferred.pop() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            if !self.members.contains_key(&id) {
                continue;
            }
            if let Some(conn) = self.members.get(&id).and_then(|s| s.conn.clone()) {
                conn.close(3u32.into(), b"slow");
            }
            let mut again = Vec::new();
            self.remove_member(id, &mut again);
            deferred.extend(again);
        }
    }

    fn close(&mut self, deferred: &mut Vec<MemberId>) {
        self.broadcast(ServerMsg::RoomClosed, deferred);
        self.closed = true;
    }

    fn take_relay(&mut self, relay_id: u64, owner: MemberId) -> Option<RelayTarget> {
        let entry = self.relays.get(&relay_id)?;
        if entry.owner != owner {
            return None;
        }
        let entry = self.relays.remove(&relay_id)?;
        let meta = self.files.get(&entry.file_id)?.meta.clone();
        let chunk_len = merkle::chunk_len(meta.size, u64::from(CHUNK_SIZE), entry.index);
        if entry.requester == HOST_MEMBER_ID {
            return Some(RelayTarget::Local {
                req_id: entry.req_id,
                index: entry.index,
                chunk_len,
            });
        }
        let conn = self.members.get(&entry.requester)?.conn.clone()?;
        Some(RelayTarget::Remote {
            conn,
            req_id: entry.req_id,
            index: entry.index,
            chunk_len,
        })
    }

    fn tick(&mut self, deferred: &mut Vec<MemberId>) {
        let now = tokio::time::Instant::now();
        let expired: Vec<u64> = self
            .relays
            .iter()
            .filter(|(_, r)| now.duration_since(r.created) > crate::limits::CHUNK_TIMEOUT)
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            if let Some(relay) = self.relays.remove(&id) {
                let msg = ServerMsg::ChunkError {
                    req_id: relay.req_id,
                    code: ErrorCode::Timeout,
                };
                if let Some(dead) = self.send_to(relay.requester, msg) {
                    deferred.push(dead);
                }
            }
        }
    }
}

async fn run_hub(mut st: HubState, mut rx: mpsc::Receiver<HubCmd>) {
    while let Some(cmd) = rx.recv().await {
        let mut deferred: Vec<MemberId> = Vec::new();
        match cmd {
            HubCmd::Join {
                nickname,
                conn,
                outbound,
                reply,
            } => {
                let res = st.join(nickname, conn, outbound, &mut deferred);
                let _ = reply.send(res);
            }
            HubCmd::FromMember { member, msg } => st.on_member_msg(member, msg, &mut deferred),
            HubCmd::MemberGone { member } => st.remove_member(member, &mut deferred),
            HubCmd::TakeRelay {
                relay_id,
                owner,
                reply,
            } => {
                let _ = reply.send(st.take_relay(relay_id, owner));
            }
            HubCmd::DirectDone {
                requester,
                req_id,
                error,
            } => st.on_direct_done(requester, req_id, error, &mut deferred),
            HubCmd::Tick => st.tick(&mut deferred),
            HubCmd::Close { reply } => {
                st.close(&mut deferred);
                let _ = reply.send(());
                st.flush_disconnects(deferred);
                break;
            }
        }
        st.flush_disconnects(deferred);
        if st.closed {
            break;
        }
    }
}

pub(crate) fn spawn_hub(
    secret: [u8; 32],
    host_nickname: String,
    host_outbound: UnboundedSender<ServerMsg>,
    shared: std::sync::Arc<SharedFiles>,
    host_downloads: std::sync::Arc<DownloadRegistry>,
) -> (mpsc::Sender<HubCmd>, tokio::task::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel(4096);
    let state = HubState::new(
        secret,
        host_nickname,
        host_outbound,
        shared,
        host_downloads,
        tx.clone(),
    );

    let tick_tx = tx.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            if tick_tx.send(HubCmd::Tick).await.is_err() {
                break;
            }
        }
    });

    let handle = tokio::spawn(async move { run_hub(state, rx).await });
    (tx, handle)
}

#[cfg(test)]
impl HubState {
    /// Test-only member with an in-memory outbound (no network).
    fn insert_test_member(&mut self, nick: &str) -> (MemberId, mpsc::UnboundedReceiver<ServerMsg>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let id = self.next_member_id;
        self.next_member_id += 1;
        self.members.insert(
            id,
            MemberSlot {
                info: MemberInfo {
                    id,
                    nickname: nick.to_string(),
                    is_host: false,
                    joined_at: 0,
                },
                outbound: Outbound::Local(tx),
                conn: None,
                bucket: TokenBucket::new(),
            },
        );
        (id, rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> (HubState, mpsc::UnboundedReceiver<ServerMsg>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let shared = std::sync::Arc::new(SharedFiles::new());
        let (hub_tx, _hub_rx) = mpsc::channel(16);
        let downloads = std::sync::Arc::new(DownloadRegistry::new());
        (
            HubState::new([0u8; 32], "Host".to_string(), tx, shared, downloads, hub_tx),
            rx,
        )
    }

    fn text(cid: &str, t: &str) -> ClientMsg {
        ClientMsg::SendText {
            client_msg_id: cid.to_string(),
            text: t.to_string(),
        }
    }

    fn next_msg(rx: &mut mpsc::UnboundedReceiver<ServerMsg>) -> ServerMsg {
        rx.try_recv().expect("expected a message")
    }

    #[tokio::test(start_paused = true)]
    async fn text_gets_increasing_ids() {
        let (mut st, mut host_rx) = state();
        let (member, mut member_rx) = st.insert_test_member("Ana");
        for i in 0..3 {
            st.on_member_msg(member, text(&format!("c{i}"), "hi"), &mut Vec::new());
            tokio::time::advance(Duration::from_millis(100)).await;
        }
        // Host sees the welcome first.
        assert!(matches!(next_msg(&mut host_rx), ServerMsg::Welcome { .. }));
        for i in 0..3 {
            match next_msg(&mut member_rx) {
                ServerMsg::Message { msg } => {
                    assert_eq!(msg.id, i + 1);
                    assert_eq!(msg.from, member);
                    assert_eq!(msg.client_msg_id.as_deref(), Some(format!("c{i}").as_str()));
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn history_capped() {
        let (mut st, _host_rx) = state();
        let (member, _member_rx) = st.insert_test_member("Ana");
        for i in 0..HISTORY_LEN + 10 {
            st.on_member_msg(member, text(&format!("c{i}"), "x"), &mut Vec::new());
            tokio::time::advance(Duration::from_millis(100)).await;
        }
        assert_eq!(st.history.len(), HISTORY_LEN);
        assert_eq!(st.history.front().map(|m| m.id), Some(11));
        assert_eq!(st.history.back().map(|m| m.id), Some(510));
    }

    #[tokio::test(start_paused = true)]
    async fn rate_limit_after_burst() {
        let (mut st, _host_rx) = state();
        let (member, mut member_rx) = st.insert_test_member("Ana");
        let mut limited = 0;
        for i in 0..40 {
            st.on_member_msg(member, text(&format!("c{i}"), "spam"), &mut Vec::new());
        }
        while let Ok(msg) = member_rx.try_recv() {
            if matches!(
                msg,
                ServerMsg::Error {
                    code: ErrorCode::RateLimited,
                    ..
                }
            ) {
                limited += 1;
            }
        }
        assert!(limited >= 1, "expected some RateLimited errors");
        assert_eq!(st.history.len(), 20, "only the burst is accepted");
    }

    #[tokio::test(start_paused = true)]
    async fn nickname_change_broadcasts_old_name() {
        let (mut st, mut host_rx) = state();
        let (member, mut member_rx) = st.insert_test_member("Ana");
        st.on_member_msg(
            member,
            ClientMsg::SetNickname {
                nickname: "Bea".to_string(),
            },
            &mut Vec::new(),
        );
        let _ = next_msg(&mut host_rx); // welcome
        match next_msg(&mut member_rx) {
            ServerMsg::MemberUpdated {
                member: m,
                old_nickname,
            } => {
                assert_eq!(m.nickname, "Bea");
                assert_eq!(old_nickname, "Ana");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(
            st.members.get(&member).map(|s| s.info.nickname.as_str()),
            Some("Bea")
        );
    }

    #[tokio::test(start_paused = true)]
    async fn leave_broadcasts_member_left() {
        let (mut st, mut host_rx) = state();
        let (member, _member_rx) = st.insert_test_member("Ana");
        st.on_member_msg(member, ClientMsg::Leave, &mut Vec::new());
        let _ = next_msg(&mut host_rx); // welcome
        match next_msg(&mut host_rx) {
            ServerMsg::MemberLeft { member_id } => assert_eq!(member_id, member),
            other => panic!("unexpected {other:?}"),
        }
        assert!(!st.members.contains_key(&member));
    }

    #[tokio::test(start_paused = true)]
    async fn bad_text_is_rejected() {
        let (mut st, _host_rx) = state();
        let (member, mut member_rx) = st.insert_test_member("Ana");
        st.on_member_msg(
            member,
            text("c1", &"x".repeat(crate::limits::MAX_TEXT_CHARS + 1)),
            &mut Vec::new(),
        );
        match next_msg(&mut member_rx) {
            ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::TextTooLong),
            other => panic!("unexpected {other:?}"),
        }
        st.on_member_msg(member, text("c2", "   "), &mut Vec::new());
        assert!(st.history.is_empty(), "empty text is ignored");
    }
}
