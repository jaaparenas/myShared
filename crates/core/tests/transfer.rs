use std::net::{SocketAddr, UdpSocket};
use std::path::Path;

use myshared_core::receiver::sanitize_rel;
use myshared_core::{fetch, fetch_on, net, Progress, RecvOptions, SendOptions, Sender, Ticket};

fn free_port() -> SocketAddr {
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = s.local_addr().unwrap().port();
    drop(s);
    SocketAddr::from(([127, 0, 0, 1], port))
}

fn pattern(len: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(len);
    let mut x: u32 = 0x1234_5678;
    for _ in 0..len {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        v.push((x >> 16) as u8);
    }
    v
}

struct Harness {
    _dir: tempfile::TempDir,
    ticket: Ticket,
}

impl Harness {
    async fn new(path: &Path, chunk_size: u32) -> anyhow::Result<Self> {
        let dir = tempfile::tempdir()?;
        let sender = Sender::start(
            path,
            SendOptions {
                chunk_size,
                bind: Some(free_port()),
                state_dir: dir.path().join("state"),
                room: false,
            },
            Progress::silent(),
        )
        .await?;
        let ticket = sender.ticket.clone();
        tokio::spawn(async move {
            let _ = sender.run().await;
        });
        Ok(Self { _dir: dir, ticket })
    }

    async fn fetch(&self, opts: RecvOptions) -> anyhow::Result<myshared_core::RecvStats> {
        let ep = net::bind_local(SocketAddr::from(([127, 0, 0, 1], 0))).await?;
        fetch_on(ep, &self.ticket, opts, Progress::silent()).await
    }
}

async fn roundtrip(len: usize, chunk_size: u32) -> anyhow::Result<()> {
    let scratch = tempfile::tempdir()?;
    let src = scratch.path().join("input.bin");
    let data = pattern(len);
    std::fs::write(&src, &data)?;

    let h = Harness::new(&src, chunk_size).await?;
    let out = scratch.path().join("output.bin");
    let stats = h
        .fetch(RecvOptions {
            out: out.clone(),
            window: 8,
            ..Default::default()
        })
        .await?;

    assert_eq!(stats.bytes, len as u64);
    assert_eq!(stats.chunks, (len as u64).div_ceil(chunk_size as u64));
    let got = std::fs::read(&out)?;
    assert_eq!(got.len(), data.len());
    assert!(got == data, "bytes differ for len={len} cs={chunk_size}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transfer_aligned() -> anyhow::Result<()> {
    roundtrip(4 * 1024 * 1024, 1024 * 1024).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transfer_unaligned_small_chunks() -> anyhow::Result<()> {
    roundtrip(3 * 1024 * 1024 + 12345, 64 * 1024).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transfer_single_chunk() -> anyhow::Result<()> {
    roundtrip(1000, 64 * 1024).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transfer_empty() -> anyhow::Result<()> {
    roundtrip(0, 64 * 1024).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transfer_100_chunks() -> anyhow::Result<()> {
    roundtrip(100 * 64 * 1024 + 777, 64 * 1024).await
}

/// Interrupt after N chunks, then resume and check that only the missing chunks
/// are fetched and the result is byte-identical.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_after_interruption() -> anyhow::Result<()> {
    let scratch = tempfile::tempdir()?;
    let src = scratch.path().join("input.bin");
    let data = pattern(6 * 1024 * 1024 + 4321);
    std::fs::write(&src, &data)?;

    let h = Harness::new(&src, 64 * 1024).await?;
    let out = scratch.path().join("output.bin");
    let total_chunks = (data.len() as u64).div_ceil(64 * 1024);

    // First attempt: stop after 20 chunks.
    let err = h
        .fetch(RecvOptions {
            out: out.clone(),
            window: 4,
            stop_after: Some(20),
            ..Default::default()
        })
        .await
        .expect_err("stop_after must abort");
    assert!(format!("{err}").contains("test hook"), "{err}");

    assert!(out.with_extension("bin.part").exists() || part_of(&out).exists());

    // Second attempt resumes.
    let stats = h
        .fetch(RecvOptions {
            out: out.clone(),
            window: 4,
            ..Default::default()
        })
        .await?;

    assert_eq!(stats.resumed_chunks, 20);
    assert_eq!(stats.chunks, total_chunks);
    assert_eq!(stats.bytes, data.len() as u64);

    let got = std::fs::read(&out)?;
    assert!(got == data, "resumed file differs");
    assert!(!part_of(&out).exists(), "part file should be gone");
    assert!(!state_dir_of(&out).exists(), "state dir should be gone");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_resume_starts_over() -> anyhow::Result<()> {
    let scratch = tempfile::tempdir()?;
    let src = scratch.path().join("input.bin");
    let data = pattern(2 * 1024 * 1024);
    std::fs::write(&src, &data)?;

    let h = Harness::new(&src, 64 * 1024).await?;
    let out = scratch.path().join("output.bin");

    let _ = h
        .fetch(RecvOptions {
            out: out.clone(),
            window: 4,
            stop_after: Some(5),
            ..Default::default()
        })
        .await;

    let stats = h
        .fetch(RecvOptions {
            out: out.clone(),
            resume: false,
            ..Default::default()
        })
        .await?;
    assert_eq!(stats.resumed_chunks, 0);
    assert_eq!(stats.chunks, 32);
    assert!(std::fs::read(&out)? == data);
    Ok(())
}

/// Several files in nested directories, including one whose bytes make a chunk
/// span two files.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transfer_directory() -> anyhow::Result<()> {
    let scratch = tempfile::tempdir()?;
    let src = scratch.path().join("src");
    std::fs::create_dir_all(src.join("sub/deep"))?;
    let a = pattern(1_500_000);
    let b = pattern(700_000);
    let c = pattern(33_333);
    std::fs::write(src.join("a.bin"), &a)?;
    std::fs::write(src.join("sub/b.bin"), &b)?;
    std::fs::write(src.join("sub/deep/c.bin"), &c)?;
    std::fs::write(src.join("empty.txt"), b"")?;

    let h = Harness::new(&src, 64 * 1024).await?;
    let out = scratch.path().join("received");
    let stats = h
        .fetch(RecvOptions {
            out: out.clone(),
            ..Default::default()
        })
        .await?;

    assert_eq!(stats.files, 4);
    assert!(std::fs::read(out.join("a.bin"))? == a);
    assert!(std::fs::read(out.join("sub/b.bin"))? == b);
    assert!(std::fs::read(out.join("sub/deep/c.bin"))? == c);
    assert_eq!(std::fs::metadata(out.join("empty.txt"))?.len(), 0);
    assert!(!out.join(".myshared").exists());
    Ok(())
}

/// Resuming a multi-file transfer must also work and must not corrupt the
/// files that were already complete.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_directory() -> anyhow::Result<()> {
    let scratch = tempfile::tempdir()?;
    let src = scratch.path().join("src");
    std::fs::create_dir_all(src.join("sub"))?;
    let a = pattern(900_000);
    let b = pattern(1_200_000);
    std::fs::write(src.join("a.bin"), &a)?;
    std::fs::write(src.join("sub/b.bin"), &b)?;

    let h = Harness::new(&src, 64 * 1024).await?;
    let out = scratch.path().join("out");

    let _ = h
        .fetch(RecvOptions {
            out: out.clone(),
            stop_after: Some(7),
            ..Default::default()
        })
        .await;

    let stats = h
        .fetch(RecvOptions {
            out: out.clone(),
            ..Default::default()
        })
        .await?;
    assert_eq!(stats.files, 2);
    assert_eq!(stats.resumed_chunks, 7);
    assert!(std::fs::read(out.join("a.bin"))? == a);
    assert!(std::fs::read(out.join("sub/b.bin"))? == b);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn verify_flag_detects_good_file() -> anyhow::Result<()> {
    let scratch = tempfile::tempdir()?;
    let src = scratch.path().join("input.bin");
    let data = pattern(1024 * 1024 + 99);
    std::fs::write(&src, &data)?;

    let h = Harness::new(&src, 64 * 1024).await?;
    let out = scratch.path().join("output.bin");
    h.fetch(RecvOptions {
        out: out.clone(),
        verify: true,
        ..Default::default()
    })
    .await?;
    assert!(std::fs::read(&out)? == data);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn public_fetch_helper_compiles() -> anyhow::Result<()> {
    // Guards the `fetch()` entry point (public-network endpoint).
    let scratch = tempfile::tempdir()?;
    let src = scratch.path().join("f.bin");
    std::fs::write(&src, b"hello")?;
    let h = Harness::new(&src, 64 * 1024).await?;
    let mut t = h.ticket.clone();
    // Force the direct-only path so the test never touches the network.
    t.ep.addrs.clear();
    let err = fetch(
        &t,
        RecvOptions {
            local: true,
            ..Default::default()
        },
        Progress::silent(),
    )
    .await;
    assert!(err.is_err(), "expected a connection failure");
    Ok(())
}

fn part_of(p: &Path) -> std::path::PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(".part");
    std::path::PathBuf::from(s)
}

fn state_dir_of(p: &Path) -> std::path::PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(".myshared");
    std::path::PathBuf::from(s)
}

#[test]
fn path_sanitization() {
    assert!(sanitize_rel("holiday.mp4").is_ok());
    assert!(sanitize_rel("sub/dir/file.bin").is_ok());
    assert!(sanitize_rel("../etc/passwd").is_err());
    assert!(sanitize_rel("/etc/passwd").is_err());
    assert!(sanitize_rel("a/../../b").is_err());
    assert!(sanitize_rel("CON.txt").is_err());
    assert!(sanitize_rel("a:b").is_err());
    assert!(sanitize_rel("").is_err());
    assert!(sanitize_rel("..").is_err());
    assert!(sanitize_rel("a\\b").is_err());
    assert!(sanitize_rel("sub/con/x").is_err());
}
