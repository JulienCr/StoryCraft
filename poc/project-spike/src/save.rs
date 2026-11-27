//! The multi-store save: redo journal in SQLite, atomic file replace, idempotent completion.
//!
//! Commit point is the journal row (it carries the full new text), so recovery never trusts a
//! temporary file: it rewrites the Fountain file from the journal when the file is still the old one.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::fsutil::{hash_file, is_busy, replace_durable, sha256_hex, sync_dir, sync_file, write_temp};
use crate::project::Project;
use crate::{Error, Result, atomic_write};

/// A point of the save protocol where a crash can be injected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Validated,
    BackupWritten,
    JournalBeforeCommit,
    JournalCommitted,
    TempWritten,
    TempSynced,
    Renamed,
    DirSynced,
    BeforeCommit,
    Committed,
}

impl Step {
    pub const ALL: [Step; 10] = [
        Step::Validated,
        Step::BackupWritten,
        Step::JournalBeforeCommit,
        Step::JournalCommitted,
        Step::TempWritten,
        Step::TempSynced,
        Step::Renamed,
        Step::DirSynced,
        Step::BeforeCommit,
        Step::Committed,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Step::Validated => "validated",
            Step::BackupWritten => "backup-written",
            Step::JournalBeforeCommit => "journal-before-commit",
            Step::JournalCommitted => "journal-committed",
            Step::TempWritten => "temp-written",
            Step::TempSynced => "temp-synced",
            Step::Renamed => "renamed",
            Step::DirSynced => "dir-synced",
            Step::BeforeCommit => "before-commit",
            Step::Committed => "committed",
        }
    }

    pub fn from_name(s: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|st| st.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultMode {
    /// Return `Error::Injected`; the caller drops the project (rollback of any open transaction).
    Error,
    /// `process::abort()`: the real thing, used from a child process.
    Abort,
}

#[derive(Clone, Copy, Debug)]
pub struct Fault {
    pub at: Step,
    pub mode: FaultMode,
}

#[derive(Clone, Debug, Default)]
pub struct SaveOptions {
    pub fault: Option<Fault>,
    /// Keep the previous text under `backups/texts/` before replacing it (lossy normalisation, ADR-002).
    pub backup_before: bool,
    /// Keep the original under `backups/pristine/<doc_id>/` before a lossy fallback write (ADR-002 7.3).
    /// Outside rotation, never overwritten by a later save, removed only by `discard_pristine`.
    pub keep_pristine: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SaveOutcome {
    pub revision: i64,
    pub text_sha256: String,
}

/// One entry of the persisted order: opaque ids, opaque fingerprint (ADR-001 decides both).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRow {
    pub block_id: String,
    pub fingerprint: String,
    pub scene_id: Option<String>,
}

/// A retired id; never reusable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tombstone {
    pub block_id: String,
    pub merged_into: Option<String>,
}

/// The identity side of a save: the full ordered mapping plus the ids retired in this revision.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityRows {
    pub blocks: Vec<BlockRow>,
    pub tombstones: Vec<Tombstone>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryAction {
    /// The file was already the new version: only the database was behind.
    Finished,
    /// The file was still the old version: rewritten from the journal.
    Redone,
    /// The file is neither: left alone, journal kept for the user to arbitrate.
    Diverged,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    pub actions: Vec<(String, RecoveryAction)>,
    pub swept_temp_files: usize,
    /// Documents whose file changed outside StoryCraft (hash differs from the database).
    pub external_changes: Vec<String>,
}

/// A journaled save that has not been applied yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingSave {
    /// `prepared`, or `diverged` once recovery found the file matching neither side.
    pub state: String,
    pub new_revision: i64,
    pub after_text: Vec<u8>,
}

/// File versus what the database last saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalState {
    Unchanged,
    /// Size or mtime moved but the content hash did not.
    TouchedOnly,
    Modified {
        found: Option<String>,
    },
}

struct DocRow {
    rel_path: String,
    revision: i64,
    sha: Option<String>,
    size: Option<i64>,
    mtime_ns: i64,
}

struct Journal {
    doc_id: String,
    rel_path: String,
    save_id: String,
    base_revision: i64,
    new_revision: i64,
    before: Option<String>,
    after: String,
    text: Vec<u8>,
    rows: IdentityRows,
}

/// Stable name: one pristine original per document.
pub fn pristine_rel(doc_id: &str) -> String {
    format!("backups/pristine/{doc_id}/original.fountain")
}

static SAVE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn fire(fault: Option<Fault>, step: Step) -> Result<()> {
    match fault {
        Some(f) if f.at == step => match f.mode {
            FaultMode::Error => Err(Error::Injected(step)),
            FaultMode::Abort => std::process::abort(),
        },
        _ => Ok(()),
    }
}

fn mtime_ns(md: &fs::Metadata) -> i64 {
    md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i64)
}

impl Project {
    /// Save `new_text` and `rows` as revision `base_revision + 1`, atomically across both stores.
    pub fn save(&mut self, doc_id: &str, base_revision: i64, new_text: &[u8], rows: &IdentityRows, opts: &SaveOptions) -> Result<SaveOutcome> {
        let doc = self.doc_row(doc_id)?;
        if self.journal_for(doc_id)?.is_some() {
            return Err(Error::PendingRecovery);
        }
        if doc.revision != base_revision {
            return Err(Error::StaleBase { expected: base_revision, found: doc.revision });
        }
        if let ExternalState::Modified { found } = self.external_state(doc_id)? {
            return Err(Error::ExternalChange { expected: doc.sha, found });
        }
        self.validate_rows(doc_id, rows)?;
        fire(opts.fault, Step::Validated)?;

        let target = self.root.join(&doc.rel_path);
        let after = sha256_hex(new_text);
        let save_id = format!(
            "{:x}-{:x}-{:x}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()),
            std::process::id(),
            SAVE_COUNTER.fetch_add(1, Ordering::Relaxed)
        );

        let mut backup_rel = None;
        if opts.backup_before && doc.sha.is_some() {
            let rel = format!("backups/texts/{doc_id}/{:010}-{save_id}.fountain", doc.revision);
            let dest = self.root.join(&rel);
            if let Some(dir) = dest.parent() {
                fs::create_dir_all(dir)?;
            }
            atomic_write(&dest, &fs::read(&target)?)?;
            backup_rel = Some(rel);
        }
        if opts.keep_pristine && doc.sha.is_some() {
            let rel = pristine_rel(doc_id);
            let dest = self.root.join(&rel);
            if !dest.exists() {
                if let Some(dir) = dest.parent() {
                    fs::create_dir_all(dir)?;
                }
                atomic_write(&dest, &fs::read(&target)?)?;
            }
            backup_rel = Some(rel);
        }
        fire(opts.fault, Step::BackupWritten)?;

        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO save_journal(doc_id, save_id, base_revision, new_revision, before_sha256, after_sha256, after_text, rows_json, backup_rel_path) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![doc_id, save_id, base_revision, base_revision + 1, doc.sha, after, new_text, serde_json::to_string(rows)?, backup_rel],
        )?;
        fire(opts.fault, Step::JournalBeforeCommit)?;
        tx.commit()?;
        fire(opts.fault, Step::JournalCommitted)?;

        let journal = Journal {
            doc_id: doc_id.into(),
            rel_path: doc.rel_path,
            save_id,
            base_revision,
            new_revision: base_revision + 1,
            before: doc.sha,
            after: after.clone(),
            text: new_text.to_vec(),
            rows: rows.clone(),
        };
        self.complete(&journal, opts.fault)?;
        Ok(SaveOutcome { revision: base_revision + 1, text_sha256: after })
    }

    /// Bring every document back to a consistent state after a crash. Idempotent.
    pub fn recover(&mut self) -> Result<RecoveryReport> {
        let mut report = RecoveryReport::default();
        let ids: Vec<String> = {
            let mut stmt = self.conn.prepare("SELECT doc_id FROM save_journal ORDER BY doc_id")?;
            stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?
        };
        for id in ids {
            let Some(journal) = self.journal_for(&id)? else { continue };
            let observed = hash_file(&self.root.join(&journal.rel_path))?;
            let kind = if observed.as_deref() == Some(journal.after.as_str()) { RecoveryAction::Finished } else { RecoveryAction::Redone };
            match self.complete(&journal, None) {
                Ok(()) => report.actions.push((id, kind)),
                Err(Error::Diverged { .. }) => report.actions.push((id, RecoveryAction::Diverged)),
                Err(e) => return Err(e),
            }
        }
        report.swept_temp_files = self.sweep_temp_files()?;
        let docs: Vec<String> = {
            let mut stmt = self.conn.prepare("SELECT doc_id FROM documents WHERE doc_id NOT IN (SELECT doc_id FROM save_journal)")?;
            stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?
        };
        for id in docs {
            if matches!(self.external_state(&id)?, ExternalState::Modified { .. }) {
                report.external_changes.push(id);
            }
        }
        Ok(report)
    }

    /// Delete the pristine copy once the author confirmed the lossy save or the session ended cleanly.
    pub fn discard_pristine(&self, doc_id: &str) -> Result<bool> {
        match fs::remove_file(self.root.join(pristine_rel(doc_id))) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// The journal row of a document, if a save is waiting for recovery.
    pub fn pending_save(&self, doc_id: &str) -> Result<Option<PendingSave>> {
        Ok(self
            .conn
            .query_row("SELECT state, new_revision, after_text FROM save_journal WHERE doc_id = ?1", [doc_id], |r| {
                Ok(PendingSave { state: r.get(0)?, new_revision: r.get(1)?, after_text: r.get(2)? })
            })
            .optional()?)
    }

    /// Compare the file with the database: stat first, hash only when the stat moved (DATA-032 hook).
    pub fn external_state(&self, doc_id: &str) -> Result<ExternalState> {
        let doc = self.doc_row(doc_id)?;
        let path = self.root.join(&doc.rel_path);
        let md = match fs::metadata(&path) {
            Ok(md) => md,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(if doc.sha.is_none() { ExternalState::Unchanged } else { ExternalState::Modified { found: None } });
            }
            Err(e) => return Err(e.into()),
        };
        if doc.sha.is_some() && doc.mtime_ns != 0 && Some(md.len() as i64) == doc.size && mtime_ns(&md) == doc.mtime_ns {
            return Ok(ExternalState::Unchanged);
        }
        let found = hash_file(&path)?;
        if found == doc.sha { Ok(ExternalState::TouchedOnly) } else { Ok(ExternalState::Modified { found }) }
    }

    /// Redo the write steps still missing, then apply the database side and clear the journal in one transaction.
    fn complete(&mut self, j: &Journal, fault: Option<Fault>) -> Result<()> {
        let target = self.root.join(&j.rel_path);
        let parent = target.parent().map(Path::to_path_buf);
        let observed = hash_file(&target)?;
        let (size, mtime);
        if observed.as_deref() == Some(j.after.as_str()) {
            let md = fs::metadata(&target)?;
            (size, mtime) = (md.len() as i64, mtime_ns(&md));
            if let Some(dir) = &parent {
                sync_dir(dir)?;
            }
        } else if observed == j.before {
            let name = target.file_name().and_then(|n| n.to_str()).unwrap_or("doc");
            let tmp = target.with_file_name(format!("{name}.{}.sc-tmp", j.save_id));
            write_temp(&tmp, &j.text)?;
            fire(fault, Step::TempWritten)?;
            sync_file(&tmp)?;
            fire(fault, Step::TempSynced)?;
            let md = fs::metadata(&tmp)?;
            (size, mtime) = (md.len() as i64, mtime_ns(&md));
            if hash_file(&target)? != j.before {
                let _ = fs::remove_file(&tmp);
                return self.mark_diverged(j);
            }
            if let Err(e) = replace_durable(&tmp, &target) {
                let _ = fs::remove_file(&tmp);
                // The journal stays: `recover` (or the next attempt after the other program lets go) finishes the save.
                return Err(if is_busy(&e) { Error::TargetBusy { path: j.rel_path.clone() } } else { e.into() });
            }
            fire(fault, Step::Renamed)?;
            if let Some(dir) = &parent {
                sync_dir(dir)?;
            }
            fire(fault, Step::DirSynced)?;
        } else {
            return self.mark_diverged(j);
        }

        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let n = tx.execute(
            "UPDATE documents SET revision = ?1, text_sha256 = ?2, text_size = ?3, text_mtime_ns = ?4 WHERE doc_id = ?5 AND revision = ?6",
            params![j.new_revision, j.after, size, mtime, j.doc_id, j.base_revision],
        )?;
        if n != 1 {
            return Err(Error::Invalid("journal base revision does not match the document".into()));
        }
        tx.execute("DELETE FROM block_map WHERE doc_id = ?1", [&j.doc_id])?;
        for t in &j.rows.tombstones {
            tx.execute(
                "INSERT INTO tombstones(block_id, doc_id, retired_at_revision, merged_into) VALUES (?1, ?2, ?3, ?4)",
                params![t.block_id, j.doc_id, j.new_revision, t.merged_into],
            )?;
        }
        for (ord, b) in j.rows.blocks.iter().enumerate() {
            tx.execute(
                "INSERT INTO block_map(doc_id, ord, block_id, fingerprint, scene_id) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![j.doc_id, ord as i64, b.block_id, b.fingerprint, b.scene_id],
            )?;
        }
        tx.execute("DELETE FROM save_journal WHERE doc_id = ?1 AND save_id = ?2", params![j.doc_id, j.save_id])?;
        fire(fault, Step::BeforeCommit)?;
        tx.commit()?;
        fire(fault, Step::Committed)?;
        Ok(())
    }

    fn mark_diverged(&mut self, j: &Journal) -> Result<()> {
        self.conn.execute("UPDATE save_journal SET state = 'diverged' WHERE doc_id = ?1", [&j.doc_id])?;
        Err(Error::Diverged { doc_id: j.doc_id.clone() })
    }

    fn doc_row(&self, doc_id: &str) -> Result<DocRow> {
        self.conn
            .query_row("SELECT rel_path, revision, text_sha256, text_size, text_mtime_ns FROM documents WHERE doc_id = ?1", [doc_id], |r| {
                Ok(DocRow { rel_path: r.get(0)?, revision: r.get(1)?, sha: r.get(2)?, size: r.get(3)?, mtime_ns: r.get(4)? })
            })
            .optional()?
            .ok_or_else(|| Error::UnknownDocument(doc_id.into()))
    }

    fn journal_for(&self, doc_id: &str) -> Result<Option<Journal>> {
        let row = self
            .conn
            .query_row(
                "SELECT j.save_id, j.base_revision, j.new_revision, j.before_sha256, j.after_sha256, j.after_text, j.rows_json, d.rel_path \
                 FROM save_journal j JOIN documents d USING(doc_id) WHERE j.doc_id = ?1",
                [doc_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get::<_, String>(6)?, r.get(7)?)),
            )
            .optional()?;
        let Some((save_id, base_revision, new_revision, before, after, text, rows_json, rel_path)) = row else { return Ok(None) };
        Ok(Some(Journal {
            doc_id: doc_id.into(),
            rel_path,
            save_id,
            base_revision,
            new_revision,
            before,
            after,
            text,
            rows: serde_json::from_str(&rows_json)?,
        }))
    }

    /// Store-level guards (DATA-003/020): no duplicate id, no reuse of a retired id, no id silently dropped.
    fn validate_rows(&self, doc_id: &str, rows: &IdentityRows) -> Result<()> {
        let bad = |m: String| Err(Error::Invalid(m));
        // One read transaction: in autocommit every lookup re-locks the file (about 30 us each on Windows).
        let _read = self.conn.unchecked_transaction()?;
        let mut seen = HashSet::new();
        for b in &rows.blocks {
            if !seen.insert(b.block_id.as_str()) {
                return bad(format!("duplicate block id {}", b.block_id));
            }
        }
        let new_tombs: HashSet<&str> = rows.tombstones.iter().map(|t| t.block_id.as_str()).collect();
        let mut live = self.conn.prepare("SELECT 1 FROM block_map WHERE doc_id = ?1 AND block_id = ?2")?;
        let mut seen_tombs = HashSet::new();
        for t in &rows.tombstones {
            if !seen_tombs.insert(t.block_id.as_str()) {
                return bad(format!("duplicate tombstone for block id {}", t.block_id));
            }
            // Only a live id can be retired; anything else would fail in transaction B and poison the journal.
            if !live.exists([doc_id, t.block_id.as_str()])? {
                return bad(format!("block id {} is not live in this document and cannot be retired", t.block_id));
            }
            if seen.contains(t.block_id.as_str()) {
                return bad(format!("block id {} is both live and retired", t.block_id));
            }
        }
        let mut retired = self.conn.prepare("SELECT 1 FROM tombstones WHERE block_id = ?1")?;
        let mut owner = self.conn.prepare("SELECT doc_id FROM block_map WHERE block_id = ?1")?;
        for b in &rows.blocks {
            if retired.exists([&b.block_id])? {
                return bad(format!("block id {} was retired and cannot be reused", b.block_id));
            }
            if let Some(other) = owner.query_row([&b.block_id], |r| r.get::<_, String>(0)).optional()?
                && other != doc_id
            {
                return bad(format!("block id {} belongs to document {other}", b.block_id));
            }
        }
        let mut current = self.conn.prepare("SELECT block_id FROM block_map WHERE doc_id = ?1")?;
        let before: Vec<String> = current.query_map([doc_id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
        for id in before {
            if !seen.contains(id.as_str()) && !new_tombs.contains(id.as_str()) {
                return bad(format!("block id {id} disappeared without a tombstone"));
            }
        }
        Ok(())
    }

    /// Remove leftover `*.sc-tmp` files from the directories the package writes to.
    fn sweep_temp_files(&self) -> Result<usize> {
        let mut dirs = vec![self.root.clone(), self.root.join("backups").join("db"), self.root.join("backups").join("texts")];
        let mut stmt = self.conn.prepare("SELECT doc_id, rel_path FROM documents")?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (id, rel) = row?;
            dirs.push(self.root.join("backups").join("texts").join(id));
            if let Some(dir) = self.root.join(rel).parent() {
                dirs.push(dir.to_path_buf());
            }
        }
        let mut swept = 0;
        for dir in dirs {
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().ends_with(".sc-tmp") && fs::remove_file(e.path()).is_ok() {
                    swept += 1;
                }
            }
        }
        Ok(swept)
    }
}
