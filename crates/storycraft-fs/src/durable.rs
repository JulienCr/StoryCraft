//! Atomic, durable replacement of a file.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

/// Lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A step of [`atomic_write`], for fault injection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The temporary file is written, not yet flushed.
    TempWritten,
    /// The temporary file is flushed; the target is still the old file.
    TempSynced,
    /// The target is replaced; the directory entry is not yet flushed.
    Renamed,
}

/// Why a write failed. In every case the target still holds its previous bytes.
#[derive(Debug)]
pub enum WriteError {
    /// Another program holds the target open without share-delete (Windows): retry later.
    TargetBusy {
        path: PathBuf,
    },
    /// The target is read-only.
    ReadOnly {
        path: PathBuf,
    },
    Io {
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::TargetBusy { path } => {
                write!(f, "cannot write {}: another program holds it open (close it and retry); the file is unchanged", path.display())
            }
            WriteError::ReadOnly { path } => write!(f, "cannot write {}: the file is read-only", path.display()),
            WriteError::Io { path, source } => write!(f, "cannot write {}: {source}", path.display()),
        }
    }
}

impl std::error::Error for WriteError {}

/// Test seam (`fault-injection` feature): stop `atomic_write` after a stage, like a crash.
#[cfg(feature = "fault-injection")]
pub mod fault {
    use std::cell::RefCell;
    use std::path::Path;

    use super::Stage;

    thread_local! {
        static CRASH_AFTER: RefCell<Option<(Stage, Option<String>)>> = const { RefCell::new(None) };
    }

    /// Ends the injected fault when dropped.
    pub struct Guard;

    impl Drop for Guard {
        fn drop(&mut self) {
            CRASH_AFTER.with(|c| *c.borrow_mut() = None);
        }
    }

    /// Make every `atomic_write` on this thread fail right after `stage`, leaving its temporary
    /// file behind as a killed process would.
    pub fn crash_after(stage: Stage) -> Guard {
        CRASH_AFTER.with(|c| *c.borrow_mut() = Some((stage, None)));
        Guard
    }

    /// Like [`crash_after`], for the writes whose target file name is `name` only.
    pub fn crash_after_on(stage: Stage, name: &str) -> Guard {
        CRASH_AFTER.with(|c| *c.borrow_mut() = Some((stage, Some(name.to_string()))));
        Guard
    }

    pub(super) fn hit(stage: Stage, path: &Path) -> bool {
        CRASH_AFTER.with(|c| {
            c.borrow()
                .as_ref()
                .is_some_and(|(s, name)| *s == stage && name.as_deref().is_none_or(|n| path.file_name().and_then(|f| f.to_str()) == Some(n)))
        })
    }
}

#[cfg(feature = "fault-injection")]
fn crashed(stage: Stage, path: &Path) -> Result<(), WriteError> {
    if fault::hit(stage, path) {
        return Err(WriteError::Io { path: path.to_path_buf(), source: io::Error::other(format!("injected crash after {stage:?}")) });
    }
    Ok(())
}

#[cfg(not(feature = "fault-injection"))]
fn crashed(_: Stage, _: &Path) -> Result<(), WriteError> {
    Ok(())
}

/// True for the errors an editor, scanner or sync client holding the target produces.
fn is_busy(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32 | 33) if cfg!(windows))
}

/// Flush a directory entry (a rename or a new file) to stable storage.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(dir)?.sync_all()
    }
    #[cfg(windows)]
    {
        use std::fs::OpenOptions;
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        OpenOptions::new().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(dir)?.sync_all()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = dir;
        Ok(())
    }
}

/// `std::fs::rename`, retried briefly when the target is busy.
pub fn replace(from: &Path, to: &Path) -> io::Result<()> {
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

/// Write and flush the temporary file. The flag says an injected crash wants it left behind.
fn stage(tmp: &Path, path: &Path, bytes: &[u8], old: Option<&fs::Metadata>) -> Result<(), (WriteError, bool)> {
    let io_err = |source: io::Error| (WriteError::Io { path: path.to_path_buf(), source }, false);
    let mut f = File::create(tmp).map_err(io_err)?;
    f.write_all(bytes).map_err(io_err)?;
    if let Some(m) = old {
        let _ = fs::set_permissions(tmp, m.permissions());
    }
    crashed(Stage::TempWritten, path).map_err(|e| (e, true))?;
    f.sync_all().map_err(io_err)?;
    crashed(Stage::TempSynced, path).map_err(|e| (e, true))
}

/// Write `bytes` to `path`: temporary sibling, flush, atomic replace, directory flush. The target
/// is never truncated in place; creating missing parent directories is the caller's business.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    atomic_write_with(path, bytes, || Ok(()))
}

/// [`atomic_write`] with a last check: `before_replace` runs once the temporary file is flushed and
/// right before it replaces the target. If it fails, the temporary is deleted, the target is
/// untouched and its error is returned. Use it to re-verify that the target is still what the caller saw.
pub fn atomic_write_with(path: &Path, bytes: &[u8], before_replace: impl FnOnce() -> Result<(), WriteError>) -> Result<(), WriteError> {
    let io_err = |source: io::Error| WriteError::Io { path: path.to_path_buf(), source };
    let old = fs::metadata(path).ok();
    if old.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(WriteError::ReadOnly { path: path.to_path_buf() });
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!("{name}.{}-{}.sc-tmp", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    if let Err((e, keep_tmp)) = stage(&tmp, path, bytes, old.as_ref()) {
        if !keep_tmp {
            let _ = fs::remove_file(&tmp);
        }
        return Err(e);
    }
    if let Err(e) = before_replace() {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = replace(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(if is_busy(&e) { WriteError::TargetBusy { path: path.to_path_buf() } } else { io_err(e) });
    }
    crashed(Stage::Renamed, path)?;
    // The file is replaced already: a filesystem that cannot flush a directory must not turn that into a failed save.
    let _ = sync_dir(containing_dir(path));
    Ok(())
}

/// The directory to flush for `path`: a bare file name lives in the current directory.
fn containing_dir(path: &Path) -> &Path {
    path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

#[cfg(test)]
mod tests {
    use super::containing_dir;
    use std::path::Path;

    #[test]
    fn a_bare_file_name_flushes_the_current_directory() {
        assert_eq!(containing_dir(Path::new("draft.fountain")), Path::new("."));
        assert_eq!(containing_dir(Path::new("sub/draft.fountain")), Path::new("sub"));
    }
}
