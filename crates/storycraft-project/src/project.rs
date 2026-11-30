//! Package layout, create and open, migration gate, document registry.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension};

use crate::error::{Error, Result, invalid};
use crate::identity::{self, AmbiguityRow, BlockRow, StoredEvent, StoredTombstone};
use crate::ids::{path_collision_key, validate_id, validate_rel_path};
use crate::manifest::{AppStamp, Manifest, ManifestDoc};
use crate::schema::{self, IndexedField, MIGRATIONS, Migration};
use crate::side::{self, SideClass};

pub const MANIFEST_FILE: &str = "project.json";
pub const DB_FILE: &str = "storycraft.sqlite";

/// Caps checked before anything is journaled. `max_text_bytes` is ADR-003 question 3 (the text sits
/// in a journal row); the others are ADR-004 decision 9. None of them is measured yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_text_bytes: usize,
    /// Size of `side_json`: patches and derived rows.
    pub max_side_bytes: usize,
    /// Patches plus derived rows in one save.
    pub max_side_rows: usize,
    pub max_blocks: usize,
    pub max_asset_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_text_bytes: 128 * 1024 * 1024,
            max_side_bytes: 32 * 1024 * 1024,
            max_side_rows: 10_000,
            max_blocks: 200_000,
            max_asset_bytes: 512 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug)]
pub struct OpenOptions {
    /// Open the database read-only: newer schemas and pending migrations are tolerated.
    pub read_only: bool,
    pub limits: Limits,
    /// The schema versions this open can migrate through; the last one is the version it writes.
    pub migrations: &'static [Migration],
    /// Stop the migration after this many statements of a version (`fault-injection` only).
    #[cfg(feature = "fault-injection")]
    pub migration_fault: Option<crate::fault::MigrationFault>,
}

impl Default for OpenOptions {
    fn default() -> Self {
        OpenOptions {
            read_only: false,
            limits: Limits::default(),
            migrations: MIGRATIONS,
            #[cfg(feature = "fault-injection")]
            migration_fault: None,
        }
    }
}

/// What the database knows about one document.
#[derive(Clone, Debug, PartialEq)]
pub struct DocState {
    pub revision: i64,
    pub text_sha256: Option<String>,
    pub rows: Vec<BlockRow>,
}

/// One registered document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocInfo {
    pub doc_id: String,
    pub rel_path: String,
    pub revision: i64,
    pub text_sha256: Option<String>,
    pub text_size: Option<u64>,
}

/// Documents whose paths are one path on a case- or normalization-insensitive file system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathCollision {
    pub documents: Vec<DocInfo>,
}

/// An open package. Writes are refused until [`Project::recover`] has completed (ADR-003 section 16).
pub struct Project {
    pub(crate) root: PathBuf,
    pub(crate) conn: Connection,
    pub(crate) manifest: Manifest,
    pub(crate) read_only: bool,
    pub(crate) recovered: bool,
    pub(crate) limits: Limits,
    pub(crate) migrations: &'static [Migration],
    pub(crate) autosave_dir: Option<PathBuf>,
    pub(crate) fault: crate::fault::Slot,
    #[cfg(feature = "fault-injection")]
    pub(crate) replace_hook: Option<Box<dyn FnOnce() + Send>>,
    #[cfg(feature = "fault-injection")]
    pub(crate) prune_crash: bool,
}

impl Project {
    /// Create `<root>` as a new package with the production schema. A fresh package needs no recovery.
    pub fn create(root: &Path, project_id: &str, name: &str) -> Result<Project> {
        Project::create_at(root, project_id, name, MIGRATIONS)
    }

    /// Like [`Project::create`] on an older schema, to build the packages a migration test starts from.
    #[cfg(feature = "fault-injection")]
    pub fn create_with_schema(root: &Path, project_id: &str, name: &str, migrations: &'static [Migration]) -> Result<Project> {
        Project::create_at(root, project_id, name, migrations)
    }

    fn create_at(root: &Path, project_id: &str, name: &str, migrations: &'static [Migration]) -> Result<Project> {
        validate_id("project id", project_id)?;
        if root.join(MANIFEST_FILE).exists() || root.join(DB_FILE).exists() {
            return invalid("a project already exists here");
        }
        for dir in ["scripts", "assets", "versions", "backups/db", "backups/texts", "exports"] {
            std::fs::create_dir_all(root.join(dir))?;
        }
        let mut conn = Connection::open(root.join(DB_FILE))?;
        configure(&conn)?;
        schema::migrate(&mut conn, 0, migrations, &mut |_, _| Ok(()))?;
        let manifest = Manifest::new(project_id, name, AppStamp::current(schema::latest(migrations)));
        manifest.write(&root.join(MANIFEST_FILE))?;
        Ok(Project::assemble(root, conn, manifest, &OpenOptions { migrations, ..OpenOptions::default() }, true))
    }

    /// Open a package. Never repairs anything: call [`Project::recover`] right after.
    pub fn open(root: &Path, opts: &OpenOptions) -> Result<Project> {
        let manifest = Manifest::read(&root.join(MANIFEST_FILE))?;
        let db_path = root.join(DB_FILE);
        if !db_path.is_file() {
            return Err(Error::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "storycraft.sqlite is missing from the package")));
        }
        // No SQLITE_OPEN_CREATE: a missing database must never be silently replaced by an empty one.
        let flags = if opts.read_only { OpenFlags::SQLITE_OPEN_READ_ONLY } else { OpenFlags::SQLITE_OPEN_READ_WRITE };
        let mut conn = Connection::open_with_flags(&db_path, flags).map_err(|e| Error::Corrupt(e.to_string()))?;
        match conn.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)) {
            Ok(s) if s == "ok" => {}
            Ok(s) => return Err(Error::Corrupt(s)),
            Err(e) => return Err(Error::Corrupt(e.to_string())),
        }
        let found = schema::user_version(&conn)?;
        let target = schema::latest(opts.migrations);
        if found == 0 {
            return Err(Error::Corrupt("user_version is 0: not a StoryCraft database".into()));
        }
        if found > target && !opts.read_only {
            return Err(Error::NewerSchema { found, supported: target });
        }
        if !opts.read_only {
            configure(&conn)?;
        }
        let migrated = found < target;
        if migrated {
            if opts.read_only {
                return Err(Error::NeedsMigration { found, target });
            }
            schema::backup_database(&conn, &root.join("backups").join("db"), &format!("storycraft.v{found}.{}", crate::now_ms()))?;
            #[cfg(feature = "fault-injection")]
            let mut hook = migration_hook(opts.migration_fault);
            #[cfg(not(feature = "fault-injection"))]
            let mut hook = |_: u32, _: usize| Ok(());
            schema::migrate(&mut conn, found, opts.migrations, &mut hook)?;
        }
        let mut project = Project::assemble(root, conn, manifest, opts, false);
        if migrated {
            project.checkpoint_manifest()?;
        }
        Ok(project)
    }

    fn assemble(root: &Path, conn: Connection, manifest: Manifest, opts: &OpenOptions, recovered: bool) -> Project {
        Project {
            root: root.to_path_buf(),
            conn,
            manifest,
            read_only: opts.read_only,
            recovered,
            limits: opts.limits,
            migrations: opts.migrations,
            autosave_dir: None,
            fault: Default::default(),
            #[cfg(feature = "fault-injection")]
            replace_hook: None,
            #[cfg(feature = "fault-injection")]
            prune_crash: false,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn project_id(&self) -> &str {
        &self.manifest.project_id
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Replace the caps (tests, or a calibrated profile).
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Whether [`Project::recover`] still has to run before the first write.
    pub fn needs_recovery(&self) -> bool {
        !self.recovered
    }

    /// `PRAGMA journal_mode` of the live connection: `delete` by design (ADR-003 section 9.3).
    pub fn journal_mode(&self) -> Result<String> {
        Ok(self.conn.pragma_query_value(None, "journal_mode", |r| r.get(0))?)
    }

    pub fn db_user_version(&self) -> Result<u32> {
        schema::user_version(&self.conn)
    }

    /// Every write goes through this gate: not read-only, and recovery has completed.
    pub(crate) fn ensure_writable(&self) -> Result<()> {
        if self.read_only {
            return Err(Error::ReadOnlyProject);
        }
        if !self.recovered {
            return Err(Error::RecoveryRequired);
        }
        Ok(())
    }

    /// Register a document at `rel_path` (under `scripts/`). Its file is created by its first save.
    pub fn register_document(&mut self, doc_id: &str, rel_path: &str) -> Result<()> {
        self.ensure_writable()?;
        validate_id("document id", doc_id)?;
        validate_rel_path(rel_path)?;
        // `doc_id` names a folder under backups/: ids differing only by case would share it on macOS and Windows.
        let clash: Option<String> =
            self.conn.query_row("SELECT doc_id FROM documents WHERE lower(doc_id) = lower(?1)", [doc_id], |r| r.get(0)).optional()?;
        if let Some(other) = clash {
            return invalid(format!("document id {doc_id} collides with {other} on a case-insensitive file system"));
        }
        // SQLite's NOCASE folds ASCII only: the key also folds Unicode case and normalization.
        let folded = path_collision_key(rel_path);
        for d in self.documents()? {
            let other = path_collision_key(&d.rel_path);
            if other == folded {
                return invalid(format!("document path {rel_path} is already used (paths compare without case or normalization)"));
            }
            // A file cannot also be a directory: saving the nested document would break the other one.
            if other.starts_with(&format!("{folded}/")) || folded.starts_with(&format!("{other}/")) {
                return invalid(format!("document path {rel_path} overlaps {} as a file and a directory", d.rel_path));
            }
        }
        self.conn.execute("INSERT INTO documents(doc_id, rel_path) VALUES (?1, ?2)", [doc_id, rel_path]).map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                Error::Invalid(format!("document path {rel_path} is already used (paths compare without case)"))
            }
            other => other.into(),
        })?;
        self.write_manifest_checkpoint()
    }

    /// The groups of registered documents that share one file on a case- or normalization-insensitive
    /// file system. Nothing is repaired: saving one of them there would overwrite the other's file.
    pub fn path_collisions(&self) -> Result<Vec<PathCollision>> {
        let mut groups: std::collections::BTreeMap<String, Vec<DocInfo>> = Default::default();
        for d in self.documents()? {
            groups.entry(path_collision_key(&d.rel_path)).or_default().push(d);
        }
        Ok(groups.into_values().filter(|g| g.len() > 1).map(|documents| PathCollision { documents }).collect())
    }

    pub fn documents(&self) -> Result<Vec<DocInfo>> {
        let mut stmt = self.conn.prepare("SELECT doc_id, rel_path, revision, text_sha256, text_size FROM documents ORDER BY rel_path")?;
        let docs = stmt
            .query_map([], |r| {
                Ok(DocInfo {
                    doc_id: r.get(0)?,
                    rel_path: r.get(1)?,
                    revision: r.get(2)?,
                    text_sha256: r.get(3)?,
                    text_size: r.get::<_, Option<i64>>(4)?.map(|n| n as u64),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(docs)
    }

    pub fn doc_state(&self, doc_id: &str) -> Result<DocState> {
        let (revision, text_sha256) = self
            .conn
            .query_row("SELECT revision, text_sha256 FROM documents WHERE doc_id = ?1", [doc_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| Error::UnknownDocument(doc_id.into()))?;
        Ok(DocState { revision, text_sha256, rows: identity::read_blocks(&self.conn, doc_id)? })
    }

    /// The tombstone of `block_id`, retired or revived.
    pub fn tombstone(&self, block_id: &str) -> Result<Option<StoredTombstone>> {
        identity::read_tombstone(&self.conn, block_id)
    }

    /// The identity journal of a document, oldest first.
    pub fn identity_events(&self, doc_id: &str) -> Result<Vec<StoredEvent>> {
        identity::read_events(&self.conn, doc_id)
    }

    pub fn ambiguities(&self, doc_id: &str) -> Result<Vec<AmbiguityRow>> {
        identity::read_ambiguities(&self.conn, doc_id)
    }

    /// Declare a side table and who writes it. Declaring it again with the same class is a no-op.
    pub fn declare_side_table(&mut self, name: &str, class: SideClass) -> Result<()> {
        self.ensure_writable()?;
        side::declare_table(&self.conn, name, class)
    }

    /// How a side table was declared, `None` when it was not.
    pub fn side_class(&self, name: &str) -> Result<Option<SideClass>> {
        side::table_class(&self.conn, name)
    }

    /// The current value of a side row.
    pub fn side_row(&self, table: &str, id: &str) -> Result<Option<serde_json::Value>> {
        side::read_row(&self.conn, table, id)
    }

    /// Every row of a side table, ordered by row id.
    pub fn side_rows(&self, table: &str) -> Result<Vec<(String, serde_json::Value)>> {
        side::read_table(&self.conn, table)
    }

    /// The rows of `table` whose indexed JSON `field` equals `value`, ordered by row id.
    pub fn side_rows_by(&self, table: &str, field: IndexedField, value: &str) -> Result<Vec<(String, serde_json::Value)>> {
        side::read_by_field(&self.conn, table, field, value)
    }

    /// Refresh the manifest's document list and hash hints from the database.
    pub fn write_manifest_checkpoint(&mut self) -> Result<()> {
        self.ensure_writable()?;
        self.checkpoint_manifest()
    }

    /// The ungated write: `open` stamps the manifest after a migration, before recovery has run.
    fn checkpoint_manifest(&mut self) -> Result<()> {
        if self.read_only {
            return Err(Error::ReadOnlyProject);
        }
        let documents = self
            .documents()?
            .into_iter()
            .map(|d| ManifestDoc { doc_id: d.doc_id, path: d.rel_path, sha256: d.text_sha256, size: d.text_size })
            .collect();
        self.manifest.documents = documents;
        self.manifest.last_written_by = AppStamp::current(schema::latest(self.migrations));
        self.manifest.write(&self.root.join(MANIFEST_FILE))
    }

    /// Where the autosave of this project is removed after a successful save (ADR-003 section 13).
    pub fn set_autosave_dir(&mut self, dir: impl Into<PathBuf>) {
        self.autosave_dir = Some(dir.into());
    }

    /// Arm a one-shot crash at `fault.at` for the next save or recovery (`fault-injection` only).
    #[cfg(feature = "fault-injection")]
    pub fn inject_fault(&mut self, fault: Option<crate::fault::Fault>) {
        self.fault = fault;
    }

    /// Make the next `prune` fail after its rows are committed and before any file is deleted
    /// (`fault-injection` only): the stand-in for a crash in that window.
    #[cfg(feature = "fault-injection")]
    pub fn inject_prune_crash(&mut self, on: bool) {
        self.prune_crash = on;
    }

    /// Run `hook` once, between the flush of the temporary file and its rename onto the document
    /// (`fault-injection` only): the window in which another program can overwrite the target.
    #[cfg(feature = "fault-injection")]
    pub fn inject_before_replace(&mut self, hook: impl FnOnce() + Send + 'static) {
        self.replace_hook = Some(Box::new(hook));
    }
}

#[cfg(feature = "fault-injection")]
fn migration_hook(fault: Option<crate::fault::MigrationFault>) -> impl FnMut(u32, usize) -> Result<()> {
    move |to, step| match fault {
        Some(f) if f.after_statements == step => match f.mode {
            crate::fault::FaultMode::Abort => std::process::abort(),
            crate::fault::FaultMode::Error => Err(Error::MigrationFailed { to, step, reason: "injected".into() }),
        },
        _ => Ok(()),
    }
}

/// Rollback-journal mode on purpose: one file at rest, no `-wal`/`-shm` for a sync client to tear apart.
fn configure(conn: &Connection) -> Result<()> {
    let mode: String = conn.pragma_update_and_check(None, "journal_mode", "DELETE", |r| r.get(0))?;
    if !mode.eq_ignore_ascii_case("delete") {
        return invalid(format!("journal_mode is {mode}, expected delete"));
    }
    conn.pragma_update(None, "synchronous", "FULL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    Ok(())
}
