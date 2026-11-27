//! Rotation of the copies under `backups/` (ADR-003 section 13).
//!
//! Rotated: `backups/texts/<doc_id>/` and the daily database snapshots. Never rotated:
//! `backups/pristine/` and the copies taken before a migration.

use std::path::PathBuf;

use crate::error::{Error, Result};
use crate::ids::validate_id;
use crate::project::Project;
use crate::schema::backup_database;

const DAY_MS: i64 = 86_400_000;
const SNAPSHOT_PREFIX: &str = "storycraft.snap.";

/// How many copies survive a rotation. ADR-003 proposes these values; they are not measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackupPolicy {
    /// The newest text copies kept whatever their age.
    pub keep_recent: usize,
    /// Beyond those, one text copy per day for this many days.
    pub daily_days: u32,
    /// Daily database snapshots kept.
    pub db_snapshots_kept: usize,
}

impl Default for BackupPolicy {
    fn default() -> Self {
        BackupPolicy { keep_recent: 20, daily_days: 14, db_snapshots_kept: 7 }
    }
}

/// `<revision>-<save_id>.fountain` with `save_id = <epoch ms in hex>-...`: (revision, epoch ms).
fn parse_text_backup(name: &str) -> Option<(u64, i64)> {
    let stem = name.strip_suffix(".fountain")?;
    let (rev, save_id) = stem.split_once('-')?;
    let ms = save_id.split('-').next()?;
    Some((rev.parse().ok()?, i64::from_str_radix(ms, 16).ok()?))
}

/// `storycraft.snap.<epoch ms>[-n].sqlite`: the epoch ms.
fn parse_snapshot(name: &str) -> Option<i64> {
    let ms = name.strip_prefix(SNAPSHOT_PREFIX)?.strip_suffix(".sqlite")?;
    ms.split('-').next()?.parse().ok()
}

impl Project {
    /// Rotate the text copies of `doc_id`: the `keep_recent` newest, then the newest of each of the last
    /// `daily_days` days. Files that do not follow the naming scheme are left alone. Returns what was removed.
    pub fn rotate_text_backups(&self, doc_id: &str, policy: &BackupPolicy, now_ms: i64) -> Result<Vec<PathBuf>> {
        if self.read_only {
            return Err(Error::ReadOnlyProject);
        }
        validate_id("document id", doc_id)?;
        let dir = self.root.join("backups").join("texts").join(doc_id);
        let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(Vec::new()) };
        let mut copies: Vec<(i64, u64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let (rev, ms) = parse_text_backup(&e.file_name().to_string_lossy())?;
                Some((ms, rev, e.path()))
            })
            .collect();
        copies.sort_by(|a, b| b.cmp(a));
        let horizon = i64::from(policy.daily_days) * DAY_MS;
        let mut days = std::collections::HashSet::new();
        let mut removed = Vec::new();
        for (i, (ms, _, path)) in copies.into_iter().enumerate() {
            let keep = i < policy.keep_recent || (now_ms - ms <= horizon && days.insert(ms.div_euclid(DAY_MS)));
            if !keep {
                std::fs::remove_file(&path)?;
                removed.push(path);
            }
        }
        Ok(removed)
    }

    /// Take a `VACUUM INTO` snapshot unless one younger than a day exists, then keep the newest few.
    /// Returns the new snapshot, if one was taken.
    pub fn snapshot_database(&self, policy: &BackupPolicy, now_ms: i64) -> Result<Option<PathBuf>> {
        if self.read_only {
            return Err(Error::ReadOnlyProject);
        }
        let dir = self.root.join("backups").join("db");
        let existing = |dir: &std::path::Path| -> Vec<(i64, PathBuf)> {
            let mut v: Vec<_> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| Some((parse_snapshot(&e.file_name().to_string_lossy())?, e.path())))
                .collect();
            v.sort_by(|a, b| b.cmp(a));
            v
        };
        let newest = existing(&dir).first().map(|(ms, _)| *ms);
        let taken = if newest.is_none_or(|ms| now_ms - ms >= DAY_MS) {
            Some(backup_database(&self.conn, &dir, &format!("{SNAPSHOT_PREFIX}{now_ms}"))?)
        } else {
            None
        };
        for (_, path) in existing(&dir).into_iter().skip(policy.db_snapshots_kept) {
            std::fs::remove_file(path)?;
        }
        Ok(taken)
    }

    /// Clean close: refresh the manifest hints, rotate the text copies, take the daily snapshot.
    pub fn close(mut self, policy: &BackupPolicy, now_ms: i64) -> Result<()> {
        if self.read_only {
            return Ok(());
        }
        self.write_manifest_checkpoint()?;
        for doc in self.documents()? {
            self.rotate_text_backups(&doc.doc_id, policy, now_ms)?;
        }
        self.snapshot_database(policy, now_ms)?;
        Ok(())
    }
}
