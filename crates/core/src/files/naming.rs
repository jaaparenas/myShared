//! File-name sanitising and non-overwriting download paths
//! (`docs/PROTOCOL.md` §7).

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use crate::limits::MAX_FILE_NAME_BYTES;

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const MAX_COPY_INDEX: u32 = 9999;

/// Splits `name` into `(stem, ext)` where `ext` keeps the dot. No extension
/// when there is no dot, or the dot is the first character.
fn split_stem_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Splits for sanitising: the extension is kept only when it is ≤ 16 bytes.
fn split_stem_ext_short(name: &str) -> (&str, &str) {
    let (stem, ext) = split_stem_ext(name);
    if ext.len() > 1 && ext.len() - 1 <= 16 {
        (stem, ext)
    } else {
        (name, "")
    }
}

fn is_reserved(stem: &str) -> bool {
    let upper = stem.to_uppercase();
    RESERVED.contains(&upper.as_str())
}

fn truncate_to_bytes(name: &str) -> String {
    let (stem, ext) = split_stem_ext_short(name);
    let budget = MAX_FILE_NAME_BYTES.saturating_sub(ext.len());
    let mut out = String::with_capacity(MAX_FILE_NAME_BYTES);
    for c in stem.chars() {
        if out.len() + c.len_utf8() > budget {
            break;
        }
        out.push(c);
    }
    out.push_str(ext);
    out
}

/// Turns an arbitrary path or name into a safe file name, or `None`.
pub fn sanitize_file_name(input: &str) -> Option<String> {
    let last = input.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = last.chars().filter(|c| !c.is_control()).collect();
    for bad in ['<', '>', ':', '"', '/', '\\', '|', '?', '*'] {
        name = name.replace(bad, "_");
    }
    let name = name.trim();
    let name = name.trim_end_matches(['.', ' ']);
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    let stem = name.split('.').next().unwrap_or("");
    let mut name = if is_reserved(stem) {
        format!("_{name}")
    } else {
        name.to_string()
    };
    if name.len() > MAX_FILE_NAME_BYTES {
        name = truncate_to_bytes(&name);
    }
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    Some(name)
}

fn part_of(final_path: &Path) -> PathBuf {
    let mut s: OsString = final_path.as_os_str().to_os_string();
    s.push(".part");
    PathBuf::from(s)
}

fn candidate_name(name: &str, k: u32) -> String {
    if k == 0 {
        return name.to_string();
    }
    let (stem, ext) = split_stem_ext(name);
    format!("{stem} ({k}){ext}")
}

fn too_many() -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free file name after 9999 attempts",
    )
}

/// Reserves a `.part` file next to its future final name. Never overwrites.
pub fn reserve_download_path(dir: &Path, name: &str) -> io::Result<(PathBuf, PathBuf, File)> {
    std::fs::create_dir_all(dir)?;
    for k in 0..=MAX_COPY_INDEX {
        let final_path = dir.join(candidate_name(name, k));
        let part = part_of(&final_path);
        if final_path.exists() || part.exists() {
            continue;
        }
        match OpenOptions::new()
            .write(true)
            .read(true)
            .create_new(true)
            .open(&part)
        {
            Ok(f) => return Ok((final_path, part, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(too_many())
}

/// Renames the finished `.part` to a name that does not exist yet.
///
/// `std::fs::rename` overwrites on Unix; that is why existence is checked
/// first. The tiny check-then-rename race is acceptable: two downloads of the
/// same file finishing in the same microsecond would still never lose the
/// other one's data, only pick the same name.
pub fn finalize_download(part: &Path, final_path: &Path) -> io::Result<PathBuf> {
    {
        let f = OpenOptions::new().write(true).open(part)?;
        f.sync_all()?;
    }
    let dir = final_path.parent().unwrap_or_else(|| Path::new("."));
    let name = final_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download");
    for k in 0..=MAX_COPY_INDEX {
        let target = dir.join(candidate_name(name, k));
        if target.exists() {
            continue;
        }
        match std::fs::rename(part, &target) {
            Ok(()) => return Ok(target),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(too_many())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn sanitize_strips_paths() {
        assert_eq!(sanitize_file_name("/etc/passwd").as_deref(), Some("passwd"));
        assert_eq!(
            sanitize_file_name("C:\\Users\\x\\a.txt").as_deref(),
            Some("a.txt")
        );
    }

    #[test]
    fn sanitize_removes_control_chars() {
        assert_eq!(
            sanitize_file_name("a\u{1}b\u{7}.txt").as_deref(),
            Some("ab.txt")
        );
    }

    #[test]
    fn sanitize_replaces_forbidden_chars() {
        assert_eq!(
            sanitize_file_name("a<b>c:d\"e|f?g*h").as_deref(),
            Some("a_b_c_d_e_f_g_h")
        );
        // A backslash was already split as a path separator.
        assert_eq!(sanitize_file_name("a\\b.txt").as_deref(), Some("b.txt"));
    }

    #[test]
    fn sanitize_trims_and_strips_trailing_dots() {
        assert_eq!(
            sanitize_file_name("  notes.txt  ").as_deref(),
            Some("notes.txt")
        );
        assert_eq!(sanitize_file_name("name...").as_deref(), Some("name"));
        assert_eq!(sanitize_file_name("name. . ").as_deref(), Some("name"));
    }

    #[test]
    fn sanitize_empty_is_none() {
        assert!(sanitize_file_name("").is_none());
        assert!(sanitize_file_name("   ").is_none());
        assert!(sanitize_file_name(".").is_none());
        assert!(sanitize_file_name("..").is_none());
        assert!(sanitize_file_name("...").is_none());
        assert!(sanitize_file_name("/").is_none());
    }

    #[test]
    fn sanitize_reserved_windows_names() {
        assert_eq!(sanitize_file_name("CON").as_deref(), Some("_CON"));
        assert_eq!(sanitize_file_name("con.txt").as_deref(), Some("_con.txt"));
        assert_eq!(sanitize_file_name("COM1.dat").as_deref(), Some("_COM1.dat"));
        assert_eq!(sanitize_file_name("LPT9").as_deref(), Some("_LPT9"));
        assert_eq!(
            sanitize_file_name("CONSOLE.txt").as_deref(),
            Some("CONSOLE.txt")
        );
    }

    #[test]
    fn sanitize_truncates_keeping_extension() {
        let stem = "a".repeat(300);
        let name = format!("{stem}.txt");
        let out = sanitize_file_name(&name).expect("name");
        assert_eq!(out.len(), MAX_FILE_NAME_BYTES);
        assert!(out.ends_with(".txt"));
        assert_eq!(out.chars().count(), MAX_FILE_NAME_BYTES);

        // Multi-byte characters must be cut at a char boundary.
        let emoji = "🦊".repeat(100);
        let out = sanitize_file_name(&emoji).expect("name");
        assert!(out.len() <= MAX_FILE_NAME_BYTES);
        assert!(out.chars().all(|c| c == '🦊'));
    }

    fn part_of_final(dir: &Path, name: &str) -> PathBuf {
        dir.join(format!("{name}.part"))
    }

    #[test]
    fn reserve_never_overwrites() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("a.txt"), b"old").expect("write");
        let (final_path, part, mut f) =
            reserve_download_path(dir.path(), "a.txt").expect("reserve");
        assert_eq!(
            final_path.file_name().and_then(|n| n.to_str()),
            Some("a (1).txt")
        );
        assert_eq!(part, part_of_final(dir.path(), "a (1).txt"));
        f.write_all(b"new").expect("write part");
        drop(f);

        // An existing .part also forces the next name.
        let (final_path, _, _) = reserve_download_path(dir.path(), "a.txt").expect("reserve");
        assert_eq!(
            final_path.file_name().and_then(|n| n.to_str()),
            Some("a (2).txt")
        );
    }

    #[test]
    fn reserve_keeps_extension_only_when_present() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (final_path, _, _) = reserve_download_path(dir.path(), "README").expect("reserve");
        assert_eq!(
            final_path.file_name().and_then(|n| n.to_str()),
            Some("README")
        );
        std::fs::write(dir.path().join("README"), b"x").expect("write");
        let (final_path, _, _) = reserve_download_path(dir.path(), "README").expect("reserve");
        assert_eq!(
            final_path.file_name().and_then(|n| n.to_str()),
            Some("README (1)")
        );
    }

    #[test]
    fn finalize_never_overwrites() {
        let dir = tempfile::tempdir().expect("tempdir");
        let part = dir.path().join("b.txt.part");
        std::fs::write(&part, b"payload").expect("write part");
        std::fs::write(dir.path().join("b.txt"), b"already here").expect("write final");

        let final_path = dir.path().join("b.txt");
        let used = finalize_download(&part, &final_path).expect("finalize");
        assert_eq!(used.file_name().and_then(|n| n.to_str()), Some("b (1).txt"));
        assert_eq!(std::fs::read(&used).expect("read"), b"payload");
        assert_eq!(
            std::fs::read(dir.path().join("b.txt")).expect("read"),
            b"already here"
        );
        assert!(!part.exists());
    }

    #[test]
    fn finalize_uses_requested_name_when_free() {
        let dir = tempfile::tempdir().expect("tempdir");
        let part = dir.path().join("c.bin.part");
        std::fs::write(&part, b"data").expect("write part");
        let used = finalize_download(&part, &dir.path().join("c.bin")).expect("finalize");
        assert_eq!(used, dir.path().join("c.bin"));
    }
}
