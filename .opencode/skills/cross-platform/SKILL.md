---
name: cross-platform
description: Rules to keep myshared working on Windows, macOS and Linux - paths, file names, file locking and renames on Windows, line endings, shell scripts vs PowerShell, executable bits, OS directories. Load when touching files, paths, scripts or OS-specific behaviour.
---

# Cross-platform rules

## Paths

- Always `std::path::PathBuf` / `Path::join`. Never build paths with string
  concatenation or `"/"`/`"\\"`.
- Display paths with `path.display()`; convert for JSON with
  `to_string_lossy().into_owned()`.
- Frontend: never manipulate paths as strings except to show the file name
  (`path.split(/[\\/]/).pop()`).
- OS dirs: Tauri `app.path().download_dir()` / `app_cache_dir()`; CLI `dirs::download_dir()` / `dirs::cache_dir()`; fallback `std::env::temp_dir()`.

## File names

- Sanitise every received name with `files::naming::sanitize_file_name`
  (handles Windows reserved names `CON`, `NUL`, `COM1`…, forbidden characters
  `<>:"/\|?*`, trailing dots/spaces, 255-byte limit).
- macOS file systems are usually case-insensitive: `Foto.jpg` and `foto.jpg`
  collide; `reserve_download_path` uses `create_new`, which handles this.

## Windows file locking (important)

- You **cannot rename or delete a file that is still open** on Windows.
  - Drop the `.part` `File` handle (and any `Arc<File>` clones) **before**
    `finalize_download` renames it.
  - Drop the `Index` (mmap) **before** deleting its `.msi` file.
  - Close the shared source `File` before the room cache dir is removed.
- `std::fs::rename` over an existing file behaves differently per platform —
  we never rely on it (we check existence first).

## Line endings and git

- Repository `.gitattributes`:
  ```gitattributes
  * text=auto eol=lf
  *.ps1 text eol=crlf
  *.png binary
  *.ico binary
  *.icns binary
  ```
- Mark shell scripts executable in git: `git update-index --chmod=+x scripts/verify.sh`.

## Scripts

- Every script exists twice: `scripts/x.sh` (bash, Linux/macOS) and
  `scripts/x.ps1` (PowerShell 7, Windows). Keep them equivalent.
- Bash: `set -euo pipefail`; avoid GNU-only flags (`stat -c`, `sed -i` without
  suffix, `readlink -f`) because macOS has BSD tools.
- PowerShell: check `$LASTEXITCODE` after native commands; never name a
  parameter `$args`.

## Networking

- Windows Defender Firewall may ask to allow `myshared` on first host — this
  is expected; README explains it.
- Tests bind `127.0.0.1:0` only (no firewall prompts in CI).

## Fonts / emoji

- Windows 10 lacks flag emoji and some Unicode 14+ emoji → the picker uses
  emoji ≤ Unicode 13 and no flags.
- Linux needs `fonts-noto-color-emoji` (README) for colour emoji.

## CI runners

- `ubuntu-22.04`, `macos-14` (Apple Silicon), `windows-latest`.
- Linux needs the Tauri packages listed in the `release` skill before cargo
  can build the workspace.
