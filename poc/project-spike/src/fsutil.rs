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

/// Flush a directory entry (the rename) to stable storage. A no-op on Windows, where
/// `replace_durable` writes through instead.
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

/// Atomically replace `to` with `from` (same volume). On Windows this is `MoveFileExW` with
/// `MOVEFILE_WRITE_THROUGH`, which `std::fs::rename` does not request; sharing violations from
/// scanners and sync clients are retried briefly.
#[cfg(windows)]
pub fn replace_durable(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW};

    const ACCESS_DENIED: i32 = 5;
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (src, dst) = (wide(from), wide(to));
    let mut attempt = 0;
    loop {
        // SAFETY: both buffers are NUL-terminated and live until the call returns.
        let ok = unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) };
        if ok != 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        attempt += 1;
        match err.raw_os_error() {
            // The target is open elsewhere: std retries with POSIX rename semantics, which replace it anyway.
            Some(ACCESS_DENIED) => match fs::rename(from, to) {
                Ok(()) => return sync_dir(to.parent().unwrap_or(Path::new("."))),
                Err(e) if attempt >= 10 => return Err(e),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(20 * attempt)),
            },
            Some(SHARING_VIOLATION | LOCK_VIOLATION) if attempt < 10 => {
                std::thread::sleep(std::time::Duration::from_millis(20 * attempt));
            }
            _ => return Err(err),
        }
    }
}

#[cfg(not(windows))]
pub fn replace_durable(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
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
