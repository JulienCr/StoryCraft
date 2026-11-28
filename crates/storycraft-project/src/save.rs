//! The multi-store save: redo journal in SQLite, atomic file replace, idempotent completion.
//!
//! The commit point is the journal row, which carries the full new text, identity rows and side
//! effects: recovery never trusts a temporary file, it rewrites the document from the journal.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use storycraft_fs::{atomic_write, sha256_hex, sync_dir};

use crate::error::{Error, Result, invalid};
use crate::fault::{Step, reach};
use crate::identity::{self, IdentityRows};
use crate::project::Project;
use crate::side::{self, DerivedRow, SideEffects, SidePatch};
use crate::versions;

/// What one save carries: the new bytes of the document and every store effect that must land with them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SaveRequest {
    /// The exact bytes of the new file (BOM, line endings and encoding included).
    #[serde(skip)]
    pub text: Vec<u8>,
    pub identity: IdentityRows,
    /// Net author edits since the last checkpoint (ADR-004 `pending`) and recomputed rows.
    pub side: SideEffects,
}

impl SaveRequest {
    pub fn new(text: impl Into<Vec<u8>>, identity: IdentityRows) -> SaveRequest {
        SaveRequest { text: text.into(), identity, side: SideEffects::default() }
    }

    pub fn with_patches(mut self, patches: Vec<SidePatch>) -> SaveRequest {
        self.side.patches = patches;
        self
    }

    pub fn with_derived(mut self, derived: Vec<DerivedRow>) -> SaveRequest {
        self.side.derived = derived;
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct SaveOptions {
    /// Keep the previous text under `backups/texts/` before replacing it (rotating copy, ADR-003 section 13).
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryAction {
    /// The file was already the new version: only the database was behind.
    Finished,
    /// The file was still the old version: rewritten from the journal.
    Redone,
    /// The file (or a side row) matches neither side of the pending save: left alone, journal kept.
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

/// The record B writes for each saved revision: what a later undo-after-save is computed against.
#[derive(Clone, Debug, PartialEq)]
pub struct RevisionRecord {
    pub revision: i64,
    pub parent_revision: Option<i64>,
    pub save_id: String,
    pub text_sha256: String,
    pub text_size: u64,
    pub created_at_ms: i64,
    pub side: SideEffects,
}

pub(crate) struct DocRow {
    pub(crate) rel_path: String,
    pub(crate) revision: i64,
    pub(crate) sha: Option<String>,
    pub(crate) size: Option<i64>,
    pub(crate) mtime_ns: i64,
}

pub(crate) struct Journal {
    pub(crate) doc_id: String,
    pub(crate) rel_path: String,
    pub(crate) save_id: String,
    pub(crate) base_revision: i64,
    pub(crate) new_revision: i64,
    pub(crate) created_at_ms: i64,
    pub(crate) before: Option<String>,
    pub(crate) after: String,
    pub(crate) text: Vec<u8>,
    pub(crate) rows: IdentityRows,
    pub(crate) side: SideEffects,
}

/// Stable name: one pristine original per document.
pub fn pristine_rel(doc_id: &str) -> String {
    format!("backups/pristine/{doc_id}/original.fountain")
}

static SAVE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn new_save_id() -> String {
    format!("{:013x}-{:x}-{:x}", crate::now_ms(), std::process::id(), SAVE_COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// `create_dir_all` that also syncs the parent of each directory it creates; `atomic_write` only syncs the last one.
pub(crate) fn create_dir_all_durable(dir: &Path) -> std::io::Result<()> {
    let mut missing = Vec::new();
    let mut cur = Some(dir);
    while let Some(d) = cur.filter(|d| !d.exists()) {
        missing.push(d);
        cur = d.parent();
    }
    fs::create_dir_all(dir)?;
    for d in missing.iter().rev() {
        if let Some(parent) = d.parent() {
            sync_dir(parent)?;
        }
    }
    Ok(())
}

pub(crate) fn mtime_ns(md: &fs::Metadata) -> i64 {
    md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i64)
}

pub(crate) fn hash_file(path: &Path) -> std::io::Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(sha256_hex(&bytes))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl Project {
    /// Save `req` as revision `base_revision + 1` of `doc_id`, atomically across the file and the database.
    pub fn save(&mut self, doc_id: &str, base_revision: i64, req: &SaveRequest, opts: &SaveOptions) -> Result<SaveOutcome> {
        self.ensure_writable()?;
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
        let side_json = self.check_request(doc_id, req)?;
        reach(&mut self.fault, Step::Validated)?;

        let target = self.root.join(&doc.rel_path);
        let after = sha256_hex(&req.text);
        let save_id = new_save_id();
        self.write_backups(doc_id, &doc, &target, &save_id, opts)?;
        reach(&mut self.fault, Step::BackupWritten)?;

        let created_at_ms = crate::now_ms();
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO save_journal(doc_id, save_id, base_revision, new_revision, created_at_ms, before_sha256, after_sha256, after_text, rows_json, side_json) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![doc_id, save_id, base_revision, base_revision + 1, created_at_ms, doc.sha, after, req.text, serde_json::to_string(&req.identity)?, side_json],
        )?;
        reach(&mut self.fault, Step::JournalBeforeCommit)?;
        tx.commit()?;
        reach(&mut self.fault, Step::JournalCommitted)?;

        let journal = Journal {
            doc_id: doc_id.into(),
            rel_path: doc.rel_path,
            save_id,
            base_revision,
            new_revision: base_revision + 1,
            created_at_ms,
            before: doc.sha,
            after: after.clone(),
            text: req.text.clone(),
            rows: req.identity.clone(),
            side: req.side.clone(),
        };
        self.complete(&journal)?;
        if let Some(dir) = &self.autosave_dir {
            let _ = fs::remove_file(crate::autosave::path(dir, self.project_id(), doc_id));
        }
        Ok(SaveOutcome { revision: base_revision + 1, text_sha256: after })
    }

    /// Size caps, identity guards (X6) and side-row checks, all before anything is written. Returns `side_json`.
    fn check_request(&self, doc_id: &str, req: &SaveRequest) -> Result<String> {
        let limits = self.limits;
        if req.text.len() > limits.max_text_bytes {
            return Err(Error::TooLarge { what: "document text", size: req.text.len() as u64, max: limits.max_text_bytes as u64 });
        }
        let rows = req.side.patches.len() + req.side.derived.len();
        if rows > limits.max_side_rows {
            return Err(Error::TooLarge { what: "side rows", size: rows as u64, max: limits.max_side_rows as u64 });
        }
        let side_json = serde_json::to_string(&req.side)?;
        if side_json.len() > limits.max_side_bytes {
            return Err(Error::TooLarge { what: "side_json", size: side_json.len() as u64, max: limits.max_side_bytes as u64 });
        }
        // One read transaction: in autocommit every lookup re-locks the file (about 30 us each on Windows).
        let _read = self.conn.unchecked_transaction()?;
        identity::validate(&self.conn, doc_id, &req.identity, limits.max_blocks)?;
        side::validate(&self.conn, &req.side)?;
        side::run_patches(&self.conn, &req.side.patches, false)?;
        Ok(side_json)
    }

    fn write_backups(&self, doc_id: &str, doc: &DocRow, target: &Path, save_id: &str, opts: &SaveOptions) -> Result<()> {
        if doc.sha.is_none() {
            return Ok(());
        }
        if opts.backup_before {
            let dest = self.root.join(format!("backups/texts/{doc_id}/{:010}-{save_id}.fountain", doc.revision));
            if let Some(dir) = dest.parent() {
                create_dir_all_durable(dir)?;
            }
            atomic_write(&dest, &fs::read(target)?)?;
        }
        if opts.keep_pristine {
            let dest = self.root.join(pristine_rel(doc_id));
            if !dest.exists() {
                if let Some(dir) = dest.parent() {
                    create_dir_all_durable(dir)?;
                }
                atomic_write(&dest, &fs::read(target)?)?;
            }
        }
        Ok(())
    }

    /// Bring every document back to a consistent state after a crash. Idempotent; the first write
    /// of a session can only follow it (ADR-003 section 16).
    pub fn recover(&mut self) -> Result<RecoveryReport> {
        if self.read_only {
            return Err(Error::ReadOnlyProject);
        }
        let mut report = RecoveryReport::default();
        let ids: Vec<String> = {
            let mut stmt = self.conn.prepare("SELECT doc_id FROM save_journal ORDER BY doc_id")?;
            stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?
        };
        for id in ids {
            let Some(journal) = self.journal_for(&id)? else { continue };
            let observed = hash_file(&self.root.join(&journal.rel_path))?;
            let kind = if observed.as_deref() == Some(journal.after.as_str()) { RecoveryAction::Finished } else { RecoveryAction::Redone };
            match self.complete(&journal) {
                Ok(()) => report.actions.push((id, kind)),
                Err(Error::Diverged { .. } | Error::ExternalChange { .. }) => report.actions.push((id, RecoveryAction::Diverged)),
                Err(e) => return Err(e),
            }
        }
        report.swept_temp_files = sweep_temp_files(&self.root);
        let docs: Vec<String> = {
            let mut stmt = self.conn.prepare("SELECT doc_id FROM documents WHERE doc_id NOT IN (SELECT doc_id FROM save_journal)")?;
            stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?
        };
        for id in docs {
            if matches!(self.external_state(&id)?, ExternalState::Modified { .. }) {
                report.external_changes.push(id);
            }
        }
        self.recovered = true;
        Ok(report)
    }

    /// Delete the pristine copy once the author confirmed the lossy save or the session ended cleanly.
    pub fn discard_pristine(&self, doc_id: &str) -> Result<bool> {
        self.ensure_writable()?;
        crate::ids::validate_id("document id", doc_id)?;
        match fs::remove_file(self.root.join(pristine_rel(doc_id))) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// Every saved revision of a document, oldest first. Revisions are never rewritten or renumbered.
    pub fn revisions(&self, doc_id: &str) -> Result<Vec<RevisionRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT revision, parent_revision, save_id, text_sha256, text_size, created_at_ms, side_json              FROM revisions WHERE doc_id = ?1 ORDER BY revision",
        )?;
        let rows = stmt
            .query_map([doc_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)?, r.get(5)?, r.get::<_, String>(6)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(revision, parent_revision, save_id, text_sha256, size, created_at_ms, side)| {
                Ok(RevisionRecord {
                    revision,
                    parent_revision,
                    save_id,
                    text_sha256,
                    text_size: size as u64,
                    created_at_ms,
                    side: serde_json::from_str(&side)?,
                })
            })
            .collect()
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
    fn complete(&mut self, j: &Journal) -> Result<()> {
        // Refuse before touching the file: a refused side row must not leave a new text behind.
        match side::run_patches(&self.conn, &j.side.patches, false) {
            Err(Error::SideConflict { .. }) => return self.mark_diverged(j),
            other => other?,
        }
        let target = self.root.join(&j.rel_path);
        let observed = hash_file(&target)?;
        if observed.as_deref() == Some(j.after.as_str()) {
            // Already the new bytes: after a crash the rename may not be durable yet. Identical text was never renamed.
            if j.before.as_deref() != Some(j.after.as_str()) {
                let _ = sync_dir(target.parent().unwrap_or(Path::new(".")));
            }
        } else if observed == j.before {
            if let Some(dir) = target.parent() {
                create_dir_all_durable(dir)?;
            }
            match self.write_document(&target, &j.text, j.before.as_deref()) {
                Err(e @ Error::ExternalChange { .. }) => {
                    self.set_diverged(j)?;
                    return Err(e);
                }
                other => other?,
            }
            reach(&mut self.fault, Step::DirSynced)?;
        } else {
            return self.mark_diverged(j);
        }
        // Stat first, then hash: the cached mtime belongs to our bytes or is dropped (ADR-003 section 12).
        let md = fs::metadata(&target)?;
        let ours = md.len() == j.text.len() as u64 && hash_file(&target)?.as_deref() == Some(j.after.as_str());
        let (size, mtime) = (md.len() as i64, if ours { mtime_ns(&md) } else { 0 });

        // The text this save made current is kept before B names it; a replay writes it again if the crash took it.
        let text_changed = j.before.as_deref() != Some(j.after.as_str());
        if text_changed {
            versions::write_blob(&self.root, &j.after, &j.text, self.limits.max_text_bytes)?;
        }
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let n = tx.execute(
            "UPDATE documents SET revision = ?1, text_sha256 = ?2, text_size = ?3, text_mtime_ns = ?4 WHERE doc_id = ?5 AND revision = ?6",
            params![j.new_revision, j.after, size, mtime, j.doc_id, j.base_revision],
        )?;
        if n != 1 {
            return invalid("journal base revision does not match the document");
        }
        identity::apply(&tx, &j.doc_id, j.new_revision, &j.rows)?;
        side::run_patches(&tx, &j.side.patches, true)?;
        side::apply_derived(&tx, &j.side.derived)?;
        tx.execute(
            "INSERT INTO revisions(doc_id, revision, parent_revision, save_id, text_sha256, text_size, created_at_ms, side_json) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                j.doc_id,
                j.new_revision,
                (j.base_revision > 0).then_some(j.base_revision),
                j.save_id,
                j.after,
                j.text.len() as i64,
                j.created_at_ms,
                serde_json::to_string(&j.side)?
            ],
        )?;
        if text_changed {
            versions::insert_checkpoint(&tx, &j.doc_id, j.new_revision, &j.after, j.text.len(), j.created_at_ms)?;
        }
        tx.execute("DELETE FROM save_journal WHERE doc_id = ?1 AND save_id = ?2", params![j.doc_id, j.save_id])?;
        reach(&mut self.fault, Step::BeforeCommit)?;
        tx.commit()?;
        reach(&mut self.fault, Step::Committed)
    }

    /// `atomic_write_with` of the document. The last check re-hashes the target after the temporary is
    /// flushed and refuses to replace a file that is no longer `before` (ADR-003 section 10.2 step 4).
    fn write_document(&mut self, target: &Path, bytes: &[u8], before: Option<&str>) -> Result<()> {
        #[cfg(feature = "fault-injection")]
        let armed = crate::fault_fs::arm(&self.fault, target);
        #[cfg(feature = "fault-injection")]
        let pause = self.replace_hook.take();
        let changed: std::cell::RefCell<Option<Option<String>>> = std::cell::RefCell::new(None);
        let result = storycraft_fs::atomic_write_with(target, bytes, || {
            #[cfg(feature = "fault-injection")]
            if let Some(hook) = pause {
                hook();
            }
            let io = |source| storycraft_fs::WriteError::Io { path: target.to_path_buf(), source };
            let found = hash_file(target).map_err(io)?;
            if found.as_deref() != before {
                *changed.borrow_mut() = Some(found);
                return Err(io(std::io::Error::other("the target changed since it was read")));
            }
            Ok(())
        });
        if let Some(found) = changed.into_inner() {
            return Err(Error::ExternalChange { expected: before.map(str::to_string), found });
        }
        #[cfg(feature = "fault-injection")]
        if let Some(armed) = armed
            && let Err(storycraft_fs::WriteError::Io { source, .. }) = &result
            && source.to_string().starts_with("injected crash")
        {
            self.fault = None;
            return armed.fire();
        }
        Ok(result?)
    }

    fn set_diverged(&self, j: &Journal) -> Result<()> {
        self.conn.execute("UPDATE save_journal SET state = 'diverged' WHERE doc_id = ?1", [&j.doc_id])?;
        Ok(())
    }

    fn mark_diverged(&mut self, j: &Journal) -> Result<()> {
        self.set_diverged(j)?;
        Err(Error::Diverged { doc_id: j.doc_id.clone() })
    }

    pub(crate) fn doc_row(&self, doc_id: &str) -> Result<DocRow> {
        self.conn
            .query_row("SELECT rel_path, revision, text_sha256, text_size, text_mtime_ns FROM documents WHERE doc_id = ?1", [doc_id], |r| {
                Ok(DocRow { rel_path: r.get(0)?, revision: r.get(1)?, sha: r.get(2)?, size: r.get(3)?, mtime_ns: r.get(4)? })
            })
            .optional()?
            .ok_or_else(|| Error::UnknownDocument(doc_id.into()))
    }

    /// The identity rows of the journaled save of `doc_id`, as they were built when it was journaled; `None` without a journal.
    /// Read before the journal is given up: they are the ids of the journaled text.
    pub fn pending_identity_rows(&self, doc_id: &str) -> Result<Option<IdentityRows>> {
        Ok(self.journal_for(doc_id)?.map(|j| j.rows))
    }

    pub(crate) fn journal_for(&self, doc_id: &str) -> Result<Option<Journal>> {
        let row = self
            .conn
            .query_row(
                "SELECT j.save_id, j.base_revision, j.new_revision, j.created_at_ms, j.before_sha256, j.after_sha256, j.after_text, \
                 j.rows_json, j.side_json, d.rel_path FROM save_journal j JOIN documents d USING(doc_id) WHERE j.doc_id = ?1",
                [doc_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                        r.get(9)?,
                    ))
                },
            )
            .optional()?;
        let Some((save_id, base_revision, new_revision, created_at_ms, before, after, text, rows_json, side_json, rel_path)) = row else {
            return Ok(None);
        };
        Ok(Some(Journal {
            doc_id: doc_id.into(),
            rel_path,
            save_id,
            base_revision,
            new_revision,
            created_at_ms,
            before,
            after,
            text,
            rows: serde_json::from_str(&rows_json)?,
            side: serde_json::from_str(&side_json)?,
        }))
    }
}

/// Remove leftover `*.sc-tmp` files anywhere in the package (a killed process leaves its temporaries).
fn sweep_temp_files(dir: &Path) -> usize {
    let mut swept = 0;
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    for e in entries.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            swept += sweep_temp_files(&e.path());
        } else if e.file_name().to_string_lossy().ends_with(".sc-tmp") && fs::remove_file(e.path()).is_ok() {
            swept += 1;
        }
    }
    swept
}
