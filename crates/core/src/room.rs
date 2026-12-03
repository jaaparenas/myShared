//! A room hosted by one peer: presence, chat and per-member download permission.
//!
//! The host is the hub. Members connect over the `myshared-room/1` ALPN, get a
//! slot, a random name and a live roster. Chat is fanned out by the host. File
//! downloads still use the transfer ALPN with the room token in `HELLO`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use iroh::endpoint::{Connection, Endpoint};
use iroh::EndpointAddr;
use std::sync::Mutex;
use tokio::sync::mpsc;

use crate::wire::{self, msg, read_msg, write_msg};

const ADJECTIVES: [&str; 12] = [
    "Zorro", "Lince", "Nutria", "Halcón", "Puma", "Tejón", "Cuervo", "Delfín", "Gato", "Búho",
    "Koala", "Panda",
];

pub struct Roster {
    pub files: Vec<String>,
    pub total_bytes: u64,
}

pub struct Peer {
    pub name: String,
    pub allowed: bool,
    tx: mpsc::UnboundedSender<(u8, Vec<u8>)>,
}

#[derive(Default)]
pub struct Hub {
    pub members: BTreeMap<u32, Peer>,
    pub log: Vec<wire::Chat>,
    next: u32,
}

impl Hub {
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    pub fn allowed(&self, slot: u32) -> bool {
        self.members.get(&slot).map(|p| p.allowed).unwrap_or(false)
    }

    fn register(&mut self, name: Option<String>) -> (u32, mpsc::UnboundedReceiver<(u8, Vec<u8>)>) {
        self.next = self.next.wrapping_add(1).max(1);
        let slot = self.next;
        let name = name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| {
                let a = ADJECTIVES[(slot as usize) % ADJECTIVES.len()];
                format!("{a} {}", 10 + slot)
            });
        let (tx, rx) = mpsc::unbounded_channel();
        self.members.insert(
            slot,
            Peer {
                name,
                allowed: true,
                tx,
            },
        );
        (slot, rx)
    }

    pub fn set_allowed(&mut self, slot: u32, allowed: bool) {
        if let Some(p) = self.members.get_mut(&slot) {
            p.allowed = allowed;
        }
    }

    pub fn rename(&mut self, slot: u32, name: String) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        if let Some(p) = self.members.get_mut(&slot) {
            p.name = name;
        }
    }

    pub fn snapshot(&self) -> Vec<wire::Member> {
        self.members
            .iter()
            .map(|(slot, p)| wire::Member {
                slot: *slot,
                name: p.name.clone(),
                allowed: p.allowed,
            })
            .collect()
    }

    fn state_for(&self, you: u32, roster: &Roster) -> wire::RoomState {
        wire::RoomState {
            you,
            members: self.snapshot(),
            files: roster.files.clone(),
            total_bytes: roster.total_bytes,
        }
    }

    pub fn say(&mut self, name: &str, text: String) {
        let c = wire::Chat {
            slot: 0,
            name: name.to_string(),
            text,
            ts: now(),
        };
        self.log.push(c.clone());
        if self.log.len() > 500 {
            self.log.remove(0);
        }
        self.push_chat(&c);
    }

    pub fn kick_all(&self) {
        for p in self.members.values() {
            let _ = p.tx.send((msg::KICKED, Vec::new()));
        }
    }

    pub fn push_state(&self, roster: &Roster) {
        for (slot, p) in &self.members {
            if let Ok(b) = wire::to_cbor(&self.state_for(*slot, roster)) {
                let _ = p.tx.send((msg::ROOM_STATE, b));
            }
        }
    }

    fn push_chat(&self, chat: &wire::Chat) {
        if let Ok(b) = wire::to_cbor(chat) {
            for p in self.members.values() {
                let _ = p.tx.send((msg::CHAT, b.clone()));
            }
        }
    }
}

/// Host side: one task per member connection.
pub async fn serve_stream(
    conn: Connection,
    mut send: iroh::endpoint::SendStream,
    mut recv: iroh::endpoint::RecvStream,
    hello_payload: Vec<u8>,
    hub: Arc<Mutex<Hub>>,
    roster: Arc<Roster>,
    sid: [u8; 16],
) -> Result<()> {
    let hello: wire::RoomHello = match wire::from_cbor(&hello_payload) {
        Ok(h) => h,
        Err(_) => return Ok(()),
    };
    if hello.ver != wire::VERSION || hello.sid != sid {
        let e = wire::ErrorMsg {
            code: wire::code::FORBIDDEN,
            msg: "la sala está cerrada o el ticket caducó".into(),
        };
        if let Ok(b) = wire::to_cbor(&e) {
            let _ = write_msg(&mut send, msg::ERROR, &b).await;
        }
        return Ok(());
    }

    let (slot, mut out_rx) = hub.lock().unwrap().register(hello.name);
    let state_bytes = {
        let h = hub.lock().unwrap();
        let b = wire::to_cbor(&h.state_for(slot, &roster))?;
        h.push_state(&roster);
        b
    };
    write_msg(&mut send, msg::ROOM_STATE, &state_bytes).await?;

    // Dedicated reader so `select!` never cancels a half-read frame.
    let (in_tx, mut in_rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok(Some(m)) = read_msg(&mut recv).await {
            if in_tx.send(m).is_err() {
                break;
            }
        }
    });

    loop {
        tokio::select! {
            inbound = in_rx.recv() => {
                let Some((ty, payload)) = inbound else { break };
                match ty {
                    msg::CHAT_SEND => {
                        let Ok(c) = wire::from_cbor::<wire::ChatSend>(&payload) else { continue };
                        let text = c.text.trim().to_string();
                        if text.is_empty() || text.len() > 4000 { continue }
                        let chat = {
                            let h = hub.lock().unwrap();
                            let name = h.members.get(&slot).map(|p| p.name.clone()).unwrap_or_default();
                            wire::Chat { slot, name, text, ts: now() }
                        };
                        let mut h = hub.lock().unwrap();
                        h.log.push(chat.clone());
                        if h.log.len() > 500 { h.log.remove(0); }
                        h.push_chat(&chat);
                    }
                    msg::RENAME => {
                        if let Ok(r) = wire::from_cbor::<wire::Rename>(&payload) {
                            let mut h = hub.lock().unwrap();
                            h.rename(slot, r.name);
                            h.push_state(&roster);
                        }
                    }
                    _ => {}
                }
            }
            outbound = out_rx.recv() => {
                let Some((ty, payload)) = outbound else { break };
                if write_msg(&mut send, ty, &payload).await.is_err() {
                    break;
                }
            }
        }
    }

    {
        let mut h = hub.lock().unwrap();
        h.members.remove(&slot);
        h.push_state(&roster);
    }
    conn.close(0u32.into(), b"bye");
    Ok(())
}

// ---------------------------------------------------------------- client side

pub enum ClientCmd {
    Chat(String),
    Rename(String),
}

pub enum ClientEvent {
    State(wire::RoomState),
    Chat(wire::Chat),
    Closed,
}

pub struct Client {
    pub cmd: mpsc::UnboundedSender<ClientCmd>,
    pub events: mpsc::UnboundedReceiver<ClientEvent>,
}

pub async fn join(
    ep: &Endpoint,
    addr: EndpointAddr,
    sid: [u8; 16],
    name: Option<String>,
) -> Result<Client> {
    let conn = ep.connect(addr, wire::ROOM_ALPN).await?;
    let (mut send, mut recv) = conn.open_bi().await?;

    let hello = wire::RoomHello {
        ver: wire::VERSION,
        sid,
        name,
    };
    write_msg(&mut send, msg::ROOM_HELLO, &wire::to_cbor(&hello)?).await?;

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let (ev_tx, ev_rx) = mpsc::unbounded_channel();

    let (in_tx, mut in_rx) = mpsc::unbounded_channel();
    let ev_tx_reader = ev_tx.clone();
    tokio::spawn(async move {
        while let Ok(Some(m)) = read_msg(&mut recv).await {
            if in_tx.send(m).is_err() {
                break;
            }
        }
        let _ = ev_tx_reader.send(ClientEvent::Closed);
    });
    let ev_tx2 = ev_tx.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                inbound = in_rx.recv() => {
                    let Some((ty, payload)) = inbound else { break };
                    match ty {
                        msg::ROOM_STATE => {
                            if let Ok(st) = wire::from_cbor::<wire::RoomState>(&payload) {
                                if ev_tx2.send(ClientEvent::State(st)).is_err() { break }
                            }
                        }
                        msg::CHAT => {
                            if let Ok(c) = wire::from_cbor::<wire::Chat>(&payload) {
                                if ev_tx2.send(ClientEvent::Chat(c)).is_err() { break }
                            }
                        }
                        msg::ERROR => {
                            if let Ok(e) = wire::from_cbor::<wire::ErrorMsg>(&payload) {
                                tracing::warn!("sala: {}", e.msg);
                            }
                            break;
                        }
                        msg::KICKED => break,
                        _ => {}
                    }
                }
                cmd = cmd_rx.recv() => {
                    let Some(cmd) = cmd else { break };
                    let (ty, body) = match cmd {
                        ClientCmd::Chat(text) => (
                            msg::CHAT_SEND,
                            wire::to_cbor(&wire::ChatSend { text }),
                        ),
                        ClientCmd::Rename(name) => (msg::RENAME, wire::to_cbor(&wire::Rename { name })),
                    };
                    let Ok(body) = body else { continue };
                    if write_msg(&mut send, ty, &body).await.is_err() { break }
                }
            }
        }
        conn.close(0u32.into(), b"done");
    });

    Ok(Client {
        cmd: cmd_tx,
        events: ev_rx,
    })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
