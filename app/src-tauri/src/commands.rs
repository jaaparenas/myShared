//! Tauri commands (`docs/TAURI_BRIDGE.md` §2 and §6.2).

use std::path::{Path, PathBuf};

use myshared_core::limits::MAX_NICK_CHARS;
use myshared_core::room::{NetworkMode, Room, RoomConfig};
use myshared_core::ErrorCode;
use tauri::Emitter;

use crate::dto::{AppInfo, EventEnvelope, LocalFileInfo, RoomInfo, ShareItem, ShareResult};
use crate::error::CommandError;
use crate::state::{ActiveRoom, AppState};

fn download_dir(app: &tauri::AppHandle) -> PathBuf {
    use tauri::Manager;
    app.path()
        .download_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("myshared")
}

fn room_config(app: &tauri::AppHandle, nickname: String) -> Result<RoomConfig, CommandError> {
    use tauri::Manager;
    let cache_dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| std::env::temp_dir());
    let network = match std::env::var("MYSHARED_NETWORK").as_deref() {
        Ok("local") => NetworkMode::Local {
            bind: "127.0.0.1:0".parse().expect("static addr"),
        },
        _ => NetworkMode::Public,
    };
    Ok(RoomConfig {
        nickname,
        download_dir: download_dir(app),
        cache_dir,
        network,
    })
}

async fn current(state: &AppState) -> Result<Room, CommandError> {
    let room = state.active.lock().await.as_ref().map(|a| a.room.clone());
    room.ok_or_else(not_in_room)
}

fn not_in_room() -> CommandError {
    CommandError {
        code: ErrorCode::NotInRoom,
        message: "not in a room".to_string(),
    }
}

fn default_nickname() -> String {
    let name = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default();
    let trimmed = name.trim();
    trimmed.chars().take(MAX_NICK_CHARS).collect()
}

#[tauri::command]
pub async fn app_info(app: tauri::AppHandle) -> Result<AppInfo, CommandError> {
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        default_nickname: default_nickname(),
        download_dir: download_dir(&app).to_string_lossy().into_owned(),
    })
}

fn spawn_forwarder(
    app: &tauri::AppHandle,
    seq: u32,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<myshared_core::RoomEvent>,
) -> tauri::async_runtime::JoinHandle<()> {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(ev) = rx.recv().await {
            let is_closed = matches!(ev, myshared_core::RoomEvent::Closed { .. });
            let envelope = EventEnvelope {
                room: seq,
                event: ev.into(),
            };
            let _ = app.emit("room://event", envelope);
            if is_closed {
                break;
            }
        }
    })
}

#[tauri::command]
pub async fn create_room(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    nickname: String,
) -> Result<RoomInfo, CommandError> {
    state.leave_current().await;
    let cfg = room_config(&app, nickname)?;
    let (room, rx) = myshared_core::create_room(cfg).await?;
    let seq = state.next_seq();
    let info = RoomInfo {
        room: seq,
        ticket: room.ticket(),
        me: room.me(),
        is_host: room.is_host(),
    };
    let forwarder = spawn_forwarder(&app, seq, rx);
    *state.active.lock().await = Some(ActiveRoom {
        seq,
        room,
        forwarder,
    });
    Ok(info)
}

#[tauri::command]
pub async fn join_room(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    ticket: String,
    nickname: String,
) -> Result<RoomInfo, CommandError> {
    state.leave_current().await;
    let cfg = room_config(&app, nickname)?;
    let (room, rx) = myshared_core::join_room(&ticket, cfg).await?;
    let seq = state.next_seq();
    let info = RoomInfo {
        room: seq,
        ticket: room.ticket(),
        me: room.me(),
        is_host: room.is_host(),
    };
    let forwarder = spawn_forwarder(&app, seq, rx);
    *state.active.lock().await = Some(ActiveRoom {
        seq,
        room,
        forwarder,
    });
    Ok(info)
}

#[tauri::command]
pub async fn leave_room(state: tauri::State<'_, AppState>) -> Result<(), CommandError> {
    state.leave_current().await;
    Ok(())
}

#[tauri::command]
pub async fn send_text(
    state: tauri::State<'_, AppState>,
    client_msg_id: String,
    text: String,
) -> Result<(), CommandError> {
    let room = current(&state).await?;
    room.send_text(client_msg_id, text).await?;
    Ok(())
}

#[tauri::command]
pub async fn set_nickname(
    state: tauri::State<'_, AppState>,
    nickname: String,
) -> Result<(), CommandError> {
    let room = current(&state).await?;
    room.set_nickname(nickname).await?;
    Ok(())
}

#[tauri::command]
pub async fn inspect_paths(paths: Vec<String>) -> Result<Vec<LocalFileInfo>, CommandError> {
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let p = Path::new(&path);
        let Ok(meta) = std::fs::metadata(p) else {
            continue;
        };
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone());
        out.push(LocalFileInfo {
            path,
            name,
            size: meta.len(),
            is_dir: meta.is_dir(),
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn share_files(
    state: tauri::State<'_, AppState>,
    items: Vec<ShareItem>,
) -> Result<Vec<ShareResult>, CommandError> {
    let room = current(&state).await?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let error = room
            .share_file(item.client_msg_id.clone(), PathBuf::from(&item.path))
            .await
            .err()
            .map(|e| e.code());
        out.push(ShareResult {
            client_msg_id: item.client_msg_id,
            error,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn download_file(
    state: tauri::State<'_, AppState>,
    file_id: u64,
) -> Result<u64, CommandError> {
    let room = current(&state).await?;
    Ok(room.download(file_id).await?)
}

#[tauri::command]
pub async fn cancel_download(
    state: tauri::State<'_, AppState>,
    download_id: u64,
) -> Result<(), CommandError> {
    let room = current(&state).await?;
    room.cancel_download(download_id).await?;
    Ok(())
}
