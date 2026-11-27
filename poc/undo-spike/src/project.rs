//! The checkpoint side: a SQLite database plus a stand-in for the `.fountain` file.
//!
//! This is the ADR-003 redo journal reduced to what ADR-004 depends on: the store patches ride in
//! the journal row and are applied by transaction B, guarded by `revision = base`. File atomicity
//! and `fsync` are ADR-003's spike, not repeated here.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use crate::model::{Conflict, Patch, StoryState};
use crate::session::sha;

const DOC: &str = "doc";

/// base, new, before sha, after sha, side patches as JSON.
type JournalRow = (i64, i64, String, String, String);

#[derive(Debug)]
pub enum SaveError {
    Sql(rusqlite::Error),
    Json(serde_json::Error),
    StaleBase { base: i64, found: i64 },
    PendingRecovery,
    Conflict(Conflict),
    Injected(SaveFault),
    Diverged,
}

impl From<rusqlite::Error> for SaveError {
    fn from(e: rusqlite::Error) -> Self {
        SaveError::Sql(e)
    }
}

impl From<serde_json::Error> for SaveError {
    fn from(e: serde_json::Error) -> Self {
        SaveError::Json(e)
    }
}

/// A crash stand-in: the call returns with this error at that point of the protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveFault {
    AfterJournalCommit,
    AfterFileWrite,
    /// Inside transaction B, after this many patches.
    InsideB(usize),
}

#[derive(Debug, PartialEq)]
pub enum Recovery {
    Clean,
    Replayed { revision: i64 },
    Diverged,
}

#[derive(Debug, PartialEq)]
pub struct RevisionRow {
    pub revision: i64,
    pub parent: i64,
    pub text_sha256: String,
    pub patches: Vec<Patch>,
}

pub struct ProjectDb {
    conn: Connection,
    /// The `.fountain` file's bytes.
    pub file: String,
}

impl ProjectDb {
    pub fn create(text: &str) -> Self {
        let conn = Connection::open_in_memory().expect("in-memory database");
        conn.execute_batch(
            "CREATE TABLE documents(doc_id TEXT PRIMARY KEY, revision INTEGER NOT NULL, text_sha256 TEXT NOT NULL) STRICT;
             CREATE TABLE story_rows(tbl TEXT NOT NULL, id TEXT NOT NULL, json TEXT NOT NULL, PRIMARY KEY(tbl, id)) STRICT;
             CREATE TABLE revisions(revision INTEGER PRIMARY KEY, parent INTEGER NOT NULL, text_sha256 TEXT NOT NULL, patches_json TEXT NOT NULL) STRICT;
             CREATE TABLE save_journal(doc_id TEXT PRIMARY KEY, base INTEGER NOT NULL, new INTEGER NOT NULL, before_sha TEXT NOT NULL,
                after_sha TEXT NOT NULL, after_text TEXT NOT NULL, side_json TEXT NOT NULL) STRICT;",
        )
        .expect("schema");
        conn.execute("INSERT INTO documents VALUES (?1, 0, ?2)", params![DOC, sha(text)]).expect("document row");
        conn.execute("INSERT INTO revisions VALUES (0, -1, ?1, '[]')", params![sha(text)]).expect("first revision");
        ProjectDb { conn, file: text.to_string() }
    }

    pub fn revision(&self) -> i64 {
        self.conn.query_row("SELECT revision FROM documents WHERE doc_id = ?1", params![DOC], |r| r.get(0)).expect("document row")
    }

    pub fn load_state(&self) -> StoryState {
        let mut rows: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
        let mut q = self.conn.prepare("SELECT tbl, id, json FROM story_rows").expect("prepare");
        for r in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).expect("query") {
            let (t, id, json) = r.expect("row");
            rows.entry(t).or_default().insert(id, serde_json::from_str(&json).expect("json"));
        }
        StoryState::from_rows(rows)
    }

    /// Seed rows outside any history (the project as it was created).
    pub fn seed(&mut self, patches: &[Patch]) {
        let tx = self.conn.transaction().expect("tx");
        apply_rows(&tx, patches, true).expect("seed");
        tx.commit().expect("commit");
    }

    pub fn revisions(&self) -> Vec<RevisionRow> {
        let mut q = self.conn.prepare("SELECT revision, parent, text_sha256, patches_json FROM revisions ORDER BY revision").expect("prepare");
        q.query_map([], |r| {
            let json: String = r.get(3)?;
            Ok(RevisionRow { revision: r.get(0)?, parent: r.get(1)?, text_sha256: r.get(2)?, patches: serde_json::from_str(&json).expect("json") })
        })
        .expect("query")
        .map(|r| r.expect("row"))
        .collect()
    }

    /// Checkpoint: journal (A), file, then rows and revision record (B).
    pub fn save(&mut self, base: i64, text: &str, pending: &[Patch], fault: Option<SaveFault>) -> Result<i64, SaveError> {
        if self.journal()?.is_some() {
            return Err(SaveError::PendingRecovery);
        }
        let found = self.revision();
        if found != base {
            return Err(SaveError::StaleBase { base, found });
        }
        let before_sha: String = self.conn.query_row("SELECT text_sha256 FROM documents", [], |r| r.get(0))?;
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO save_journal VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![DOC, base, base + 1, before_sha, sha(text), text, serde_json::to_string(pending)?],
        )?;
        tx.commit()?;
        if fault == Some(SaveFault::AfterJournalCommit) {
            return Err(SaveError::Injected(SaveFault::AfterJournalCommit));
        }
        self.file = text.to_string();
        if fault == Some(SaveFault::AfterFileWrite) {
            return Err(SaveError::Injected(SaveFault::AfterFileWrite));
        }
        self.transaction_b(fault)
    }

    fn journal(&self) -> Result<Option<JournalRow>, SaveError> {
        Ok(self
            .conn
            .query_row("SELECT base, new, before_sha, after_sha, side_json FROM save_journal", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .optional()?)
    }

    /// Transaction B, from the journal row only: guard, rows, revision record, journal removed.
    fn transaction_b(&mut self, fault: Option<SaveFault>) -> Result<i64, SaveError> {
        let (base, new, _, after_sha, side_json) = self.journal()?.ok_or(SaveError::Diverged)?;
        let patches: Vec<Patch> = serde_json::from_str(&side_json)?;
        let tx = self.conn.transaction()?;
        let n = tx.execute(
            "UPDATE documents SET revision = ?1, text_sha256 = ?2 WHERE doc_id = ?3 AND revision = ?4",
            params![new, after_sha, DOC, base],
        )?;
        if n != 1 {
            return Err(SaveError::StaleBase { base, found: -1 });
        }
        let cut = match fault {
            Some(SaveFault::InsideB(k)) => k.min(patches.len()),
            _ => patches.len(),
        };
        apply_rows(&tx, &patches[..cut], true)?;
        if let Some(f @ SaveFault::InsideB(_)) = fault {
            return Err(SaveError::Injected(f));
        }
        tx.execute("INSERT INTO revisions VALUES (?1, ?2, ?3, ?4)", params![new, base, after_sha, side_json])?;
        tx.execute("DELETE FROM save_journal WHERE doc_id = ?1", params![DOC])?;
        tx.commit()?;
        Ok(new)
    }

    /// Open-time recovery: finish a journalled save from the journal alone.
    pub fn recover(&mut self) -> Result<Recovery, SaveError> {
        let Some((_, new, before_sha, after_sha, _)) = self.journal()? else { return Ok(Recovery::Clean) };
        let on_disk = sha(&self.file);
        if on_disk != after_sha && on_disk != before_sha {
            return Ok(Recovery::Diverged);
        }
        if on_disk == before_sha {
            let text: String = self.conn.query_row("SELECT after_text FROM save_journal", [], |r| r.get(0))?;
            self.file = text;
        }
        self.transaction_b(None)?;
        Ok(Recovery::Replayed { revision: new })
    }
}

fn apply_rows(tx: &rusqlite::Transaction, patches: &[Patch], replay: bool) -> Result<(), SaveError> {
    for p in patches {
        let found: Option<Value> = tx
            .query_row("SELECT json FROM story_rows WHERE tbl = ?1 AND id = ?2", params![p.table, p.id], |r| r.get::<_, String>(0))
            .optional()?
            .map(|s| serde_json::from_str(&s))
            .transpose()?;
        if replay && found == p.value {
            continue;
        }
        if found != p.expect {
            return Err(SaveError::Conflict(Conflict { table: p.table.clone(), id: p.id.clone(), found, expected: p.expect.clone() }));
        }
        match &p.value {
            Some(v) => tx.execute(
                "INSERT INTO story_rows VALUES (?1, ?2, ?3) ON CONFLICT(tbl, id) DO UPDATE SET json = excluded.json",
                params![p.table, p.id, serde_json::to_string(v)?],
            )?,
            None => tx.execute("DELETE FROM story_rows WHERE tbl = ?1 AND id = ?2", params![p.table, p.id])?,
        };
    }
    Ok(())
}
