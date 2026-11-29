//! Writing an FDX over a file ScriptCraft cannot read back whole (DATA-034): a Final Draft file
//! that holds tags, notes, elements or settings the script does not keep is asked about first,
//! and its bytes are kept. Save, Save As and the FDX export go through the same check.

use std::path::{Path, PathBuf};

use serde_json::Value;
use storycraft_fs::PristineStore;

use crate::conversion::ConversionReport;
use crate::fountain_file::{Pending, failed, guarded_write, pend, pristine_store};
use crate::io::{self, Format};
use crate::{CmdError, Session, p};

/// What the target of a write holds, read before anything is written.
pub(crate) struct Target {
    /// The bytes at the path (`None`: no file), which the final write re-checks.
    seen: Option<Vec<u8>>,
    held: Held,
}

enum Held {
    /// Nothing to keep: no file, the same bytes, or a file the writer reads back whole.
    Nothing,
    /// An FDX whose read reports anything: tags, notes, unknown elements, even settings blocks.
    Foreign(Vec<u8>, ConversionReport),
    /// Not readable as FDX, whatever it is.
    Unreadable(Vec<u8>),
}

impl Target {
    /// Look at what `path` holds against the `bytes` about to replace it.
    pub(crate) fn of(path: &Path, bytes: &[u8]) -> Target {
        let seen = std::fs::read(path).ok();
        let held = match seen.as_deref().filter(|old| !old.is_empty() && *old != bytes) {
            None => Held::Nothing,
            Some(old) => match io::parse_reported(old, Format::Fdx) {
                Ok(read) if !read.report.items.is_empty() => Held::Foreign(old.to_vec(), read.report),
                Ok(_) => Held::Nothing,
                Err(_) => Held::Unreadable(old.to_vec()),
            },
        };
        Target { seen, held }
    }

    /// Whether the write needs `allowLossy`: the file holds what a ScriptCraft FDX does not carry.
    pub(crate) fn needs_consent(&self) -> bool {
        matches!(self.held, Held::Foreign(..))
    }

    /// Where the copy of the file would be kept, if it is kept at all.
    pub(crate) fn will_keep(&self, s: &Session, path: &Path) -> Vec<PathBuf> {
        let store = pristine_store(s, path);
        match &self.held {
            Held::Nothing => Vec::new(),
            Held::Foreign(old, _) => vec![slot(&store, path, old)],
            Held::Unreadable(old) => vec![store.external_path(path, old)],
        }
    }
}

/// Where the original `old` goes: the stable slot when it is free or holds these bytes, else a
/// copy named after the bytes (a slot is never replaced).
fn slot(store: &PristineStore, path: &Path, old: &[u8]) -> PathBuf {
    let original = store.original_path(path);
    match std::fs::read(&original) {
        Ok(held) if held != old => store.external_path(path, old),
        _ => original,
    }
}

fn keep(store: &PristineStore, path: &Path, old: &[u8]) -> Result<PathBuf, CmdError> {
    if slot(store, path, old) == store.original_path(path) {
        return Ok(store.keep(path, old).map_err(failed)?.path);
    }
    store.keep_external(path, old).map_err(failed)
}

/// Write `bytes` (an FDX) at `path`.
///
/// A foreign file there stops the write on `Pending::ImportLoss` unless `allow_lossy`; either
/// way the file is kept first, and the write fails with `ExternalChange` if the file changed
/// meanwhile. Returns the copies kept.
pub(crate) fn write_fdx(s: &mut Session, path: &Path, bytes: &[u8], allow_lossy: bool) -> Result<Vec<PathBuf>, CmdError> {
    s.pending = None;
    let target = Target::of(path, bytes);
    let store = pristine_store(s, path);
    let mut kept = Vec::new();
    match &target.held {
        Held::Nothing => {}
        Held::Foreign(old, report) => {
            if !allow_lossy {
                let pristine = slot(&store, path, old);
                return Err(pend(s, Pending::ImportLoss { path: path.to_path_buf(), report: report.clone(), pristine }));
            }
            kept.push(keep(&store, path, old)?);
        }
        Held::Unreadable(old) => kept.push(store.keep_external(path, old).map_err(failed)?),
    }
    guarded_write(s, path, bytes, target.seen.as_deref())?;
    Ok(kept)
}

/// Save the script as FDX at `path` (`file.save`, `file.saveAs`).
pub(crate) fn save_fdx(s: &mut Session, path: &Path, v: &Value) -> Result<Vec<PathBuf>, CmdError> {
    let bytes = io::encode(&s.script, Format::Fdx).map_err(CmdError::Failed)?;
    write_fdx(s, path, &bytes, p::bool(v, "allowLossy").unwrap_or(false))
}
