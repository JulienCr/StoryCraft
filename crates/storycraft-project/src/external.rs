//! Taking the file on disk as the new baseline (DATA-032): after an external edit, or when the
//! author gives up a diverged journal. Both keep what they displace under `backups/`.

use std::fs;
use std::path::PathBuf;

use rusqlite::{TransactionBehavior, params};
use storycraft_fs::{atomic_write, sha256_hex};

use crate::error::{Error, Result};
use crate::ids::validate_id;
use crate::project::Project;
use crate::save::{create_dir_all_durable, hash_file, mtime_ns};

/// What [`Project::accept_external`] adopted and what it kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalAdoption {
    /// The hash the database held before (`None` for a document never saved).
    pub previous_sha: Option<String>,
    /// A copy of that previous version, when one exists under `backups/texts/`. Never created here:
    /// the store holds hashes, not the text of past revisions.
    pub previous_copy: Option<PathBuf>,
    pub adopted_sha: Option<String>,
    /// A copy of the adopted file, written when the caller is about to overwrite it.
    pub adopted_copy: Option<PathBuf>,
}

/// What [`Project::resolve_diverged_keep_file`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DivergedResolution {
    /// Our journaled text, kept under `backups/diverged/<doc_id>/`: the only copy once the journal is dropped.
    pub journal_copy: PathBuf,
    pub adoption: ExternalAdoption,
}

impl Project {
    /// Make the file as it is now the database's baseline for `doc_id`; the revision does not change.
    /// With `keep_adopted_copy` the file is first copied to `backups/external/<doc_id>/<epoch ms>.fountain`
    /// (use it when the next save will overwrite it). Refused while a journal is pending.
    pub fn accept_external(&mut self, doc_id: &str, keep_adopted_copy: bool) -> Result<ExternalAdoption> {
        self.ensure_writable()?;
        validate_id("document id", doc_id)?;
        if self.journal_for(doc_id)?.is_some() {
            return Err(Error::PendingRecovery);
        }
        self.adopt_file(doc_id, keep_adopted_copy)
    }

    /// Give up the diverged journal of `doc_id` and keep the file on disk. Our journaled text is copied to
    /// `backups/diverged/<doc_id>/<save_id>.fountain` before the journal row goes; its identity rows and
    /// side patches are dropped (the revision it would have created never existed).
    pub fn resolve_diverged_keep_file(&mut self, doc_id: &str) -> Result<DivergedResolution> {
        self.ensure_writable()?;
        validate_id("document id", doc_id)?;
        let Some(journal) = self.journal_for(doc_id)? else {
            return Err(Error::Invalid(format!("document {doc_id} has no journaled save to give up")));
        };
        let state: String = self.conn.query_row("SELECT state FROM save_journal WHERE doc_id = ?1", [doc_id], |r| r.get(0))?;
        if state != "diverged" {
            return Err(Error::Invalid(format!("the journal of {doc_id} is not diverged: run recovery instead")));
        }
        let copy = self.root.join("backups/diverged").join(doc_id).join(format!("{}.fountain", journal.save_id));
        if let Some(dir) = copy.parent() {
            create_dir_all_durable(dir)?;
        }
        atomic_write(&copy, &journal.text)?;
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM save_journal WHERE doc_id = ?1 AND save_id = ?2", params![doc_id, journal.save_id])?;
        tx.commit()?;
        let adoption = self.adopt_file(doc_id, false)?;
        Ok(DivergedResolution { journal_copy: copy, adoption })
    }

    /// A copy of the current text in `backups/texts/` unless one already holds it: a clean close makes
    /// the last saved version recoverable if the file is edited elsewhere afterwards.
    pub(crate) fn keep_current_text(&self, doc_id: &str) -> Result<()> {
        let doc = self.doc_state(doc_id)?;
        let Some(sha) = doc.text_sha256 else { return Ok(()) };
        if self.find_text_copy(doc_id, &sha)?.is_some() {
            return Ok(());
        }
        let row = self.doc_row(doc_id)?;
        let Ok(bytes) = fs::read(self.root.join(&row.rel_path)) else { return Ok(()) };
        if sha256_hex(&bytes) != sha {
            return Ok(());
        }
        let dest = self.root.join(format!("backups/texts/{doc_id}/{:010}-{:013x}-close.fountain", doc.revision, crate::now_ms()));
        if let Some(dir) = dest.parent() {
            create_dir_all_durable(dir)?;
        }
        atomic_write(&dest, &bytes)?;
        Ok(())
    }

    /// A copy of the version the database last saved, if one exists under `backups/texts/`: what
    /// would survive adopting a file that was changed elsewhere.
    pub fn previous_text_copy(&self, doc_id: &str) -> Result<Option<PathBuf>> {
        validate_id("document id", doc_id)?;
        match self.doc_state(doc_id)?.text_sha256 {
            Some(sha) => self.find_text_copy(doc_id, &sha),
            None => Ok(None),
        }
    }

    fn find_text_copy(&self, doc_id: &str, sha: &str) -> Result<Option<PathBuf>> {
        let dir = self.root.join("backups/texts").join(doc_id);
        let Ok(entries) = fs::read_dir(dir) else { return Ok(None) };
        for e in entries.flatten() {
            if hash_file(&e.path())?.as_deref() == Some(sha) {
                return Ok(Some(e.path()));
            }
        }
        Ok(None)
    }

    fn adopt_file(&mut self, doc_id: &str, keep_adopted_copy: bool) -> Result<ExternalAdoption> {
        let doc = self.doc_row(doc_id)?;
        let path = self.root.join(&doc.rel_path);
        let bytes = match fs::read(&path) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let adopted_copy = match (&bytes, keep_adopted_copy) {
            (Some(b), true) => {
                let dest = self.root.join(format!("backups/external/{doc_id}/{:013x}.fountain", crate::now_ms()));
                if let Some(dir) = dest.parent() {
                    create_dir_all_durable(dir)?;
                }
                atomic_write(&dest, b)?;
                Some(dest)
            }
            _ => None,
        };
        let previous_copy = match &doc.sha {
            Some(sha) => self.find_text_copy(doc_id, sha)?,
            None => None,
        };
        let adopted_sha = bytes.as_deref().map(sha256_hex);
        let (size, mtime) = match fs::metadata(&path) {
            Ok(md) => (Some(md.len() as i64), mtime_ns(&md)),
            Err(_) => (None, 0),
        };
        self.conn.execute(
            "UPDATE documents SET text_sha256 = ?1, text_size = ?2, text_mtime_ns = ?3 WHERE doc_id = ?4",
            params![adopted_sha, size, mtime, doc_id],
        )?;
        Ok(ExternalAdoption { previous_sha: doc.sha, previous_copy, adopted_sha, adopted_copy })
    }
}
