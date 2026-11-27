//! Package layout, open/create, migration gate.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension};

use crate::manifest::{AppStamp, Manifest, ManifestDoc};
use crate::save::BlockRow;
use crate::{Error, Result, schema};

pub const MANIFEST_FILE: &str = "project.json";
pub const DB_FILE: &str = "storycraft.sqlite";
const APP_NAME: &str = "storycraft-spike";
const APP_VERSION: &str = "0.0.0-spike";

#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    /// Open the database read-only: newer schemas and pending migrations are tolerated.
    pub read_only: bool,
    /// Abort a migration after this many statements of a version (tests only).
    pub fail_migration_after: Option<usize>,
}

/// What the database knows about one document.
#[derive(Clone, Debug, PartialEq)]
pub struct DocState {
    pub revision: i64,
    pub text_sha256: Option<String>,
    pub rows: Vec<BlockRow>,
}

pub struct Project {
    pub(crate) root: PathBuf,
    pub(crate) conn: Connection,
    pub(crate) manifest: Manifest,
}

impl Project {
    pub fn create(root: &Path, project_id: &str, name: &str) -> Result<Project> {
        if root.join(MANIFEST_FILE).exists() {
            return Err(Error::Invalid("a project already exists here".into()));
        }
        for dir in ["scripts", "assets", "backups/db", "backups/texts"] {
            std::fs::create_dir_all(root.join(dir))?;
        }
        let mut conn = Connection::open(root.join(DB_FILE))?;
        configure(&conn)?;
        schema::migrate(&mut conn, 0, None)?;
        let manifest = Manifest::new(project_id, name, stamp());
        manifest.write(&root.join(MANIFEST_FILE))?;
        Ok(Project { root: root.to_path_buf(), conn, manifest })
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
        let mut conn = Connection::open_with_flags(&db_path, flags)?;
        let check = conn.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0));
        match check {
            Ok(s) if s == "ok" => {}
            Ok(s) => return Err(Error::Corrupt(s)),
            Err(e) => return Err(Error::Corrupt(e.to_string())),
        }
        let found = schema::user_version(&conn)?;
        if found > schema::LATEST && !opts.read_only {
            return Err(Error::NewerSchema { found, supported: schema::LATEST });
        }
        if !opts.read_only {
            configure(&conn)?;
        }
        if found < schema::LATEST {
            if opts.read_only {
                return Err(Error::NeedsMigration { found, target: schema::LATEST });
            }
            if found >= 1 {
                schema::backup_before_migration(&conn, root, found)?;
            }
            schema::migrate(&mut conn, found, opts.fail_migration_after)?;
        }
        Ok(Project { root: root.to_path_buf(), conn, manifest })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn journal_mode(&self) -> Result<String> {
        Ok(self.conn.pragma_query_value(None, "journal_mode", |r| r.get(0))?)
    }

    pub fn db_user_version(&self) -> Result<u32> {
        schema::user_version(&self.conn)
    }

    pub fn register_document(&mut self, doc_id: &str, rel_path: &str) -> Result<()> {
        let ok_id = !doc_id.is_empty() && doc_id.len() <= 64 && doc_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !ok_id {
            return Err(Error::Invalid(format!("document id not path-safe: {doc_id:?}")));
        }
        validate_rel_path(rel_path)?;
        self.conn.execute("INSERT INTO documents(doc_id, rel_path) VALUES (?1, ?2)", [doc_id, rel_path])?;
        self.write_manifest_checkpoint()
    }

    pub fn doc_state(&self, doc_id: &str) -> Result<DocState> {
        let (revision, text_sha256) = self
            .conn
            .query_row("SELECT revision, text_sha256 FROM documents WHERE doc_id = ?1", [doc_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| Error::UnknownDocument(doc_id.into()))?;
        let mut stmt = self.conn.prepare("SELECT block_id, fingerprint, scene_id FROM block_map WHERE doc_id = ?1 ORDER BY ord")?;
        let rows = stmt
            .query_map([doc_id], |r| Ok(BlockRow { block_id: r.get(0)?, fingerprint: r.get(1)?, scene_id: r.get(2)? }))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(DocState { revision, text_sha256, rows })
    }

    /// Refresh the manifest's document list and hash hints from the database.
    pub fn write_manifest_checkpoint(&mut self) -> Result<()> {
        let mut stmt = self.conn.prepare("SELECT doc_id, rel_path, text_sha256, text_size FROM documents ORDER BY rel_path")?;
        let documents = stmt
            .query_map([], |r| {
                Ok(ManifestDoc { doc_id: r.get(0)?, path: r.get(1)?, sha256: r.get(2)?, size: r.get::<_, Option<i64>>(3)?.map(|n| n as u64) })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(stmt);
        self.manifest.documents = documents;
        self.manifest.last_written_by = stamp();
        self.manifest.write(&self.root.join(MANIFEST_FILE))
    }
}

fn stamp() -> AppStamp {
    AppStamp { app: APP_NAME.into(), app_version: APP_VERSION.into(), db_user_version: schema::LATEST }
}

/// Rollback-journal mode on purpose: one file at rest, no `-wal`/`-shm` for a sync client to tear apart.
fn configure(conn: &Connection) -> Result<()> {
    let mode: String = conn.pragma_update_and_check(None, "journal_mode", "DELETE", |r| r.get(0))?;
    if !mode.eq_ignore_ascii_case("delete") {
        return Err(Error::Invalid(format!("journal_mode is {mode}")));
    }
    conn.pragma_update(None, "synchronous", "FULL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    Ok(())
}

/// Package-relative document path: `scripts/...`, forward slashes, no traversal, portable names (ARCH-050, QA-017).
pub fn validate_rel_path(p: &str) -> Result<()> {
    let bad = |why: &str| Err(Error::Invalid(format!("unsafe path {p:?}: {why}")));
    if p.is_empty() || p.len() > 200 {
        return bad("empty or too long");
    }
    if p.contains('\\') || p.contains(':') || p.starts_with('/') || p.chars().any(|c| c.is_control()) {
        return bad("separator, drive or control character");
    }
    let mut comps = p.split('/');
    if comps.next() != Some("scripts") {
        return bad("documents live under scripts/");
    }
    let mut any = false;
    for c in comps {
        any = true;
        let stem = c.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit());
        if c.is_empty() || c == "." || c == ".." || c.ends_with('.') || c.ends_with(' ') || reserved {
            return bad("component not portable");
        }
    }
    if !any {
        return bad("no file name");
    }
    Ok(())
}
