//! myshared desktop app (Rust side): state, commands and event forwarding.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod dto;
mod error;
mod state;

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,myshared=info".into()),
        )
        .try_init();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(state::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::create_room,
            commands::join_room,
            commands::leave_room,
            commands::send_text,
            commands::set_nickname,
            commands::inspect_paths,
            commands::share_files,
            commands::download_file,
            commands::cancel_download,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            use tauri::Manager;
            let st = handle.state::<state::AppState>();
            tauri::async_runtime::block_on(st.leave_current());
        }
    });
}
