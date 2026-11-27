//! Spike for ADR-003: a project package (manifest + Fountain files + SQLite sidecar) whose
//! text and identity stores are saved through a redo journal, with fault injection at every step.
//!
//! Not production code: it proves the protocol, it is not the future `storycraft-project` crate.

mod fsutil;
mod manifest;
mod project;
mod save;
pub mod schema;

use std::fmt;
use std::io;

pub use fsutil::{atomic_write, is_busy, replace_durable, sha256_hex, sync_dir};
pub use manifest::{AppStamp, FORMAT_VERSION, Manifest, ManifestDoc};
pub use project::{DB_FILE, DocState, MANIFEST_FILE, OpenOptions, Project, validate_rel_path};
pub use save::pristine_rel;
pub use save::{
    BlockRow, ExternalState, Fault, FaultMode, IdentityRows, PendingSave, RecoveryAction, RecoveryReport, SaveOptions, SaveOutcome, Step, Tombstone,
};

/// Everything the spike can refuse or fail on.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Sql(rusqlite::Error),
    Json(serde_json::Error),
    /// A fault hook fired at this step (the in-process stand-in for a crash).
    Injected(Step),
    /// The database was written by a newer StoryCraft: not opened for writing.
    NewerSchema {
        found: u32,
        supported: u32,
    },
    /// The manifest declares a package layout this build does not know.
    NewerFormat {
        found: u32,
        supported: u32,
    },
    /// Read-only open of a database that still needs a migration.
    NeedsMigration {
        found: u32,
        target: u32,
    },
    /// A migration step failed; the transaction was rolled back.
    MigrationFailed {
        to: u32,
        step: usize,
    },
    Corrupt(String),
    /// Another program holds the target open without share-delete: the save is journaled, retry `recover`.
    TargetBusy {
        path: String,
    },
    /// The file on disk is not the version the database last saw (DATA-032).
    ExternalChange {
        expected: Option<String>,
        found: Option<String>,
    },
    StaleBase {
        expected: i64,
        found: i64,
    },
    /// A save journal entry is pending: run `recover` first.
    PendingRecovery,
    /// The file matches neither side of the pending save; nothing was touched.
    Diverged {
        doc_id: String,
    },
    Invalid(String),
    UnknownDocument(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sql(e)
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}
