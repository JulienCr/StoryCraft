//! Restore the project database from a copy in `backups/db/` (ADR-003 section 9.5, step 5).
//!
//! The Fountain text is never touched. The copy replaces `storycraft.sqlite` atomically; the caller
//! reopens the package, which reconciles identity with the text on disk (ADR-001, steps b to d).

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use crate::error::{Error, Result, invalid};
use crate::project::DB_FILE;
use crate::schema::{self, MIGRATIONS, Migration};

const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// Where a copy in `backups/db/` comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DbBackupKind {
    /// Taken before a schema migration.
    PreMigration,
    /// The daily snapshot of a clean close.
    Daily,
    /// The database a restore replaced.
    SafetyCopy,
}

/// One restorable copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbBackup {
    pub path: PathBuf,
    pub kind: DbBackupKind,
    /// `user_version` read from the file header; `None` when the file is not a SQLite database.
    pub schema_version: Option<u32>,
    pub taken_at_ms: i64,
    pub size: u64,
}

/// What a restore did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbRestore {
    /// The database that was replaced, kept in `backups/db/`; `None` when there was none.
    pub safety_copy: Option<PathBuf>,
    /// Schema of the restored copy: older than this build means the next open migrates it again.
    pub schema_version: u32,
}

/// A point of the restore where a crash can be injected (`fault-injection` only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreStep {
    /// The safety copy is published; nothing else happened yet.
    SafetyCopied,
    /// The restored file is complete and validated next to the database; not renamed yet.
    TempReady,
    /// The old database's `-journal`/`-wal`/`-shm` are set aside; the database is not replaced yet.
    SidecarsMoved,
    /// The database is replaced; the directory entry is not flushed.
    Renamed,
}

impl RestoreStep {
    pub fn from_name(s: &str) -> Option<RestoreStep> {
        match s {
            "safety-copied" => Some(RestoreStep::SafetyCopied),
            "temp-ready" => Some(RestoreStep::TempReady),
            "sidecars-moved" => Some(RestoreStep::SidecarsMoved),
            "renamed" => Some(RestoreStep::Renamed),
            _ => None,
        }
    }
}

/// One-shot crash at `at` (`fault-injection` only).
#[cfg(feature = "fault-injection")]
#[derive(Clone, Copy, Debug)]
pub struct RestoreFault {
    pub at: RestoreStep,
    pub mode: crate::fault::FaultMode,
}

/// The schema versions this build can restore and, for tests, a crash to inject.
#[derive(Clone, Debug)]
pub struct RestoreOptions {
    pub migrations: &'static [Migration],
    #[cfg(feature = "fault-injection")]
    pub fault: Option<RestoreFault>,
}

impl Default for RestoreOptions {
    fn default() -> Self {
        RestoreOptions {
            migrations: MIGRATIONS,
            #[cfg(feature = "fault-injection")]
            fault: None,
        }
    }
}

/// `(kind, epoch ms)` of a file name the application gave to a copy: `storycraft.snap.<ms>[-n].sqlite`,
/// `storycraft.v<schema>.<ms>[-n].sqlite` (before a migration) or `storycraft.pre-restore.<ms>[-n].sqlite`.
fn parse_name(name: &str) -> Option<(DbBackupKind, i64)> {
    let stem = name.strip_suffix(".sqlite")?.strip_prefix("storycraft.")?;
    let ms = |s: &str| s.split('-').next()?.parse::<i64>().ok();
    if let Some(rest) = stem.strip_prefix("snap.") {
        return Some((DbBackupKind::Daily, ms(rest)?));
    }
    if let Some(rest) = stem.strip_prefix("pre-restore.") {
        return Some((DbBackupKind::SafetyCopy, ms(rest)?));
    }
    let (version, rest) = stem.strip_prefix('v')?.split_once('.')?;
    version.parse::<u32>().ok()?;
    Some((DbBackupKind::PreMigration, ms(rest)?))
}

/// `user_version` from the SQLite header (offset 60), without opening the database.
fn header_version(path: &Path) -> Option<u32> {
    let mut head = [0u8; 64];
    File::open(path).ok()?.read_exact(&mut head).ok()?;
    (head[..16] == SQLITE_MAGIC[..]).then(|| u32::from_be_bytes([head[60], head[61], head[62], head[63]]))
}

fn backups_dir(root: &Path) -> PathBuf {
    root.join("backups").join("db")
}

/// The copies in `<root>/backups/db/`, newest first. Files that do not follow the naming scheme are left out.
pub fn list_db_backups(root: &Path) -> Result<Vec<DbBackup>> {
    let entries = match fs::read_dir(backups_dir(root)) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut found: Vec<DbBackup> = entries
        .flatten()
        .filter_map(|e| {
            let (kind, taken_at_ms) = parse_name(&e.file_name().to_string_lossy())?;
            let meta = e.metadata().ok().filter(fs::Metadata::is_file)?;
            Some(DbBackup { schema_version: header_version(&e.path()), path: e.path(), kind, taken_at_ms, size: meta.len() })
        })
        .collect();
    found.sort_by(|a, b| b.taken_at_ms.cmp(&a.taken_at_ms).then_with(|| b.path.cmp(&a.path)));
    Ok(found)
}

/// Open `path` read-only and run the checks `Project::open` runs: `quick_check`, a schema this build knows.
fn validate(path: &Path, migrations: &[Migration]) -> Result<u32> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| Error::Corrupt(e.to_string()))?;
    match conn.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)) {
        Ok(s) if s == "ok" => {}
        Ok(s) => return Err(Error::Corrupt(s)),
        Err(e) => return Err(Error::Corrupt(e.to_string())),
    }
    let found = schema::user_version(&conn)?;
    if found == 0 {
        return Err(Error::Corrupt("user_version is 0: not a StoryCraft database".into()));
    }
    let supported = schema::latest(migrations);
    if found > supported {
        return Err(Error::NewerSchema { found, supported });
    }
    Ok(found)
}

/// Check that `backup` is one of the copies of `root` and can be restored by this build.
pub fn inspect_db_backup(root: &Path, backup: &Path, opts: &RestoreOptions) -> Result<DbBackup> {
    let dir = fs::canonicalize(backups_dir(root)).map_err(|_| Error::Invalid("this project has no database backups".into()))?;
    let path = fs::canonicalize(backup)?;
    let named = path.file_name().and_then(|n| n.to_str()).and_then(parse_name);
    let Some((kind, taken_at_ms)) = named.filter(|_| path.parent() == Some(dir.as_path())) else {
        return invalid(format!("{} is not one of this project's database backups", backup.display()));
    };
    let schema_version = validate(&path, opts.migrations)?;
    Ok(DbBackup { size: fs::metadata(&path)?.len(), path, kind, schema_version: Some(schema_version), taken_at_ms })
}

#[cfg(feature = "fault-injection")]
fn reach(opts: &RestoreOptions, step: RestoreStep) -> Result<()> {
    match opts.fault {
        Some(f) if f.at == step => match f.mode {
            crate::fault::FaultMode::Error => Err(Error::Io(std::io::Error::other(format!("injected crash at {step:?}")))),
            crate::fault::FaultMode::Abort => std::process::abort(),
        },
        _ => Ok(()),
    }
}

#[cfg(not(feature = "fault-injection"))]
fn reach(_: &RestoreOptions, _: RestoreStep) -> Result<()> {
    Ok(())
}

/// Copy the current database into `dir` under a name no rotation touches: `VACUUM INTO` when it passes
/// `quick_check`, the raw bytes otherwise (a damaged file is what the author may want to inspect later).
fn keep_current(root: &Path, dir: &Path) -> Result<Option<PathBuf>> {
    let db = root.join(DB_FILE);
    if !db.is_file() {
        return Ok(None);
    }
    let stem = format!("storycraft.pre-restore.{}", crate::now_ms());
    fs::create_dir_all(dir)?;
    let intact = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .ok()
        .filter(|c| c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)).is_ok_and(|s| s == "ok"));
    if let Some(conn) = intact
        && let Ok(copy) = schema::backup_database(&conn, dir, &stem)
    {
        return Ok(Some(copy));
    }
    let dest = schema::unique_dest(dir, &stem);
    let tmp = dest.with_extension(format!("{}.sc-tmp", std::process::id()));
    fs::copy(&db, &tmp)?;
    schema::publish(&tmp, &dest)?;
    Ok(Some(dest))
}

/// Write the restored database next to the live one: a byte copy without the journal of any save the
/// copy was in the middle of (that save belongs to the timeline the author is leaving), then validated.
fn stage(backup: &Path, tmp: &Path, migrations: &[Migration]) -> Result<u32> {
    let _ = fs::remove_file(tmp);
    std::io::copy(&mut File::open(backup)?, &mut File::create(tmp)?)?;
    Connection::open_with_flags(tmp, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .and_then(|c| c.execute("DELETE FROM save_journal", []).map(|_| ()))
        .map_err(|e| Error::Corrupt(e.to_string()))?;
    fs::OpenOptions::new().write(true).open(tmp)?.sync_all()?;
    validate(tmp, migrations)
}

/// Let SQLite finish what an interrupted writer left: any read of a read-write connection rolls a hot
/// journal back. What is set aside next is then not needed by the old database to be whole.
fn settle(db: &Path) {
    if let Ok(conn) = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_WRITE) {
        let _ = conn.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0));
    }
}

/// `path` plus a SQLite sidecar suffix: `storycraft.sqlite-journal`.
fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Move the `-journal`/`-wal`/`-shm` of `from` next to `to`, undoing the moves already made if one fails.
/// A hot journal left beside the old file would be replayed into the restored one at the next open.
fn move_sidecars(from: &Path, to: &Path) -> Result<()> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for suffix in ["-journal", "-wal", "-shm"] {
        let (src, dst) = (sidecar(from, suffix), sidecar(to, suffix));
        if !src.is_file() {
            continue;
        }
        if let Some(dir) = dst.parent() {
            fs::create_dir_all(dir)?;
        }
        if let Err(e) = fs::rename(&src, &dst) {
            for (src, dst) in moved.into_iter().rev() {
                let _ = fs::rename(dst, src);
            }
            return Err(e.into());
        }
        moved.push((src, dst));
    }
    Ok(())
}

fn replace(from: &Path, to: &Path) -> Result<()> {
    storycraft_fs::replace(from, to).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => Error::TargetBusy { path: to.to_path_buf() },
        _ => e.into(),
    })
}

/// Replace `<root>/storycraft.sqlite` with `backup`, keeping a safety copy of the current one first.
/// The project must not be open: the file is replaced under it. A refused or failed restore leaves the
/// current database as it was; a crash leaves the old file or the restored one, whole. Its sidecars
/// (`-journal`, `-wal`, `-shm`) are moved next to the safety copy, never deleted.
pub fn restore_db_backup(root: &Path, backup: &Path, opts: &RestoreOptions) -> Result<DbRestore> {
    let info = inspect_db_backup(root, backup, opts)?;
    settle(&root.join(DB_FILE));
    let safety_copy = keep_current(root, &backups_dir(root))?;
    reach(opts, RestoreStep::SafetyCopied)?;
    let db = root.join(DB_FILE);
    let tmp = root.join(format!("{DB_FILE}.{}.restore.sc-tmp", std::process::id()));
    let schema_version = stage(&info.path, &tmp, opts.migrations).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    reach(opts, RestoreStep::TempReady)?;
    let aside = safety_copy.clone().unwrap_or_else(|| backups_dir(root).join(format!("storycraft.pre-restore.{}.sqlite", crate::now_ms())));
    move_sidecars(&db, &aside).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    if let Err(e) = reach(opts, RestoreStep::SidecarsMoved).and_then(|()| replace(&tmp, &db)) {
        let _ = fs::remove_file(&tmp);
        let _ = move_sidecars(&aside, &db);
        return Err(e);
    }
    reach(opts, RestoreStep::Renamed)?;
    let _ = storycraft_fs::sync_dir(root);
    Ok(DbRestore { safety_copy, schema_version })
}
