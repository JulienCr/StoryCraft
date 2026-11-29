//! Saving over a file ScriptCraft cannot read back whole (DATA-034): a Final Draft file that holds
//! tags, notes or elements the script does not keep is asked about first, and its bytes are kept.

use std::path::{Path, PathBuf};

use serde_json::Value;
use storycraft_fs::PristineStore;

use crate::fountain_file::{Pending, failed, guarded_write, pend, pristine_store};
use crate::io::{self, Format};
use crate::{CmdError, Session, p};

/// The copy of `old` that survives the write: the original slot when it is free or already holds
/// these bytes, else a copy named after the bytes (a slot is never replaced).
fn keep(store: &PristineStore, path: &Path, old: &[u8]) -> Result<PathBuf, CmdError> {
    let kept = store.keep(path, old).map_err(failed)?;
    if std::fs::read(&kept.path).is_ok_and(|held| held == old) {
        return Ok(kept.path);
    }
    store.keep_external(path, old).map_err(failed)
}

/// Write the script as FDX at `path`.
///
/// When `path` holds a file that differs and that a read reports losses for (tags, unanchored
/// notes, unknown elements...), the save stops on `Pending::ImportLoss`; with `allowLossy` the
/// file is kept first. A file that cannot be read as FDX is kept too, whatever it is. Returns the
/// copies kept.
pub(crate) fn save_fdx(s: &mut Session, path: &Path, v: &Value) -> Result<Vec<PathBuf>, CmdError> {
    s.pending = None;
    let bytes = io::encode(&s.script, Format::Fdx).map_err(CmdError::Failed)?;
    let seen = std::fs::read(path).ok();
    let mut kept = Vec::new();
    if let Some(old) = seen.as_deref().filter(|old| !old.is_empty() && *old != bytes.as_slice()) {
        let store = pristine_store(s, path);
        match io::parse_reported(old, Format::Fdx) {
            Ok(read) if read.report.loses_on_save() => {
                if !p::bool(v, "allowLossy").unwrap_or(false) {
                    let pristine = store.original_path(path);
                    return Err(pend(s, Pending::ImportLoss { path: path.to_path_buf(), report: read.report, pristine }));
                }
                kept.push(keep(&store, path, old)?);
            }
            Ok(_) => {}
            Err(_) => kept.push(store.keep_external(path, old).map_err(failed)?),
        }
    }
    guarded_write(s, path, &bytes, seen.as_deref())?;
    Ok(kept)
}
