//! SQLite schema and `user_version` migrations.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, TransactionBehavior};

use crate::{Error, Result, fsutil};

/// Schema version this build reads and writes.
pub const LATEST: u32 = 2;

/// Schema v1, kept verbatim so tests can seed an old database.
pub const V1: &str = "
CREATE TABLE documents(
    doc_id TEXT PRIMARY KEY,
    rel_path TEXT NOT NULL UNIQUE COLLATE NOCASE,
    revision INTEGER NOT NULL DEFAULT 0,
    text_sha256 TEXT,
    text_size INTEGER
) STRICT;
CREATE TABLE block_map(
    doc_id TEXT NOT NULL REFERENCES documents(doc_id),
    ord INTEGER NOT NULL,
    block_id TEXT NOT NULL UNIQUE,
    fingerprint TEXT NOT NULL,
    PRIMARY KEY(doc_id, ord)
) STRICT, WITHOUT ROWID;
CREATE TABLE tombstones(
    block_id TEXT PRIMARY KEY,
    doc_id TEXT NOT NULL,
    retired_at_revision INTEGER NOT NULL,
    merged_into TEXT
) STRICT;
CREATE TRIGGER block_map_no_reuse BEFORE INSERT ON block_map
WHEN EXISTS (SELECT 1 FROM tombstones WHERE block_id = NEW.block_id)
BEGIN SELECT RAISE(ABORT, 'block id was retired and cannot be reused'); END;
CREATE TABLE save_journal(
    doc_id TEXT PRIMARY KEY REFERENCES documents(doc_id),
    save_id TEXT NOT NULL,
    base_revision INTEGER NOT NULL,
    new_revision INTEGER NOT NULL,
    before_sha256 TEXT,
    after_sha256 TEXT NOT NULL,
    after_text BLOB NOT NULL,
    rows_json TEXT NOT NULL,
    backup_rel_path TEXT,
    state TEXT NOT NULL DEFAULT 'prepared' CHECK(state IN ('prepared', 'diverged'))
) STRICT;
";

/// v1 -> v2: scene ids on blocks, a stat cache for external-change detection.
const V1_TO_V2: [&str; 3] = [
    "ALTER TABLE block_map ADD COLUMN scene_id TEXT",
    "ALTER TABLE documents ADD COLUMN text_mtime_ns INTEGER NOT NULL DEFAULT 0",
    "CREATE INDEX block_map_scene ON block_map(doc_id, scene_id)",
];

pub fn user_version(conn: &Connection) -> Result<u32> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

/// Run every migration from `from` to [`LATEST`], one transaction per version.
/// `fail_after` aborts after that many statements of a version (tests only).
pub fn migrate(conn: &mut Connection, from: u32, fail_after: Option<usize>) -> Result<()> {
    for to in (from + 1)..=LATEST {
        let steps: Vec<&str> = match to {
            1 => vec![V1],
            2 => V1_TO_V2.to_vec(),
            _ => return Err(Error::Invalid(format!("no migration to schema {to}"))),
        };
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (i, sql) in steps.iter().enumerate() {
            tx.execute_batch(sql)?;
            if fail_after == Some(i + 1) {
                return Err(Error::MigrationFailed { to, step: i + 1 });
            }
        }
        // `user_version` lives in the database header and rolls back with the transaction.
        tx.pragma_update(None, "user_version", to)?;
        tx.commit()?;
    }
    Ok(())
}

/// Consistent copy of the database before it is migrated (DATA-013), flushed to disk.
pub fn backup_before_migration(conn: &Connection, root: &Path, from: u32) -> Result<PathBuf> {
    let dir = root.join("backups").join("db");
    std::fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut dest = dir.join(format!("storycraft.v{from}.{stamp}.sqlite"));
    let mut n = 0;
    while dest.exists() {
        n += 1;
        dest = dir.join(format!("storycraft.v{from}.{stamp}-{n}.sqlite"));
    }
    conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])?;
    fsutil::sync_file(&dest)?;
    fsutil::sync_dir(&dir)?;
    Ok(dest)
}
