//! `project.listBackups` and `project.restoreBackup`: put a copy of `backups/db/` back as the project
//! database (ADR-003 section 9.5, step 5). The script text is never written; the project is reopened
//! through the ordinary open, which reconciles identity with the text on disk (ADR-001, steps b to d).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use storycraft_project::schema::{MIGRATIONS, latest};
use storycraft_project::{DbBackup, DbBackupKind, MANIFEST_FILE, RestoreOptions, inspect_db_backup, list_db_backups, restore_db_backup};

use super::{open, refuse_in_collab};
use crate::fountain_file::{failed, same_path};
use crate::{CmdError, CmdResult, Session, p};

/// The project folder the command is about: `root` when given (a damaged project, or another one than
/// the open project), else the open project.
fn root_of(s: &Session, v: &Value) -> Result<PathBuf, CmdError> {
    match (p::str(v, "root").map(PathBuf::from), s.project_root()) {
        (Some(given), _) => Ok(given),
        (None, Some(open)) => Ok(open),
        (None, None) => Err(CmdError::Params("`root` (the project folder) is required when no project is open".into())),
    }
}

fn kind_name(k: DbBackupKind) -> &'static str {
    match k {
        DbBackupKind::PreMigration => "preMigration",
        DbBackupKind::Daily => "daily",
        DbBackupKind::SafetyCopy => "safetyCopy",
    }
}

fn backup_json(b: &DbBackup) -> Value {
    let supported = latest(MIGRATIONS);
    json!({
        "path": b.path.display().to_string(),
        "name": b.path.file_name().and_then(|n| n.to_str()),
        "kind": kind_name(b.kind),
        "schema": b.schema_version,
        "takenAt": b.taken_at_ms,
        "size": b.size,
        "restorable": b.schema_version.is_some_and(|v| (1..=supported).contains(&v)),
    })
}

/// `project.listBackups`.
pub(crate) fn list(s: &mut Session, v: &Value) -> CmdResult {
    let root = root_of(s, v)?;
    let backups = list_db_backups(&root).map_err(failed)?;
    Ok(
        json!({"root": root.display().to_string(), "supportedSchema": latest(MIGRATIONS), "backups": backups.iter().map(backup_json).collect::<Vec<_>>()}),
    )
}

/// `project.restoreBackup`.
pub(crate) fn restore(s: &mut Session, v: &Value) -> CmdResult {
    s.pending = None;
    refuse_in_collab(s)?;
    let root = root_of(s, v)?;
    if !root.join(MANIFEST_FILE).is_file() {
        return Err(CmdError::Failed(format!("{} is not a StoryCraft project (it has no project.json)", root.display())));
    }
    let opts = RestoreOptions::default();
    let backup = inspect_db_backup(&root, Path::new(p::req_str(v, "path")?), &opts).map_err(failed)?;
    if s.dirty || s.project.as_ref().is_some_and(|l| !l.pending_patches().is_empty()) {
        let what = if s.has_project() { "project" } else { "script" };
        return Err(CmdError::Disabled(format!("save the {what} first: restoring reopens the project, and unsaved changes would be lost")));
    }
    // Another project stays open until the reopen replaces it, as with any `file.open`.
    let same = s.project_root().is_some_and(|open| same_path(&open, &root));
    let doc = if same { s.project_doc() } else { None };
    if same {
        s.release_project()?;
    }
    let restored = restore_db_backup(&root, &backup.path, &opts);
    if let (false, Err(e)) = (same, &restored) {
        return Err(failed(e));
    }
    let params = match &doc {
        Some(d) => json!({"doc": d, "acceptExternal": true}),
        None => json!({"acceptExternal": true}),
    };
    let reopened = open(s, root.clone(), &params);
    let done = restored.map_err(|e| {
        s.pending = None;
        failed(e)
    })?;
    let mut result = reopened.map_err(|e| {
        let why = s.pending.take().map_or_else(|| e.to_string(), |pending| pending.message());
        CmdError::Failed(format!("the database was restored, but the project could not be reopened: {why}"))
    })?;
    let changed_outside = result["changedOutside"].as_bool().unwrap_or(false);
    if let Some(o) = result.as_object_mut() {
        o.insert(
            "restored".into(),
            json!({
                "from": backup.path.display().to_string(),
                "kind": kind_name(backup.kind),
                "schema": done.schema_version,
                "migrated": done.schema_version < latest(MIGRATIONS),
                "changedOutside": changed_outside,
                "safetyCopy": done.safety_copy.as_ref().map(|c| c.display().to_string()),
            }),
        );
    }
    s.status = format!("Restored the project database from {}", backup.path.file_name().and_then(|n| n.to_str()).unwrap_or("a backup"));
    Ok(result)
}
