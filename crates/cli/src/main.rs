//! myshared-cli: headless host/join client (`docs/ARCHITECTURE.md` §4).
//!
//! Times are printed in UTC (HH:MM) to avoid a timezone dependency.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use myshared_core::limits::CHUNK_SIZE;
use myshared_core::room::{
    create_room, join_room, CloseReason, NetworkMode, Room, RoomConfig, RoomEvent,
};
use myshared_core::ErrorCode;
use tokio::io::{AsyncBufReadExt, BufReader};

#[derive(Parser)]
#[command(
    name = "myshared-cli",
    version,
    about = "Headless myshared client (times are UTC HH:MM)"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a room and print the invite code.
    Host {
        #[arg(long)]
        nick: String,
        /// Local-only endpoint, e.g. 127.0.0.1:47001 (no relays, no discovery).
        #[arg(long)]
        local: Option<SocketAddr>,
        /// Where downloads are saved (default: <Downloads>/myshared).
        #[arg(long)]
        downloads: Option<PathBuf>,
    },
    /// Join a room with an invite code.
    Join {
        ticket: String,
        #[arg(long)]
        nick: String,
        /// Local-only endpoint on 127.0.0.1:0 (no relays, no discovery).
        #[arg(long)]
        local: bool,
        /// Where downloads are saved (default: <Downloads>/myshared).
        #[arg(long)]
        downloads: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    // Exit explicitly: a blocking stdin read may still be pending, and the
    // runtime would wait for it during shutdown.
    match run().await {
        Ok(()) => std::process::exit(0),
        Err(err) => {
            eprintln!("error: {err:#}");
            std::process::exit(1);
        }
    }
}

fn downloads_dir(flag: Option<PathBuf>) -> PathBuf {
    flag.or_else(|| dirs::download_dir().map(|d| d.join("myshared")))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn cache_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(|| PathBuf::from("."))
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    let (room, mut events, cfg) = match cli.cmd {
        Cmd::Host {
            nick,
            local,
            downloads,
        } => {
            let network = match local {
                Some(bind) => NetworkMode::Local { bind },
                None => NetworkMode::Public,
            };
            let cfg = RoomConfig {
                nickname: nick,
                download_dir: downloads_dir(downloads),
                cache_dir: cache_dir(),
                network,
            };
            let (room, events) = create_room(cfg.clone()).await?;
            (room, events, cfg)
        }
        Cmd::Join {
            ticket,
            nick,
            local,
            downloads,
        } => {
            let network = if local {
                NetworkMode::Local {
                    bind: "127.0.0.1:0".parse().context("local addr")?,
                }
            } else {
                NetworkMode::Public
            };
            let cfg = RoomConfig {
                nickname: nick,
                download_dir: downloads_dir(downloads),
                cache_dir: cache_dir(),
                network,
            };
            let (room, events) = join_room(&ticket, cfg.clone()).await?;
            (room, events, cfg)
        }
    };

    eprintln!(
        "myshared-cli: {} as {}. Downloads: {}. Type /help for commands.",
        if room.is_host() { "hosting" } else { "joined" },
        cfg.nickname,
        cfg.download_dir.display()
    );

    let mut repl = Repl::new(room.clone());
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => {
                    if repl.command(&line).await? {
                        break;
                    }
                }
                _ => break,
            },
            event = events.recv() => match event {
                Some(event) => {
                    if !repl.print(&event) {
                        break;
                    }
                }
                None => break,
            },
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    room.leave().await;
    Ok(())
}

struct Repl {
    room: Room,
    counter: u64,
    members: HashMap<u32, String>,
    files: HashMap<u64, String>,
}

impl Repl {
    fn new(room: Room) -> Self {
        Self {
            room,
            counter: 0,
            members: HashMap::new(),
            files: HashMap::new(),
        }
    }

    fn next_id(&mut self) -> String {
        self.counter += 1;
        format!("cli-{}", self.counter)
    }

    /// Returns `true` when the user wants to leave.
    async fn command(&mut self, line: &str) -> Result<bool> {
        let line = line.trim();
        if line.is_empty() {
            return Ok(false);
        }
        if !line.starts_with('/') {
            let id = self.next_id();
            if let Err(err) = self.room.send_text(id, line.to_string()).await {
                println!("* cannot send: {}", describe(err.code()));
            }
            return Ok(false);
        }
        let (cmd, rest) = match line.split_once(char::is_whitespace) {
            Some((c, r)) => (c, r.trim()),
            None => (line, ""),
        };
        match cmd {
            "/help" => {
                println!(
                    "commands: /share <path>  /get <file_id>  /cancel <download_id>  /nick <name>  /members  /invite  /quit"
                );
            }
            "/share" => {
                if rest.is_empty() {
                    println!("* usage: /share <path>");
                    return Ok(false);
                }
                let id = self.next_id();
                if let Err(err) = self.room.share_file(id, PathBuf::from(rest)).await {
                    println!("* cannot share: {}", describe(err.code()));
                }
            }
            "/get" => match rest.parse::<u64>() {
                Ok(file_id) => {
                    if let Err(err) = self.room.download(file_id).await {
                        println!("* cannot download: {}", describe(err.code()));
                    }
                }
                Err(_) => println!("* usage: /get <file_id>"),
            },
            "/cancel" => match rest.parse::<u64>() {
                Ok(download_id) => {
                    if let Err(err) = self.room.cancel_download(download_id).await {
                        println!("* cannot cancel: {}", describe(err.code()));
                    }
                }
                Err(_) => println!("* usage: /cancel <download_id>"),
            },
            "/nick" => {
                if let Err(err) = self.room.set_nickname(rest.to_string()).await {
                    println!("* cannot change nickname: {}", describe(err.code()));
                }
            }
            "/members" => {
                let mut list: Vec<(u32, &String)> =
                    self.members.iter().map(|(k, v)| (*k, v)).collect();
                list.sort_unstable();
                for (id, nick) in list {
                    let tag = if id == self.room.me() { " (you)" } else { "" };
                    println!("  #{id} {nick}{tag}");
                }
            }
            "/invite" => println!("{}", self.room.ticket()),
            "/quit" => return Ok(true),
            other => println!("* unknown command {other} (try /help)"),
        }
        Ok(false)
    }

    /// Prints one event; returns `false` when the room is over.
    fn print(&mut self, event: &RoomEvent) -> bool {
        match event {
            RoomEvent::Welcome {
                you,
                members,
                history,
                ..
            } => {
                self.members = members.iter().map(|m| (m.id, m.nickname.clone())).collect();
                let me = self.members.get(you).cloned().unwrap_or_default();
                println!(
                    "{} * connected as {me} (#{you}), {} member(s), {} message(s) of history",
                    now_hhmm(),
                    members.len(),
                    history.len()
                );
            }
            RoomEvent::Message(msg) => match &msg.body {
                myshared_core::MessageBody::Text { text } => {
                    println!("[{}] {}: {text}", hhmm(msg.ts), msg.from_nickname);
                }
                myshared_core::MessageBody::File { file_id, meta } => {
                    self.files.insert(*file_id, meta.name.clone());
                    println!(
                        "[{}] {} shared file #{file_id} \"{}\" ({})",
                        hhmm(msg.ts),
                        msg.from_nickname,
                        meta.name,
                        human_size(meta.size)
                    );
                    if meta.chunk_size != CHUNK_SIZE {
                        println!("* warning: unsupported chunk size");
                    }
                }
            },
            RoomEvent::MemberJoined(m) => {
                self.members.insert(m.id, m.nickname.clone());
                println!("{} * {} joined", now_hhmm(), m.nickname);
            }
            RoomEvent::MemberLeft { member_id } => {
                let nick = self
                    .members
                    .remove(member_id)
                    .unwrap_or_else(|| format!("#{member_id}"));
                println!("{} * {nick} left", now_hhmm());
            }
            RoomEvent::MemberUpdated {
                member,
                old_nickname,
            } => {
                self.members.insert(member.id, member.nickname.clone());
                println!("{} * {old_nickname} is now {}", now_hhmm(), member.nickname);
            }
            RoomEvent::FileGone { file_id } => {
                let name = self.files.remove(file_id).unwrap_or_default();
                println!(
                    "{} * file #{file_id} \"{name}\" is no longer available",
                    now_hhmm()
                );
            }
            RoomEvent::ActionFailed { code, .. } => {
                println!("{} * error: {}", now_hhmm(), describe(*code));
            }
            RoomEvent::ShareProgress {
                hashed_bytes,
                total_bytes,
                ..
            } => {
                let pct = percent(*hashed_bytes, *total_bytes);
                println!("sharing: {pct}%");
            }
            RoomEvent::ShareFailed { code, .. } => {
                println!("* sharing failed: {}", describe(*code));
            }
            RoomEvent::DownloadStarted {
                download_id, path, ..
            } => println!("download #{download_id} started: {}", path.display()),
            RoomEvent::DownloadProgress {
                download_id,
                done_bytes,
                total_bytes,
                bytes_per_sec,
                ..
            } => println!(
                "download #{download_id}: {}% {}",
                percent(*done_bytes, *total_bytes),
                human_speed(*bytes_per_sec)
            ),
            RoomEvent::DownloadFinished {
                download_id, path, ..
            } => println!("download #{download_id} done: {}", path.display()),
            RoomEvent::DownloadFailed {
                download_id, code, ..
            } => println!("download #{download_id} failed: {}", describe(*code)),
            RoomEvent::DownloadCancelled { download_id, .. } => {
                println!("download #{download_id} cancelled")
            }
            RoomEvent::Closed { reason } => {
                println!("{} * room closed ({})", now_hhmm(), close_reason(reason));
                return false;
            }
        }
        true
    }
}

fn percent(done: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    done.saturating_mul(100) / total
}

fn human_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KIB {
        format!("{bytes} B")
    } else if b < KIB * KIB {
        format!("{:.1} KiB", b / KIB)
    } else if b < KIB * KIB * KIB {
        format!("{:.1} MiB", b / (KIB * KIB))
    } else {
        format!("{:.1} GiB", b / (KIB * KIB * KIB))
    }
}

fn human_speed(bytes_per_sec: u64) -> String {
    format!("{}/s", human_size(bytes_per_sec))
}

fn now_hhmm() -> String {
    let ms = myshared_core::util::now_ms();
    format!("[{}]", hhmm(ms))
}

/// UTC HH:MM from a Unix timestamp in milliseconds.
fn hhmm(ts_ms: u64) -> String {
    let secs = ts_ms / 1000;
    let h = (secs / 3600) % 24;
    let m = (secs / 60) % 60;
    format!("{h:02}:{m:02}")
}

fn close_reason(reason: &CloseReason) -> &'static str {
    match reason {
        CloseReason::YouLeft => "you left",
        CloseReason::HostClosed => "the host closed it",
        CloseReason::ConnectionLost => "connection lost",
        CloseReason::Disconnected => "disconnected",
    }
}

fn describe(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::BadTicket => "invalid invite code",
        ErrorCode::UnsupportedVersion => "different myshared version",
        ErrorCode::ConnectFailed => "could not reach the host",
        ErrorCode::BadSecret => "invalid invite code for this room",
        ErrorCode::RoomFull => "the room is full",
        ErrorCode::BadNickname => "nickname must be 1-32 characters",
        ErrorCode::Timeout => "the host did not answer in time",
        ErrorCode::RateLimited => "too fast, wait a second",
        ErrorCode::TextTooLong => "message too long",
        ErrorCode::FileEmpty => "empty files cannot be shared",
        ErrorCode::IsDirectory => "folders cannot be shared",
        ErrorCode::FileTooLarge => "file too large (max 2 TiB)",
        ErrorCode::FileGone => "file no longer available",
        ErrorCode::FileChanged => "the file changed on the sender's computer",
        ErrorCode::Corrupted => "file data is corrupted",
        ErrorCode::Disk => "could not write to disk",
        ErrorCode::NotInRoom => "not in a room",
        ErrorCode::Protocol => "protocol error",
        ErrorCode::Internal => "something went wrong",
    }
}
