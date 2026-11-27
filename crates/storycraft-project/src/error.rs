//! Everything the store can refuse or fail on.

use std::io;
use std::path::PathBuf;

use storycraft_fs::WriteError;

use crate::fault::Step;

/// Error of every fallible operation of the crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("sqlite error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// A durable write failed other than by a busy target; the target keeps its previous bytes.
    #[error("{0}")]
    Write(WriteError),
    /// Another program holds the target open without share-delete: the save is journaled, retry `recover`.
    #[error("{path} is held open by another program; the save is journaled, retry recovery")]
    TargetBusy { path: PathBuf },
    /// A fault hook fired at this step: the in-process stand-in for a crash (`fault-injection` only).
    #[error("injected crash at {0:?}")]
    Injected(Step),
    /// The database was written by a newer StoryCraft: not opened for writing.
    #[error("database schema {found} is newer than the supported {supported}")]
    NewerSchema { found: u32, supported: u32 },
    /// The manifest declares a package layout this build does not know.
    #[error("package layout {found} is newer than the supported {supported}")]
    NewerFormat { found: u32, supported: u32 },
    /// Read-only open of a database that still needs a migration.
    #[error("database schema {found} needs a migration to {target}, which a read-only open cannot run")]
    NeedsMigration { found: u32, target: u32 },
    /// A migration statement failed; its transaction was rolled back.
    #[error("migration to schema {to} failed at statement {step}: {reason}")]
    MigrationFailed { to: u32, step: usize, reason: String },
    /// The database file is unreadable or is not a StoryCraft database.
    #[error("database is corrupt or not a StoryCraft database: {0}")]
    Corrupt(String),
    /// The file on disk is not the version the database last saw (DATA-032).
    #[error("the document changed outside StoryCraft (database saw {expected:?}, file is {found:?})")]
    ExternalChange { expected: Option<String>, found: Option<String> },
    #[error("stale base revision: the save was built on {expected}, the document is at {found}")]
    StaleBase { expected: i64, found: i64 },
    /// A save journal entry is pending: run `recover` first.
    #[error("a journaled save is pending for this document; run recovery first")]
    PendingRecovery,
    /// `recover` has not completed since the package was opened.
    #[error("recovery must complete before any write")]
    RecoveryRequired,
    /// The file matches neither side of the pending save; nothing was touched.
    #[error("document {doc_id} matches neither side of its pending save; the author must arbitrate")]
    Diverged { doc_id: String },
    /// A side patch expected another row value than the one stored: nothing was applied.
    #[error("side row {table}/{id} was changed elsewhere; the patch does not apply")]
    SideConflict { table: String, id: String },
    /// Identity rows, side rows, ids or paths that break a rule of ADR-001, ADR-003 or ADR-004.
    #[error("{0}")]
    Invalid(String),
    #[error("{what} is {size} bytes, over the {max} byte cap")]
    TooLarge { what: &'static str, size: u64, max: u64 },
    #[error("unknown document {0}")]
    UnknownDocument(String),
    #[error("the package is open read-only")]
    ReadOnlyProject,
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<WriteError> for Error {
    fn from(e: WriteError) -> Self {
        match e {
            WriteError::TargetBusy { path } => Error::TargetBusy { path },
            other => Error::Write(other),
        }
    }
}

pub(crate) fn invalid<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(msg.into()))
}
