//! File sharing helpers: naming, safe download paths.

pub mod download;
pub mod naming;
pub mod shared;

pub use naming::{finalize_download, reserve_download_path, sanitize_file_name};
pub use shared::{SharedFile, SharedFiles};
