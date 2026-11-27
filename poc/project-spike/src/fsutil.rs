//! Durable file primitives: every write in the package goes through these.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of a file, `None` when it does not exist.
pub(crate) fn hash_file(path: &Path) -> io::Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(sha256_hex(&bytes))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Create (or truncate) `tmp` and write `bytes`; no flush to disk yet.
pub(crate) fn write_temp(tmp: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = File::create(tmp)?;
    f.write_all(bytes)
}

/// Flush a file's data and metadata to stable storage (`F_FULLFSYNC` on Apple, `FlushFileBuffers` on Windows).
pub(crate) fn sync_file(path: &Path) -> io::Result<()> {
    OpenOptions::new().write(true).open(path)?.sync_all()
}

/// Flush a directory entry (the rename) to stable storage: `fsync` on the directory on Unix,
/// `FlushFileBuffers` on a backup-semantics handle on Windows.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(dir)?.sync_all()
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        OpenOptions::new().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(dir)?.sync_all()
    }
}

/// True for the errors a scanner, an editor or a sync client holding the target open produces.
pub fn is_busy(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32 | 33) if cfg!(windows))
}

/// Atomically replace `to` with `from` (same volume) with `std::fs::rename`, retried briefly when
/// the target is busy. On Windows std retries with POSIX rename semantics, which replaces a target
/// that other handles hold open with share-delete; a handle without share-delete still fails.
pub fn replace_durable(from: &Path, to: &Path) -> io::Result<()> {
    let mut attempt = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if is_busy(&e) && attempt < 4 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(20 * attempt));
            }
            other => return other,
        }
    }
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to `path`: temporary sibling, fsync, atomic replace, directory sync.
/// The original is never truncated; a crash leaves either the old or the new file.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!("{name}.{}-{}.sc-tmp", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    write_temp(&tmp, bytes)?;
    sync_file(&tmp)?;
    if let Err(e) = replace_durable(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Some(dir) = path.parent() {
        sync_dir(dir)?;
    }
    Ok(())
}
