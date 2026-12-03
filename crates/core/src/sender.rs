//! Sender side: index files, publish a ticket, serve chunks and the room.

use std::fs::File;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use iroh::endpoint::{Connection, Endpoint};
use iroh::EndpointAddr;
use tokio::sync::Semaphore;

use crate::chunk::{self, Hash};
use crate::fsio;
use crate::index::Index;
use crate::manifest::{map_range, FileEntry, Manifest, SenderInfo};
use crate::progress::{Phase, Progress};
use crate::room::{self, Hub, Roster};
use crate::ticket::Ticket;
use crate::wire::{self, msg, read_msg, write_msg};

const MAX_CONNECTIONS: usize = 32;
const MAX_CHUNKS_IN_FLIGHT: usize = 32;

pub struct SendOptions {
    pub chunk_size: u32,
    pub bind: Option<SocketAddr>,
    pub state_dir: PathBuf,
    /// Enforce room membership for downloads.
    pub room: bool,
}

pub struct Session {
    pub sid: RwLock<[u8; 16]>,
    pub manifest: Vec<u8>,
    pub mh: Hash,
    pub root: Hash,
    pub total_size: u64,
    pub chunk_size: u32,
    pub n_chunks: u64,
    pub room: bool,
    pub hub: Arc<Mutex<Hub>>,
    pub roster: Arc<Roster>,
    index: Arc<Index>,
    paths: Vec<PathBuf>,
    started: Vec<u64>,
    files: Vec<FileEntry>,
    served: AtomicU64,
}

impl Session {
    pub fn served_bytes(&self) -> u64 {
        self.served.load(Ordering::Relaxed)
    }
}

pub struct Sender {
    pub endpoint: Endpoint,
    pub ticket: Ticket,
    addr: EndpointAddr,
    ticket_string: RwLock<String>,
    session: Arc<Session>,
}

impl Sender {
    pub async fn start(path: &Path, opts: SendOptions, progress: Progress) -> Result<Self> {
        std::fs::create_dir_all(&opts.state_dir)
            .with_context(|| format!("create state dir {}", opts.state_dir.display()))?;

        progress.phase(Phase::Indexing);
        let cs = opts.chunk_size as u64;
        let meta = std::fs::metadata(path).with_context(|| format!("stat {}", path.display()))?;

        let mut collected: Vec<(PathBuf, String)> = Vec::new();
        if meta.is_dir() {
            walk(path, path, &mut collected)?;
            if collected.is_empty() {
                bail!("directory is empty: {}", path.display());
            }
        } else if meta.is_file() {
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            collected.push((path.to_path_buf(), name));
        } else {
            bail!("not a file or directory: {}", path.display());
        }

        let mut sources: Vec<(PathBuf, u64)> = Vec::with_capacity(collected.len());
        let mut files: Vec<FileEntry> = Vec::with_capacity(collected.len());
        let mut cum = 0u64;
        for (abs, rel) in &collected {
            let size = std::fs::metadata(abs)
                .with_context(|| format!("stat {}", abs.display()))?
                .len();
            files.push(FileEntry {
                path: rel.clone(),
                size,
                start_chunk: cum / cs,
            });
            sources.push((abs.clone(), size));
            cum += size;
        }
        if cum > chunk::MAX_TOTAL_SIZE {
            bail!("transfer exceeds the 2 TiB limit");
        }

        let msi = opts.state_dir.join("index.msi");
        let root = chunk::build_msi_multi(&sources, opts.chunk_size, &msi)?;
        let index = Arc::new(Index::open(&msi)?);
        let n = index.n_chunks();
        tracing::info!(files = files.len(), size = cum, chunks = n, "index built");

        let manifest = Manifest {
            v: 1,
            created_at: now(),
            chunk_size: opts.chunk_size,
            total_size: cum,
            total_chunks: n,
            root,
            files,
            sender: SenderInfo {
                name: user(),
                os: std::env::consts::OS.to_string(),
            },
        };
        manifest.validate()?;
        let manifest_bytes = manifest.to_bytes()?;
        let mh = *blake3::hash(&manifest_bytes).as_bytes();

        progress.phase(Phase::Waiting);
        let endpoint = match opts.bind {
            Some(a) => crate::net::bind_local(a).await?,
            None => crate::net::bind_default().await?,
        };
        let addr = crate::net::address_of(&endpoint, opts.bind);
        let sid: [u8; 16] = rand::random();
        let ticket = Ticket::new(addr.clone(), sid, mh);
        let ticket_string = ticket.encode()?;

        let started = manifest.file_starts();
        let roster = Arc::new(Roster {
            files: manifest.files.iter().map(|f| f.path.clone()).collect(),
            total_bytes: cum,
        });
        let session = Arc::new(Session {
            sid: RwLock::new(sid),
            manifest: manifest_bytes,
            mh,
            root,
            total_size: cum,
            chunk_size: opts.chunk_size,
            n_chunks: n,
            room: opts.room,
            hub: Arc::new(Mutex::new(Hub::default())),
            roster,
            index,
            paths: sources.iter().map(|(p, _)| p.clone()).collect(),
            started,
            files: manifest.files.clone(),
            served: AtomicU64::new(0),
        });

        Ok(Self {
            endpoint,
            ticket,
            addr,
            ticket_string: RwLock::new(ticket_string),
            session,
        })
    }

    pub fn ticket_string(&self) -> String {
        self.ticket_string.read().unwrap().clone()
    }

    pub fn served_bytes(&self) -> u64 {
        self.session.served_bytes()
    }

    pub fn members(&self) -> Vec<wire::Member> {
        self.session.hub.lock().unwrap().snapshot()
    }

    pub fn set_allowed(&self, slot: u32, allowed: bool) {
        let mut h = self.session.hub.lock().unwrap();
        h.set_allowed(slot, allowed);
        h.push_state(&self.session.roster);
    }

    pub fn say(&self, name: &str, text: String) {
        self.session.hub.lock().unwrap().say(name, text);
    }

    pub fn chat_log(&self) -> Vec<wire::Chat> {
        self.session.hub.lock().unwrap().log.clone()
    }

    pub fn rename_member(&self, slot: u32, name: String) {
        let mut h = self.session.hub.lock().unwrap();
        h.rename(slot, name);
        h.push_state(&self.session.roster);
    }

    /// Invalidates every ticket handed out so far and disconnects everyone.
    pub fn rotate(&self) -> Result<String> {
        let new_sid: [u8; 16] = rand::random();
        *self.session.sid.write().unwrap() = new_sid;
        let t = Ticket::new(self.addr.clone(), new_sid, self.session.mh);
        let s = t.encode()?;
        *self.ticket_string.write().unwrap() = s.clone();

        let mut h = self.session.hub.lock().unwrap();
        h.kick_all();
        h.members.clear();
        Ok(s)
    }

    pub async fn run(&self) -> Result<()> {
        let res = self.accept_loop().await;
        self.endpoint.close().await;
        res
    }

    async fn accept_loop(&self) -> Result<()> {
        let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        loop {
            let permit = slots.clone().acquire_owned().await?;
            let Some(incoming) = self.endpoint.accept().await else {
                break;
            };
            let conn = match incoming.await {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!("handshake failed: {e}");
                    continue;
                }
            };

            let session = self.session.clone();
            tokio::spawn(async move {
                let _permit = permit;
                if let Err(e) = handle(conn, session).await {
                    tracing::warn!("connection error: {e:#}");
                }
            });
        }
        Ok(())
    }
}

async fn handle(conn: Connection, session: Arc<Session>) -> Result<()> {
    let (mut send, mut recv) = conn.accept_bi().await?;

    let Some((ty, payload)) = read_msg(&mut recv).await? else {
        return Ok(());
    };

    // Rooms and transfers share the endpoint; the first frame tells them apart.
    if ty == msg::ROOM_HELLO {
        let sid = *session.sid.read().unwrap();
        return room::serve_stream(
            conn,
            send,
            recv,
            payload,
            session.hub.clone(),
            session.roster.clone(),
            sid,
        )
        .await;
    }

    if ty != msg::HELLO {
        send_error(&mut send, wire::code::BAD_VERSION, "expected HELLO").await;
        return Ok(());
    }
    let hello: wire::Hello = wire::from_cbor(&payload).context("decode HELLO")?;

    if hello.ver != wire::VERSION {
        send_error(
            &mut send,
            wire::code::BAD_VERSION,
            "unsupported protocol version",
        )
        .await;
        return Ok(());
    }
    let sid = *session.sid.read().unwrap();
    if hello.sid != sid {
        send_error(
            &mut send,
            wire::code::UNKNOWN_SESSION,
            "unknown or expired ticket",
        )
        .await;
        return Ok(());
    }
    if hello.mh != session.mh {
        send_error(
            &mut send,
            wire::code::MANIFEST_MISMATCH,
            "manifest mismatch",
        )
        .await;
        return Ok(());
    }

    let slot = if session.room {
        if hello.room_token == 0 || !session.hub.lock().unwrap().allowed(hello.room_token) {
            send_error(
                &mut send,
                wire::code::FORBIDDEN,
                "no tienes permiso de descarga",
            )
            .await;
            return Ok(());
        }
        Some(hello.room_token)
    } else {
        None
    };

    if !hello.have.is_empty() {
        let have: u64 = hello.have.iter().map(|b| b.count_ones() as u64).sum();
        tracing::info!(have, total = session.n_chunks, "peer resuming");
    }

    let ok = wire::HelloOk {
        manifest: session.manifest.clone(),
        root: session.root,
        total_chunks: session.n_chunks,
        chunk_size: session.chunk_size,
    };
    write_msg(&mut send, msg::HELLO_OK, &wire::to_cbor(&ok)?).await?;
    tracing::info!("peer accepted transfer");

    let sem = Arc::new(Semaphore::new(MAX_CHUNKS_IN_FLIGHT));
    let mut tasks = Vec::new();
    loop {
        let Some((ty, payload)) = read_msg(&mut recv).await? else {
            break;
        };
        match ty {
            msg::REQ => {
                let req: wire::Req = match wire::from_cbor(&payload) {
                    Ok(r) => r,
                    Err(_) => continue,
                };
                if req.idx >= session.n_chunks {
                    send_error(
                        &mut send,
                        wire::code::INDEX_OUT_OF_RANGE,
                        "chunk out of range",
                    )
                    .await;
                    continue;
                }
                let permit = sem.clone().acquire_owned().await?;
                let conn = conn.clone();
                let session = session.clone();
                tasks.push(tokio::spawn(async move {
                    let _permit = permit;
                    if let Err(e) = serve_chunk(conn, session, slot, req.req_id, req.idx).await {
                        tracing::debug!("chunk {} failed: {e}", req.idx);
                    }
                }));
            }
            msg::DONE => break,
            msg::HAVE => {
                if let Ok(h) = wire::from_cbor::<wire::Have>(&payload) {
                    let have: u64 = h.have.iter().map(|b| b.count_ones() as u64).sum();
                    tracing::info!(have, total = session.n_chunks, "peer resuming");
                }
            }
            msg::CANCEL => {}
            msg::BYE => break,
            _ => {}
        }
    }

    for t in tasks {
        let _ = t.await;
    }
    conn.close(0u32.into(), b"done");
    Ok(())
}

async fn serve_chunk(
    conn: Connection,
    s: Arc<Session>,
    slot: Option<u32>,
    req_id: u32,
    idx: u64,
) -> Result<()> {
    if let Some(slot) = slot {
        if !s.hub.lock().unwrap().allowed(slot) {
            return Ok(());
        }
    }
    let (bits, proof) = s.index.proof(idx);
    let cs = s.chunk_size as u64;
    let len = chunk::chunk_len(s.total_size, cs, idx) as u64;
    let gstart = idx * cs;

    let session = s.clone();
    let data = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
        let mut buf = vec![0u8; len as usize];
        for (fi, off, po, pl) in map_range(&session.files, &session.started, gstart, len) {
            let f = File::open(&session.paths[fi])
                .with_context(|| format!("open {}", session.paths[fi].display()))?;
            fsio::pread_exact(&f, &mut buf[po..po + pl], off)?;
        }
        Ok(buf)
    })
    .await??;

    let mut hdr = Vec::with_capacity(wire::DATA_HEADER_LEN + proof.len() * 32);
    hdr.extend_from_slice(&req_id.to_le_bytes());
    hdr.extend_from_slice(&idx.to_le_bytes());
    hdr.extend_from_slice(&bits.to_le_bytes());
    hdr.extend_from_slice(&(proof.len() as u16).to_le_bytes());
    for p in &proof {
        hdr.extend_from_slice(p);
    }

    let mut snd = conn.open_uni().await?;
    snd.write_all(&hdr).await?;
    snd.write_all(&data).await?;
    snd.finish()?;
    s.served.fetch_add(data.len() as u64, Ordering::Relaxed);
    Ok(())
}

async fn send_error<W: tokio::io::AsyncWrite + Unpin>(w: &mut W, code: u16, m: &str) {
    let p = wire::ErrorMsg {
        code,
        msg: m.to_string(),
    };
    if let Ok(b) = wire::to_cbor(&p) {
        let _ = write_msg(w, msg::ERROR, &b).await;
    }
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, String)>) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        let md = std::fs::symlink_metadata(&p)?;
        if md.is_dir() {
            walk(&p, base, out)?;
        } else if md.is_file() {
            let rel = p
                .strip_prefix(base)
                .with_context(|| format!("{} is not under {}", p.display(), base.display()))?;
            let rel = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");
            out.push((p, rel));
        }
    }
    Ok(())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn user() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "anon".into())
}
