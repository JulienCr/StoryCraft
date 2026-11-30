//! SQLite schema and `user_version` migrations (ADR-003 section 9.4 and 9.5).

use std::path::{Path, PathBuf};

use rusqlite::{Connection, TransactionBehavior};

use crate::error::{Error, Result, invalid};

/// One schema version: its statements run in a single transaction, `user_version` set at the end.
#[derive(Clone, Copy, Debug)]
pub struct Migration {
    pub to: u32,
    pub steps: &'static [&'static str],
}

/// Schema v1. Ids are opaque `TEXT`; every table is `STRICT`.
const V1: &[&str] = &[
    "CREATE TABLE documents(
        doc_id TEXT PRIMARY KEY,
        rel_path TEXT NOT NULL UNIQUE COLLATE NOCASE,
        revision INTEGER NOT NULL DEFAULT 0,
        text_sha256 TEXT,
        text_size INTEGER,
        text_mtime_ns INTEGER NOT NULL DEFAULT 0
    ) STRICT",
    "CREATE TABLE block_map(
        doc_id TEXT NOT NULL REFERENCES documents(doc_id),
        ord INTEGER NOT NULL,
        block_id TEXT NOT NULL UNIQUE,
        fingerprint TEXT NOT NULL,
        scene_id TEXT,
        PRIMARY KEY(doc_id, ord)
    ) STRICT, WITHOUT ROWID",
    "CREATE INDEX block_map_scene ON block_map(doc_id, scene_id)",
    // A retired id stays in this table forever; `revived_at_revision` says it is live again (ADR-001 Q9).
    "CREATE TABLE tombstones(
        block_id TEXT PRIMARY KEY,
        doc_id TEXT NOT NULL REFERENCES documents(doc_id),
        last_fingerprint TEXT NOT NULL,
        reason TEXT NOT NULL CHECK(reason IN ('deleted', 'merged_into', 'split_from', 'ambiguous')),
        merged_into TEXT,
        split_from TEXT,
        retired_at_revision INTEGER NOT NULL,
        revived_at_revision INTEGER
    ) STRICT",
    "CREATE TABLE identity_events(
        event_id INTEGER PRIMARY KEY AUTOINCREMENT,
        doc_id TEXT NOT NULL REFERENCES documents(doc_id),
        revision INTEGER NOT NULL,
        kind TEXT NOT NULL,
        block_id TEXT,
        fingerprint TEXT,
        detail_json TEXT NOT NULL
    ) STRICT",
    "CREATE TRIGGER identity_events_append_only BEFORE UPDATE ON identity_events
     BEGIN SELECT RAISE(ABORT, 'identity events are append-only'); END",
    "CREATE TRIGGER identity_events_never_deleted BEFORE DELETE ON identity_events
     BEGIN SELECT RAISE(ABORT, 'identity events are append-only'); END",
    "CREATE TRIGGER tombstones_never_purged BEFORE DELETE ON tombstones
     BEGIN SELECT RAISE(ABORT, 'tombstones are never purged'); END",
    // Only the 'revived' event of this very revision, carrying the tombstone's last fingerprint, lifts a tombstone.
    "CREATE TRIGGER tombstones_revive_needs_matching_event BEFORE UPDATE OF revived_at_revision ON tombstones
     WHEN NEW.revived_at_revision IS NOT NULL AND OLD.revived_at_revision IS NULL
     BEGIN
       SELECT RAISE(ABORT, 'a retired id is revived only by a revived event with the matching fingerprint')
       WHERE NOT EXISTS (
         SELECT 1 FROM identity_events e
         WHERE e.kind = 'revived' AND e.block_id = NEW.block_id AND e.doc_id = NEW.doc_id
           AND e.revision = NEW.revived_at_revision AND e.fingerprint = OLD.last_fingerprint);
     END",
    "CREATE TRIGGER block_map_no_reuse BEFORE INSERT ON block_map
     WHEN EXISTS (SELECT 1 FROM tombstones WHERE block_id = NEW.block_id AND revived_at_revision IS NULL)
     BEGIN SELECT RAISE(ABORT, 'block id was retired and cannot be reused'); END",
    "CREATE TABLE ambiguities(
        doc_id TEXT NOT NULL REFERENCES documents(doc_id),
        seq INTEGER NOT NULL,
        old_block_id TEXT,
        candidates_json TEXT NOT NULL,
        status TEXT NOT NULL CHECK(status IN ('open', 'resolved')),
        PRIMARY KEY(doc_id, seq)
    ) STRICT, WITHOUT ROWID",
    "CREATE TABLE revisions(
        doc_id TEXT NOT NULL REFERENCES documents(doc_id),
        revision INTEGER NOT NULL,
        parent_revision INTEGER,
        save_id TEXT NOT NULL,
        text_sha256 TEXT NOT NULL,
        text_size INTEGER NOT NULL,
        created_at_ms INTEGER NOT NULL,
        side_json TEXT NOT NULL,
        PRIMARY KEY(doc_id, revision)
    ) STRICT, WITHOUT ROWID",
    "CREATE TRIGGER revisions_immutable BEFORE UPDATE ON revisions
     BEGIN SELECT RAISE(ABORT, 'a revision is never rewritten'); END",
    "CREATE TABLE save_journal(
        doc_id TEXT PRIMARY KEY REFERENCES documents(doc_id),
        save_id TEXT NOT NULL,
        base_revision INTEGER NOT NULL,
        new_revision INTEGER NOT NULL,
        created_at_ms INTEGER NOT NULL,
        before_sha256 TEXT,
        after_sha256 TEXT NOT NULL,
        after_text BLOB NOT NULL,
        rows_json TEXT NOT NULL,
        side_json TEXT NOT NULL,
        state TEXT NOT NULL DEFAULT 'prepared' CHECK(state IN ('prepared', 'diverged'))
    ) STRICT",
    "CREATE TABLE side_tables(
        name TEXT PRIMARY KEY,
        class TEXT NOT NULL CHECK(class IN ('author', 'machine', 'derived'))
    ) STRICT",
    "CREATE TABLE side_rows(
        tbl TEXT NOT NULL REFERENCES side_tables(name),
        row_id TEXT NOT NULL,
        value_json TEXT NOT NULL,
        PRIMARY KEY(tbl, row_id)
    ) STRICT, WITHOUT ROWID",
    "CREATE TABLE assets(
        sha256 TEXT PRIMARY KEY,
        size INTEGER NOT NULL,
        mime TEXT NOT NULL,
        original_name TEXT,
        imported_at_ms INTEGER NOT NULL,
        provenance_json TEXT NOT NULL
    ) STRICT",
];

/// Schema v2, additive: the per-block reconciliation signature (SC-005b) and the story bible (SC-013a).
/// Bible rows live in `side_rows` as JSON (typed core fields plus an `extra` object, Q-005), so action
/// patches and undo reach them; the expression indexes keep the relation lookups off a table scan.
const V2: &[&str] = &[
    "ALTER TABLE block_map ADD COLUMN signature TEXT",
    "INSERT INTO side_tables(name, class) VALUES
        ('bible_character', 'author'), ('bible_alias', 'author'), ('bible_location', 'author'),
        ('bible_relation', 'author'), ('bible_fact', 'author')",
    "CREATE INDEX side_rows_subject ON side_rows(tbl, json_extract(value_json, '$.subject.id'))",
    "CREATE INDEX side_rows_from ON side_rows(tbl, json_extract(value_json, '$.from.id'))",
    "CREATE INDEX side_rows_to ON side_rows(tbl, json_extract(value_json, '$.to.id'))",
    "CREATE INDEX side_rows_character ON side_rows(tbl, json_extract(value_json, '$.character_id'))",
];

/// Schema v3, additive: the index of every kept script text (SC-034, ADR-003 amendment 1). The texts
/// themselves live in `versions/<2 hex>/<sha256>`; a row is never deleted and its text identity never changes.
const V3: &[&str] = &[
    "CREATE TABLE script_versions(
        version_id INTEGER PRIMARY KEY AUTOINCREMENT,
        doc_id TEXT NOT NULL REFERENCES documents(doc_id),
        revision INTEGER,
        kind TEXT NOT NULL CHECK(kind IN ('checkpoint', 'manual', 'before_ai', 'before_restore', 'external')),
        label TEXT,
        pinned INTEGER NOT NULL DEFAULT 0 CHECK(pinned IN (0, 1)),
        text_sha256 TEXT NOT NULL CHECK(length(text_sha256) = 64),
        text_size INTEGER NOT NULL CHECK(text_size >= 0),
        codec TEXT NOT NULL,
        taken_at_ms INTEGER NOT NULL,
        origin_json TEXT NOT NULL DEFAULT '{}',
        text_kept INTEGER NOT NULL DEFAULT 1 CHECK(text_kept IN (0, 1))
    ) STRICT",
    // One checkpoint per revision makes the write in transaction B and the index rebuild idempotent.
    "CREATE UNIQUE INDEX script_versions_checkpoint_once ON script_versions(doc_id, revision) WHERE kind = 'checkpoint'",
    "CREATE INDEX script_versions_by_doc ON script_versions(doc_id, version_id)",
    "CREATE INDEX script_versions_by_sha ON script_versions(text_sha256)",
    // REPLACE deletes the row it collides with without firing the DELETE trigger, so a colliding insert is dropped.
    "CREATE TRIGGER script_versions_insert_never_replaces BEFORE INSERT ON script_versions
     WHEN EXISTS (SELECT 1 FROM script_versions WHERE version_id = NEW.version_id)
       OR (NEW.kind = 'checkpoint' AND EXISTS (
         SELECT 1 FROM script_versions WHERE kind = 'checkpoint' AND doc_id = NEW.doc_id AND revision = NEW.revision))
     BEGIN SELECT RAISE(IGNORE); END",
    // Only the label, the pin and `text_kept` may change; no version row can be deleted (retention is decision H2).
    "CREATE TRIGGER script_versions_identity_is_frozen
     BEFORE UPDATE OF rowid, _rowid_, oid, version_id, doc_id, revision, kind, text_sha256, text_size, codec, taken_at_ms, origin_json ON script_versions
     BEGIN SELECT RAISE(ABORT, 'a script version keeps its text identity'); END",
    "CREATE TRIGGER script_versions_never_deleted BEFORE DELETE ON script_versions
     BEGIN SELECT RAISE(ABORT, 'a script version row is never deleted'); END",
];

/// A JSON field of `side_rows.value_json` that schema v2 indexes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexedField {
    SubjectId,
    FromId,
    ToId,
    CharacterId,
}

impl IndexedField {
    fn parts(self) -> (&'static str, &'static str) {
        match self {
            IndexedField::SubjectId => ("side_rows_subject", "json_extract(value_json, '$.subject.id')"),
            IndexedField::FromId => ("side_rows_from", "json_extract(value_json, '$.from.id')"),
            IndexedField::ToId => ("side_rows_to", "json_extract(value_json, '$.to.id')"),
            IndexedField::CharacterId => ("side_rows_character", "json_extract(value_json, '$.character_id')"),
        }
    }

    /// The statement behind `Project::side_rows_by` (`?1` table, `?2` value). The index is forced: without
    /// statistics the planner prefers the primary-key prefix, which scans every row of the table.
    pub fn query_sql(self) -> String {
        let (index, expr) = self.parts();
        format!("SELECT row_id, value_json FROM side_rows INDEXED BY {index} WHERE tbl = ?1 AND {expr} = ?2 ORDER BY row_id")
    }
}

/// Every schema version this build knows, oldest first.
pub const MIGRATIONS: &[Migration] = &[Migration { to: 1, steps: V1 }, Migration { to: 2, steps: V2 }, Migration { to: 3, steps: V3 }];

/// Production schema plus a test-only v4 (additive: a column, a table, an index).
#[cfg(feature = "fault-injection")]
pub const TEST_MIGRATIONS: &[Migration] = &[
    Migration { to: 1, steps: V1 },
    Migration { to: 2, steps: V2 },
    Migration { to: 3, steps: V3 },
    Migration {
        to: 4,
        steps: &[
            "ALTER TABLE documents ADD COLUMN test_label TEXT",
            "CREATE TABLE test_extra(id TEXT PRIMARY KEY, v TEXT) STRICT",
            "CREATE INDEX test_extra_v ON test_extra(v)",
        ],
    },
];

/// Like [`TEST_MIGRATIONS`], but the third statement of v4 fails for real.
#[cfg(feature = "fault-injection")]
pub const BROKEN_TEST_MIGRATIONS: &[Migration] = &[
    Migration { to: 1, steps: V1 },
    Migration { to: 2, steps: V2 },
    Migration { to: 3, steps: V3 },
    Migration {
        to: 4,
        steps: &[
            "ALTER TABLE documents ADD COLUMN test_label TEXT",
            "CREATE TABLE test_extra(id TEXT PRIMARY KEY, v TEXT) STRICT",
            "ALTER TABLE no_such_table ADD COLUMN x TEXT",
        ],
    },
];

/// The schema version the last migration of `migrations` produces.
pub fn latest(migrations: &[Migration]) -> u32 {
    migrations.last().map_or(0, |m| m.to)
}

pub fn user_version(conn: &Connection) -> Result<u32> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

/// Run every migration above `from`, one `IMMEDIATE` transaction per version.
/// `after_statement(to, step)` runs after each statement, still inside the transaction.
pub(crate) fn migrate(
    conn: &mut Connection,
    from: u32,
    migrations: &[Migration],
    after_statement: &mut dyn FnMut(u32, usize) -> Result<()>,
) -> Result<()> {
    for (expected, m) in (from + 1..).zip(migrations.iter().filter(|m| m.to > from)) {
        if m.to != expected {
            return invalid(format!("migration list skips schema {expected}"));
        }
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (i, sql) in m.steps.iter().enumerate() {
            tx.execute_batch(sql).map_err(|e| Error::MigrationFailed { to: m.to, step: i + 1, reason: e.to_string() })?;
            after_statement(m.to, i + 1)?;
        }
        // `user_version` lives in the database header and rolls back with the transaction.
        tx.pragma_update(None, "user_version", m.to)?;
        tx.commit()?;
    }
    Ok(())
}

/// Consistent copy of the database into `dir/<stem>.sqlite`, flushed to disk before it gets its final name.
pub fn backup_database(conn: &Connection, dir: &Path, stem: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let dest = unique_dest(dir, stem);
    let tmp = dest.with_extension(format!("{}.sc-tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy().as_ref()])?;
    publish(&tmp, &dest)?;
    Ok(dest)
}

/// `dir/<stem>.sqlite`, or the first `<stem>-<n>.sqlite` that does not exist yet.
pub(crate) fn unique_dest(dir: &Path, stem: &str) -> PathBuf {
    let mut dest = dir.join(format!("{stem}.sqlite"));
    let mut n = 0;
    while dest.exists() {
        n += 1;
        dest = dir.join(format!("{stem}-{n}.sqlite"));
    }
    dest
}

/// Flush `tmp` to disk, then give it its final name and flush the directory entry.
pub(crate) fn publish(tmp: &Path, dest: &Path) -> Result<()> {
    std::fs::OpenOptions::new().write(true).open(tmp)?.sync_all()?;
    std::fs::rename(tmp, dest)?;
    if let Some(dir) = dest.parent() {
        let _ = storycraft_fs::sync_dir(dir);
    }
    Ok(())
}
