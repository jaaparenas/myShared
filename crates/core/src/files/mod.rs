//! File sharing helpers: naming, safe download paths.

pub mod naming;

pub use naming::{finalize_download, reserve_download_path, sanitize_file_name};
