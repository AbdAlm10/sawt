//! Portable heart of SAWT. Nothing in this crate knows about an operating system, a window or a
//! keyboard, so the same code can sit behind the Windows app today and a phone keyboard later.
pub mod audio;
pub mod download;
pub mod engine;
pub mod history;
pub mod listen;
pub mod models;
pub mod pipeline;
pub mod saved;
pub mod segment;
pub mod settings;
pub mod text;
pub mod theme;
pub mod wave;

/// Sample rate every speech model we support expects.
pub const RATE: u32 = 16_000;

pub(crate) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
