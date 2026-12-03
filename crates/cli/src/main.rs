use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use clap::{Parser, Subcommand};
use myshared_core::{
    fetch, Phase, Progress, RecvOptions, SendOptions, Sender, Ticket, TransferEvent,
};
use tokio::sync::broadcast::Receiver;

#[derive(Parser)]
#[command(
    name = "myshared",
    version,
    about = "Encrypted peer-to-peer file transfer"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Share a file and print a ticket.
    Send {
        path: PathBuf,
        #[arg(long, default_value = "1MiB", value_parser = parse_size)]
        chunk_size: u32,
        /// Bind a specific local address instead of using relays (testing).
        #[arg(long, hide = true)]
        bind: Option<std::net::SocketAddr>,
    },
    /// Download a file from a ticket.
    Recv {
        ticket: String,
        #[arg(long, short)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 8)]
        window: usize,
        /// Start over instead of resuming an existing .part
        #[arg(long)]
        no_resume: bool,
        /// Re-hash the finished files and compare with the manifest root
        #[arg(long)]
        verify: bool,
        /// Emit NDJSON progress events instead of a progress bar
        #[arg(long)]
        json: bool,
        /// Direct connections only, no relays (LAN or localhost).
        #[arg(long, hide = true)]
        local: bool,
    },
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();

    let res = match Cli::parse().cmd {
        Cmd::Send {
            path,
            chunk_size,
            bind,
        } => send(path, chunk_size, bind).await,
        Cmd::Recv {
            ticket,
            out,
            window,
            no_resume,
            verify,
            json,
            local,
        } => recv(ticket, out, window, no_resume, verify, json, local).await,
    };
    if let Err(e) = res {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

async fn send(path: PathBuf, chunk_size: u32, bind: Option<std::net::SocketAddr>) -> Result<()> {
    eprintln!("  indexando {} …", path.display());
    let state = std::env::temp_dir().join(format!(
        "myshared-{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));

    let sender = Sender::start(
        &path,
        SendOptions {
            chunk_size,
            bind,
            state_dir: state,
            room: false,
        },
        Progress::silent(),
    )
    .await?;

    println!();
    println!("  Ticket:");
    println!();
    println!("  {}", sender.ticket_string());
    println!();
    println!("  Compártelo con quien necesite el archivo. Ctrl+C para parar.");
    println!();

    let sender = Arc::new(sender);
    let ticker = {
        let s = sender.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                eprint!(
                    "\r  esperando conexión…  {} servidos   ",
                    human(s.served_bytes())
                );
            }
        })
    };

    let res = tokio::select! {
        r = sender.run() => r,
        _ = tokio::signal::ctrl_c() => Ok(()),
    };
    ticker.abort();
    sender.endpoint.close().await;
    res
}

async fn recv(
    ticket: String,
    out: Option<PathBuf>,
    window: usize,
    no_resume: bool,
    verify: bool,
    json: bool,
    local: bool,
) -> Result<()> {
    let t = Ticket::decode(&ticket)?;
    let out = out.unwrap_or_else(|| PathBuf::from("."));

    let (progress, rx) = Progress::channel();
    let renderer = if json {
        tokio::spawn(render_json(rx))
    } else {
        tokio::spawn(render(rx))
    };

    let opts = RecvOptions {
        out,
        window,
        local,
        resume: !no_resume,
        verify,
        stop_after: None,
        room_token: 0,
    };
    let stats = fetch(&t, opts, progress).await?;
    let _ = renderer.await;

    let secs = stats.elapsed.as_secs_f64().max(0.001);
    if json {
        println!(
            "{{\"ev\":\"complete\",\"path\":\"{}\",\"bytes\":{},\"chunks\":{},\"files\":{},\"elapsed_secs\":{secs:.3},\"resumed_chunks\":{},\"verified\":{verify}}}",
            json_escape(&stats.out.display().to_string()),
            stats.bytes,
            stats.chunks,
            stats.files,
            stats.resumed_chunks
        );
        return Ok(());
    }

    println!();
    println!("  ✔ {}", stats.out.display());
    let resumed = if stats.resumed_chunks > 0 {
        format!(", reanudado desde {} chunks", stats.resumed_chunks)
    } else {
        String::new()
    };
    if stats.files > 1 {
        println!(
            "    {} archivos, {} en {:.1}s ({}/s{})",
            stats.files,
            human(stats.bytes),
            secs,
            human((stats.bytes as f64 / secs) as u64),
            resumed
        );
    } else {
        println!(
            "    {} en {:.1}s ({}/s{})",
            human(stats.bytes),
            secs,
            human((stats.bytes as f64 / secs) as u64),
            resumed
        );
    }
    if verify {
        println!("    BLAKE3 verificado");
    }
    Ok(())
}

async fn render(mut rx: Receiver<TransferEvent>) {
    use indicatif::{ProgressBar, ProgressStyle};

    let pb = ProgressBar::new(0);
    let style = ProgressStyle::with_template(
        "{spinner} [{bar:30}] {percent}%  {bytes}/{total_bytes}  {msg}",
    )
    .unwrap()
    .progress_chars("█▓░");
    pb.set_style(style);

    loop {
        match rx.recv().await {
            Ok(TransferEvent::Phase(p)) => {
                pb.set_message(phase_name(p).to_string());
                pb.enable_steady_tick(Duration::from_millis(120));
            }
            Ok(TransferEvent::Progress {
                done_bytes,
                total_bytes,
                bps,
                eta_secs,
                ..
            }) => {
                if total_bytes > 0 {
                    pb.set_length(total_bytes);
                }
                pb.set_position(done_bytes);
                let mut msg = format!("{}/s", human(bps));
                if let Some(e) = eta_secs {
                    msg.push_str(&format!("  ETA {}", hms(e)));
                }
                pb.set_message(msg);
            }
            Ok(TransferEvent::Done { .. }) => {
                pb.finish_and_clear();
                break;
            }
            Err(_) => break,
        }
    }
}

fn phase_name(p: Phase) -> &'static str {
    match p {
        Phase::Indexing => "indexing",
        Phase::Waiting => "waiting",
        Phase::Connecting => "connecting",
        Phase::Transfer => "transfer",
        Phase::Verifying => "verifying",
        Phase::Finalizing => "finalizing",
    }
}

async fn render_json(mut rx: Receiver<TransferEvent>) {
    use std::io::Write;
    loop {
        let ev = match rx.recv().await {
            Ok(e) => e,
            Err(_) => break,
        };
        let stdout = std::io::stdout();
        match ev {
            TransferEvent::Phase(p) => {
                let _ = writeln!(
                    stdout.lock(),
                    "{{\"ev\":\"phase\",\"phase\":\"{}\"}}",
                    phase_name(p)
                );
            }
            TransferEvent::Progress {
                done_bytes,
                total_bytes,
                bps,
                eta_secs,
                ..
            } => {
                let eta = eta_secs
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "null".to_string());
                let _ = writeln!(
                    stdout.lock(),
                    "{{\"ev\":\"progress\",\"done_bytes\":{done_bytes},\"total_bytes\":{total_bytes},\"bps\":{bps},\"eta_secs\":{eta}}}"
                );
            }
            TransferEvent::Done {
                elapsed_secs,
                avg_bps,
            } => {
                let _ = writeln!(
                    stdout.lock(),
                    "{{\"ev\":\"done\",\"elapsed_secs\":{elapsed_secs:.3},\"avg_bps\":{avg_bps}}}"
                );
                break;
            }
        }
    }
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn human(n: u64) -> String {
    const U: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < 5 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

fn hms(s: u64) -> String {
    if s >= 3600 {
        format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

fn parse_size(s: &str) -> Result<u32, String> {
    let lower = s.trim().to_ascii_lowercase();
    let (num, mul) = if let Some(x) = lower.strip_suffix("kib") {
        (x, 1024u64)
    } else if let Some(x) = lower.strip_suffix("mib") {
        (x, 1024 * 1024)
    } else if let Some(x) = lower.strip_suffix("kb") {
        (x, 1000)
    } else if let Some(x) = lower.strip_suffix("mb") {
        (x, 1000 * 1000)
    } else {
        (lower.as_str(), 1)
    };
    let n: u64 = num
        .trim()
        .parse()
        .map_err(|_| format!("invalid size: {s}"))?;
    let v = n * mul;
    if !(64 * 1024..=16 * 1024 * 1024).contains(&v) {
        return Err("chunk size must be between 64KiB and 16MiB".into());
    }
    Ok(v as u32)
}
