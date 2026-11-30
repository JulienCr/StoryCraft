//! StoryCraft project package: the `<Name>.storycraft/` folder, its SQLite sidecar and the save
//! protocol that keeps text, identity and side stores consistent (ADR-003, storage half of ADR-004).
//!
//! Open a package, call [`Project::recover`], then [`Project::save`]. Writes before recovery are refused.

pub mod assets;
pub mod autosave;
pub mod backup;
mod cas;
mod error;
mod external;
mod fault;
#[cfg(feature = "fault-injection")]
mod fault_fs;
pub mod identity;
pub mod ids;
mod manifest;
mod project;
mod restore;
mod save;
pub mod schema;
pub mod side;
pub mod versions;

pub use assets::{AssetInfo, AssetMeta, AssetProblem};
pub use autosave::{AutosaveRecord, FoundAutosave};
pub use backup::BackupPolicy;
pub use error::{Error, Result};
pub use external::{DivergedResolution, ExternalAdoption};
pub use fault::Step;
#[cfg(feature = "fault-injection")]
pub use fault::{Fault, FaultMode, MigrationFault};
pub use identity::{AmbiguityRow, BlockRow, IdentityEvent, IdentityRows, LOG_TABLES, RetireReason, StoredEvent, StoredTombstone, TombstoneRow};
pub use ids::{path_collision_key, validate_rel_path};
pub use manifest::{AppStamp, FORMAT_VERSION, Manifest, ManifestDoc};
pub use project::{DB_FILE, DocInfo, DocState, Limits, MANIFEST_FILE, OpenOptions, PathCollision, Project};
#[cfg(feature = "fault-injection")]
pub use restore::RestoreFault;
pub use restore::{DbBackup, DbBackupKind, DbRestore, RestoreOptions, RestoreStep, inspect_db_backup, list_db_backups, restore_db_backup};
pub use save::{ExternalState, PendingSave, RecoveryAction, RecoveryReport, RevisionRecord, SaveOptions, SaveOutcome, SaveRequest, pristine_rel};
pub use schema::IndexedField;
pub use side::{DerivedRow, SideClass, SideEffects, SidePatch};
pub use storycraft_fs::sha256_hex;
pub use versions::{
    NewVersion, PrunePlan, PruneRefusal, PruneReport, Refused, TextFile, VERSIONS_DIR, VERSIONS_WARN_BYTES, VersionKind, VersionProblem,
    VersionRecord,
};

/// Milliseconds since the Unix epoch.
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
