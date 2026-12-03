//! Shared helpers for the core integration tests (`docs/TESTING.md` §3).
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use myshared_core::room::{create_room, join_room, NetworkMode, Room, RoomConfig, RoomEvent};

pub type Events = tokio::sync::mpsc::UnboundedReceiver<RoomEvent>;

pub fn cfg(dir: &Path, nick: &str) -> RoomConfig {
    RoomConfig {
        nickname: nick.to_string(),
        download_dir: dir.join(nick).join("downloads"),
        cache_dir: dir.join(nick).join("cache"),
        network: NetworkMode::Local {
            bind: "127.0.0.1:0".parse().expect("addr"),
        },
    }
}

pub async fn host(dir: &Path, nick: &str) -> (Room, Events) {
    create_room(cfg(dir, nick)).await.expect("create_room")
}

pub async fn guest(dir: &Path, nick: &str, ticket: &str) -> (Room, Events) {
    join_room(ticket, cfg(dir, nick)).await.expect("join_room")
}

/// Joins a room that must fail, returning the error.
pub async fn join_err(ticket: &str, cfg: RoomConfig) -> myshared_core::CoreError {
    match join_room(ticket, cfg).await {
        Ok(_) => panic!("join_room should have failed"),
        Err(e) => e,
    }
}

/// Waits up to 10 s for an event matching `f`, recording everything else.
pub async fn expect<F>(rx: &mut Events, what: &str, f: F) -> RoomEvent
where
    F: Fn(&RoomEvent) -> bool,
{
    let mut seen: Vec<RoomEvent> = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        match tokio::time::timeout_at(deadline, rx.recv()).await {
            Ok(Some(ev)) => {
                if f(&ev) {
                    return ev;
                }
                seen.push(ev);
            }
            Ok(None) => panic!("event stream ended while waiting for {what}; seen: {seen:?}"),
            Err(_) => panic!("timeout waiting for {what}; seen: {seen:?}"),
        }
    }
}

/// Deterministic pseudo-random content (LCG), so tests are reproducible.
pub fn random_bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut s = seed | 1;
    let mut v = Vec::with_capacity(len);
    for _ in 0..len {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        v.push((s >> 33) as u8);
    }
    v
}

pub fn write_random_file(dir: &Path, name: &str, len: usize) -> PathBuf {
    std::fs::create_dir_all(dir).expect("create dir");
    let path = dir.join(name);
    let seed = len as u64 * 2_654_435_761 + name.len() as u64;
    std::fs::write(&path, random_bytes(len, seed)).expect("write file");
    path
}

/// BLAKE3 of the file contents.
pub fn sha(path: &Path) -> [u8; 32] {
    let data = std::fs::read(path).expect("read file");
    *blake3::hash(&data).as_bytes()
}

/// BLAKE3 of the file contents, or `None` if it cannot be read.
pub fn sha_opt(path: &Path) -> Option<[u8; 32]> {
    std::fs::read(path)
        .ok()
        .map(|d| *blake3::hash(&d).as_bytes())
}
