//! Receiver side: connect, handshake, request chunks, verify, write, resume.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use iroh::endpoint::{Endpoint, SendStream};
use tokio::sync::{oneshot, Mutex};
use tokio::task::JoinSet;

use crate::chunk;
use crate::fsio;
use crate::manifest::{map_range, Manifest};
use crate::progress::{Phase, Progress, TransferEvent};
use crate::state::TransferState;
use crate::ticket::Ticket;
use crate::wire::{self, msg, read_msg, write_msg};

/// Bytes written before we fsync the data files and persist the bitmap.
const FSYNC_BATCH: u64 = 64 * 1024 * 1024;
const FSYNC_INTERVAL: Duration = Duration::from_secs(2);

pub struct RecvOptions {
    pub out: PathBuf,
    pub window: usize,
    /// Skip relays and discovery; direct addresses only (tests, LAN).
    pub local: bool,
    /// Reuse an existing `.part` + bitmap instead of starting over.
    pub resume: bool,
    /// Re-hash the finished files and compare with the Merkle root.
    pub verify: bool,
    /// Test hook: stop after this many *new* chunks, leaving durable state.
    #[doc(hidden)]
    pub stop_after: Option<u64>,
    /// Room membership token, 0 for a plain ticket transfer.
    pub room_token: u32,
}

impl Default for RecvOptions {
    fn default() -> Self {
        Self {
            out: PathBuf::from("."),
            window: 8,
            local: false,
            resume: true,
            verify: false,
            stop_after: None,
            room_token: 0,
        }
    }
}

#[derive(Debug)]
pub struct RecvStats {
    pub out: PathBuf,
    pub bytes: u64,
    pub chunks: u64,
    pub files: usize,
    pub resumed_chunks: u64,
    pub elapsed: Duration,
}

struct Entry {
    final_path: PathBuf,
    part_path: PathBuf,
    size: u64,
}

struct Plan {
    entries: Vec<Entry>,
    state_dir: PathBuf,
    display: PathBuf,
}

type Waiters = Arc<std::sync::Mutex<HashMap<u64, oneshot::Sender<Vec<u8>>>>>;

/// Connects to the sender using the public defaults (relays + discovery).
pub async fn fetch(ticket: &Ticket, opts: RecvOptions, progress: Progress) -> Result<RecvStats> {
    let ep = if opts.local {
        crate::net::bind_local("127.0.0.1:0".parse().unwrap()).await?
    } else {
        crate::net::bind_default().await?
    };
    fetch_on(ep, ticket, opts, progress).await
}

pub async fn fetch_on(
    ep: Endpoint,
    ticket: &Ticket,
    opts: RecvOptions,
    progress: Progress,
) -> Result<RecvStats> {
    let res = fetch_inner(&ep, ticket, opts, progress).await;
    ep.close().await;
    res
}

async fn fetch_inner(
    ep: &Endpoint,
    ticket: &Ticket,
    opts: RecvOptions,
    progress: Progress,
) -> Result<RecvStats> {
    progress.phase(Phase::Connecting);
    let conn = ep
        .connect(ticket.ep.clone(), wire::ALPN)
        .await
        .context("could not connect to the sender")?;
    let (send, mut ctrl) = conn.open_bi().await?;
    let send = Arc::new(Mutex::new(send));

    // --- handshake ---
    let hello = wire::Hello {
        ver: wire::VERSION,
        sid: ticket.sid,
        mh: ticket.mh,
        have: Vec::new(),
        room_token: opts.room_token,
    };
    {
        let mut g = send.lock().await;
        write_msg(&mut *g, msg::HELLO, &wire::to_cbor(&hello)?).await?;
    }

    let (ty, payload) = read_msg(&mut ctrl)
        .await?
        .context("sender closed the connection during handshake")?;
    if ty == msg::ERROR {
        let e: wire::ErrorMsg = wire::from_cbor(&payload)?;
        bail!(
            "sender rejected the transfer: {} (code 0x{:02x})",
            e.msg,
            e.code
        );
    }
    if ty != msg::HELLO_OK {
        bail!("unexpected reply 0x{ty:02x}");
    }
    let ok: wire::HelloOk = wire::from_cbor(&payload)?;

    let mh = *blake3::hash(&ok.manifest).as_bytes();
    if mh != ticket.mh {
        bail!("manifest hash mismatch: the sender is not who the ticket says");
    }
    let man = Manifest::from_bytes(&ok.manifest)?;
    if man.root != ok.root || man.total_chunks != ok.total_chunks {
        bail!("manifest and header disagree");
    }

    // --- destination plan ---
    let plan = build_plan(&man, &opts)?;
    let entries = plan.entries;
    let state_dir = plan.state_dir;
    let n = man.total_chunks;
    let cs = man.chunk_size as u64;
    let total = man.total_size;
    let starts = man.file_starts();

    // --- resume or start clean ---
    let state = if opts.resume && parts_intact(&entries) {
        TransferState::open(&state_dir, &ticket.mh, n)?
    } else {
        None
    };
    if state.is_none() {
        for e in &entries {
            let _ = fs::remove_file(&e.part_path);
        }
        let _ = fs::remove_dir_all(&state_dir);
    }
    let resumed_chunks = state.as_ref().map(|s| s.bitmap.count()).unwrap_or(0);
    if resumed_chunks > 0 {
        tracing::info!(resumed_chunks, total = n, "resuming transfer");
    }

    let mut files: Vec<Arc<File>> = Vec::with_capacity(entries.len());
    for e in &entries {
        if let Some(p) = e.final_path.parent() {
            if !p.as_os_str().is_empty() {
                fs::create_dir_all(p)?;
            }
        }
        let f = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&e.part_path)
            .with_context(|| format!("create {}", e.part_path.display()))?;
        let cur = f.metadata()?.len();
        if cur < e.size {
            f.set_len(e.size)?;
        }
        files.push(Arc::new(f));
    }

    let mut state = match state {
        Some(s) => s,
        None => TransferState::create(
            &state_dir,
            &entries[0].final_path,
            &ticket.mh,
            n,
            man.chunk_size,
            total,
        )?,
    };

    // Tell the sender we are resuming (informational; resume is receiver-driven).
    if resumed_chunks > 0 {
        let mut g = send.lock().await;
        let have = wire::Have {
            have: state.bitmap.to_vec(),
        };
        write_msg(&mut *g, msg::HAVE, &wire::to_cbor(&have)?).await?;
    }

    // --- data reader task ---
    let root = man.root;
    let waiters: Waiters = Arc::new(std::sync::Mutex::new(HashMap::new()));
    let reader_conn = conn.clone();
    let reader_waiters = waiters.clone();
    let reader = tokio::spawn(async move {
        loop {
            let mut r = match reader_conn.accept_uni().await {
                Ok(r) => r,
                Err(_) => break,
            };
            let mut hdr = [0u8; wire::DATA_HEADER_LEN];
            if r.read_exact(&mut hdr).await.is_err() {
                continue;
            }
            let _req_id = u32::from_le_bytes(hdr[0..4].try_into().unwrap());
            let idx = u64::from_le_bytes(hdr[4..12].try_into().unwrap());
            let bits = u32::from_le_bytes(hdr[12..16].try_into().unwrap());
            let plen = u16::from_le_bytes(hdr[16..18].try_into().unwrap()) as usize;
            let mut proof = vec![[0u8; 32]; plen];
            let mut ok = true;
            for p in proof.iter_mut() {
                if r.read_exact(p).await.is_err() {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            let len = chunk::chunk_len(total, cs, idx);
            let mut data = vec![0u8; len];
            if r.read_exact(&mut data).await.is_err() {
                continue;
            }
            if !chunk::verify(&root, n, idx, &data, bits, &proof) {
                tracing::error!("invalid Merkle proof for chunk {idx}; aborting");
                reader_conn.close(2u32.into(), b"bad proof");
                break;
            }
            let tx = reader_waiters.lock().unwrap().remove(&idx);
            if let Some(tx) = tx {
                let _ = tx.send(data);
            }
        }
    });

    // --- fetch loop ---
    let deadline = Duration::from_secs(20);
    let mut set: JoinSet<Result<(u64, Vec<u8>)>> = JoinSet::new();
    let mut next = 0u64;
    let mut fetched = 0u64;
    let mut have = resumed_chunks;
    let mut done_bytes = resumed_bytes(&state, &man, cs);
    let mut dirty = 0u64;
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut last_bytes = done_bytes;
    let mut last_flush = Instant::now();

    progress.phase(Phase::Transfer);

    loop {
        while set.len() < opts.window && next < n {
            while next < n && state.bitmap.get(next) {
                next += 1;
            }
            if next >= n {
                break;
            }
            let idx = next;
            next += 1;
            set.spawn(get_chunk(idx, send.clone(), waiters.clone(), deadline));
        }
        let Some(res) = set.join_next().await else {
            break;
        };
        let (idx, data) = res??;

        let g = idx * cs;
        for (fi, off, po, pl) in map_range(&man.files, &starts, g, data.len() as u64) {
            fsio::pwrite_all(&files[fi], &data[po..po + pl], off)?;
        }

        state.bitmap.set(idx);
        fetched += 1;
        have += 1;
        dirty += data.len() as u64;
        done_bytes += data.len() as u64;

        if dirty >= FSYNC_BATCH || last_flush.elapsed() >= FSYNC_INTERVAL {
            flush(&files, &state)?;
            dirty = 0;
            last_flush = Instant::now();
        }

        if let Some(limit) = opts.stop_after {
            if fetched >= limit {
                flush(&files, &state)?;
                bail!("stopped after {limit} chunks (test hook)");
            }
        }

        if last_emit.elapsed() >= Duration::from_millis(250) {
            let el = last_emit.elapsed().as_secs_f64().max(0.001);
            let bps = ((done_bytes - last_bytes) as f64 / el) as u64;
            let eta = total.saturating_sub(done_bytes).checked_div(bps);
            progress.emit(TransferEvent::Progress {
                phase: Phase::Transfer,
                done_bytes,
                total_bytes: total,
                bps,
                eta_secs: eta,
            });
            last_emit = Instant::now();
            last_bytes = done_bytes;
        }

        if have == n {
            break;
        }
    }

    if have != n {
        flush(&files, &state)?;
        bail!("transfer incomplete: {have}/{n} chunks (state kept, run again to resume)");
    }

    reader.abort();
    for f in &files {
        f.sync_all()?;
    }
    state.save()?;

    progress.phase(Phase::Finalizing);
    {
        let mut g = send.lock().await;
        let done = wire::Done { n_have: have };
        let _ = write_msg(&mut *g, msg::DONE, &wire::to_cbor(&done)?).await;
        let _ = g.finish();
    }
    let _ = tokio::time::timeout(Duration::from_secs(5), conn.closed()).await;

    for e in &entries {
        fs::rename(&e.part_path, &e.final_path)
            .with_context(|| format!("rename into {}", e.final_path.display()))?;
    }
    state.remove_dir();

    if opts.verify {
        progress.phase(Phase::Verifying);
        let sources: Vec<(PathBuf, u64)> = entries
            .iter()
            .map(|e| (e.final_path.clone(), e.size))
            .collect();
        if !chunk::verify_files(&sources, man.chunk_size, &root)? {
            bail!("verification FAILED: the files do not match the manifest root");
        }
    }

    let elapsed = started.elapsed();
    let avg_bps = if elapsed.as_secs_f64() > 0.0 {
        (done_bytes as f64 / elapsed.as_secs_f64()) as u64
    } else {
        0
    };
    progress.emit(TransferEvent::Done {
        elapsed_secs: elapsed.as_secs_f64(),
        avg_bps,
    });

    Ok(RecvStats {
        out: plan.display,
        bytes: done_bytes,
        chunks: have,
        files: entries.len(),
        resumed_chunks,
        elapsed,
    })
}

fn flush(files: &[Arc<File>], state: &TransferState) -> Result<()> {
    for f in files {
        f.sync_data()?;
    }
    state.save()
}

fn resumed_bytes(state: &TransferState, man: &Manifest, cs: u64) -> u64 {
    let mut bytes = 0u64;
    for i in 0..man.total_chunks {
        if state.bitmap.get(i) {
            bytes += chunk::chunk_len(man.total_size, cs, i) as u64;
        }
    }
    bytes
}

async fn get_chunk(
    idx: u64,
    send: Arc<Mutex<SendStream>>,
    waiters: Waiters,
    deadline: Duration,
) -> Result<(u64, Vec<u8>)> {
    const MAX_ATTEMPTS: u32 = 6;
    let mut delay = Duration::from_millis(300);

    for attempt in 0..MAX_ATTEMPTS {
        let (tx, rx) = oneshot::channel();
        waiters.lock().unwrap().insert(idx, tx);

        let req_id: u32 = rand::random();
        {
            let mut g = send.lock().await;
            write_msg(
                &mut *g,
                msg::REQ,
                &wire::to_cbor(&wire::Req { req_id, idx })?,
            )
            .await?;
        }

        match tokio::time::timeout(deadline, rx).await {
            Ok(Ok(data)) => return Ok((idx, data)),
            _ => {
                waiters.lock().unwrap().remove(&idx);
                if attempt + 1 == MAX_ATTEMPTS {
                    break;
                }
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(10));
            }
        }
    }
    bail!("chunk {idx} failed after {MAX_ATTEMPTS} attempts")
}

fn parts_intact(entries: &[Entry]) -> bool {
    entries.iter().all(|e| {
        fs::metadata(&e.part_path)
            .map(|m| m.len() >= e.size)
            .unwrap_or(false)
    })
}

fn build_plan(man: &Manifest, opts: &RecvOptions) -> Result<Plan> {
    if man.files.len() == 1 {
        let rel = sanitize_rel(&man.files[0].path)?;
        let dest = if opts.out.is_dir() {
            opts.out.join(&rel)
        } else {
            opts.out.clone()
        };
        let entry = Entry {
            part_path: TransferState::part_path(&dest),
            final_path: dest.clone(),
            size: man.files[0].size,
        };
        return Ok(Plan {
            entries: vec![entry],
            state_dir: TransferState::dir_for(&dest),
            display: dest,
        });
    }

    if opts.out.exists() && !opts.out.is_dir() {
        bail!("--out must be a directory when the transfer has several files");
    }
    let mut entries = Vec::with_capacity(man.files.len());
    for f in &man.files {
        let rel = sanitize_rel(&f.path)?;
        let dest = opts.out.join(&rel);
        entries.push(Entry {
            part_path: TransferState::part_path(&dest),
            final_path: dest,
            size: f.size,
        });
    }
    Ok(Plan {
        entries,
        state_dir: opts.out.join(".myshared"),
        display: opts.out.clone(),
    })
}

/// Splits a relative manifest path into validated components.
pub fn sanitize_rel(path: &str) -> Result<PathBuf> {
    if path.is_empty() || path.len() > 3800 {
        bail!("invalid path in manifest");
    }
    let mut out = PathBuf::new();
    for comp in path.split('/') {
        out.push(sanitize_component(comp)?);
    }
    if out.components().next().is_none() {
        bail!("empty path in manifest");
    }
    Ok(out)
}

/// Rejects anything that could escape the destination directory.
pub fn sanitize_component(name: &str) -> Result<String> {
    let p = Path::new(name);
    if p.is_absolute() {
        bail!("absolute path in manifest");
    }
    let mut comps = p.components();
    let Some(Component::Normal(c)) = comps.next() else {
        bail!("invalid path component: {name:?}");
    };
    if comps.next().is_some() {
        bail!("path separators inside a component");
    }
    let c = c.to_string_lossy().to_string();
    if c.contains('\0') || c.chars().any(|ch| ch.is_control()) {
        bail!("control characters in filename");
    }
    if c.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']) {
        bail!("illegal characters in filename: {c}");
    }
    if c == "." || c == ".." || c.is_empty() {
        bail!("invalid filename");
    }
    let stem = c.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        bail!("reserved filename: {c}");
    }
    if c.len() > 255 {
        bail!("filename too long");
    }
    Ok(c)
}
