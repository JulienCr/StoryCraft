//! The content-addressed file layout shared by `assets/` and `versions/`: `<dir>/<2 hex>/<sha256>`, no extension.
//!
//! The file lands durably before the database row that names it, so a crash leaves at worst an orphan file.

use std::path::{Path, PathBuf};

use storycraft_fs::atomic_write;

use crate::error::Result;
use crate::save::create_dir_all_durable;

/// Package-relative path of the blob `sha256` under `dir`, forward slashes.
pub(crate) fn rel_path(dir: &str, sha256: &str) -> String {
    format!("{dir}/{}/{sha256}", sha256.get(..2).unwrap_or("00"))
}

pub(crate) fn path(root: &Path, dir: &str, sha256: &str) -> PathBuf {
    root.join(rel_path(dir, sha256))
}

/// Whether the file at `dest` exists and `is_current` accepts what it holds.
pub(crate) fn holds(dest: &Path, is_current: impl FnOnce(&[u8]) -> bool) -> bool {
    std::fs::read(dest).is_ok_and(|existing| is_current(&existing))
}

/// Write `bytes` to `dest` durably, creating its folders.
pub(crate) fn write(dest: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = dest.parent() {
        create_dir_all_durable(dir)?;
    }
    atomic_write(dest, bytes)?;
    Ok(())
}
