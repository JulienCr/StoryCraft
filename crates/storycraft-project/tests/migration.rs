//! `user_version` migrations: backup first, one transaction per version, refuse newer schemas.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::*;
use rusqlite::Connection;
use storycraft_project::schema::{self, BROKEN_TEST_MIGRATIONS, MIGRATIONS, Migration, TEST_MIGRATIONS};
use storycraft_project::{DB_FILE, Error, FaultMode, MigrationFault, OpenOptions, Project, SaveOptions};

fn with(migrations: &'static [Migration]) -> OpenOptions {
    OpenOptions { migrations, ..OpenOptions::default() }
}

/// A package at the production schema (v3) holding a saved document.
fn v3_package(dir: &Path) {
    drop(seeded(dir));
}

fn version(dir: &Path) -> u32 {
    schema::user_version(&Connection::open(dir.join(DB_FILE)).unwrap()).unwrap()
}

fn columns(dir: &Path, table: &str) -> Vec<String> {
    let conn = Connection::open(dir.join(DB_FILE)).unwrap();
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})")).unwrap();
    stmt.query_map([], |r| r.get::<_, String>(1)).unwrap().map(Result::unwrap).collect()
}

fn has_table(dir: &Path, table: &str) -> bool {
    let conn = Connection::open(dir.join(DB_FILE)).unwrap();
    conn.query_row("SELECT count(*) FROM sqlite_master WHERE name = ?1", [table], |r| r.get::<_, i64>(0)).unwrap() > 0
}

fn db_backups(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir.join("backups/db")).unwrap().flatten().map(|e| e.path()).collect()
}

#[test]
fn v3_to_v4_keeps_data_and_leaves_a_v3_backup() {
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    let mut p = Project::open(dir.path(), &with(TEST_MIGRATIONS)).unwrap();
    assert_eq!(p.db_user_version().unwrap(), 4);
    p.recover().unwrap();
    let state = p.doc_state(DOC).unwrap();
    assert_eq!(state.revision, 1);
    assert_eq!(state.rows, old_rows().blocks);
    assert_eq!(p.side_row(NOTES, "n1").unwrap(), side_after_old().0);
    assert!(columns(dir.path(), "documents").contains(&"test_label".to_string()));
    assert!(has_table(dir.path(), "test_extra"));
    assert_eq!(p.manifest().last_written_by.db_user_version, 4, "the manifest stamp follows the schema");
    assert_eq!(p.manifest().created_by.db_user_version, 3);

    let backups = db_backups(dir.path());
    assert_eq!(backups.len(), 1);
    let old = Connection::open(&backups[0]).unwrap();
    assert_eq!(schema::user_version(&old).unwrap(), 3);
    let n: i64 = old.query_row("SELECT count(*) FROM block_map", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 3);
    assert!(!columns(dir.path(), "documents").is_empty());
    assert!(
        !old.prepare("PRAGMA table_info(documents)").unwrap().query_map([], |r| r.get::<_, String>(1)).unwrap().any(|c| c.unwrap() == "test_label")
    );
}

#[test]
fn failure_in_the_middle_of_a_migration_rolls_back() {
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    let before = columns(dir.path(), "documents");

    // The third statement of v4 is invalid SQL: the first two have run inside the transaction and must vanish.
    let err = Project::open(dir.path(), &with(BROKEN_TEST_MIGRATIONS)).err().expect("migration must fail");
    assert!(matches!(err, Error::MigrationFailed { to: 4, step: 3, .. }), "{err:?}");
    assert_eq!(version(dir.path()), 3);
    assert_eq!(columns(dir.path(), "documents"), before, "ALTER TABLE rolled back");
    assert!(!has_table(dir.path(), "test_extra"), "CREATE TABLE rolled back");
    assert_eq!(db_backups(dir.path()).len(), 1, "backup was taken before the attempt");

    // The next launch migrates cleanly and takes a second backup.
    let p = Project::open(dir.path(), &with(TEST_MIGRATIONS)).unwrap();
    assert_eq!(p.db_user_version().unwrap(), 4);
    assert_eq!(db_backups(dir.path()).len(), 2);
}

#[test]
fn an_injected_error_after_any_statement_rolls_back() {
    for after_statements in 1..=3 {
        let dir = tempfile::tempdir().unwrap();
        v3_package(dir.path());
        let before = columns(dir.path(), "documents");
        let opts = OpenOptions { migration_fault: Some(MigrationFault { after_statements, mode: FaultMode::Error }), ..with(TEST_MIGRATIONS) };
        let err = Project::open(dir.path(), &opts).err().expect("must fail");
        assert!(matches!(err, Error::MigrationFailed { to: 4, step, .. } if step == after_statements), "{err:?}");
        assert_eq!(version(dir.path()), 3, "after {after_statements} statements");
        assert_eq!(columns(dir.path(), "documents"), before);
        assert!(!has_table(dir.path(), "test_extra"));
        assert_eq!(Project::open(dir.path(), &with(TEST_MIGRATIONS)).unwrap().db_user_version().unwrap(), 4);
    }
}

#[test]
fn a_process_killed_in_the_middle_of_a_migration_leaves_the_old_schema_and_the_data() {
    for after_statements in 1..=3 {
        let dir = tempfile::tempdir().unwrap();
        v3_package(dir.path());
        let before = columns(dir.path(), "documents");
        let status = Command::new(env!("CARGO_BIN_EXE_storycraft-project-crash"))
            .args(["migrate", dir.path().to_str().unwrap(), &after_statements.to_string()])
            .status()
            .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            assert_eq!(status.signal(), Some(6), "{status:?}");
        }
        #[cfg(windows)]
        assert_eq!(status.code().map(|c| c as u32), Some(0xC000_0409), "{status:?}");

        // A killed process leaves SQLite's hot journal behind; the next open rolls it back.
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        assert_eq!(schema::user_version(&conn).unwrap(), 3, "after {after_statements} statements");
        drop(conn);
        assert_eq!(columns(dir.path(), "documents"), before);
        assert_eq!(db_backups(dir.path()).len(), 1);
        let p = Project::open(dir.path(), &with(TEST_MIGRATIONS)).unwrap();
        assert_eq!(p.db_user_version().unwrap(), 4);
        assert_eq!(p.doc_state(DOC).unwrap().rows, old_rows().blocks);
    }
}

#[test]
fn a_newer_schema_is_refused_for_writing_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    drop(Project::open(dir.path(), &with(TEST_MIGRATIONS)).unwrap());
    let before = fs::read(dir.path().join(DB_FILE)).unwrap();
    let backups = db_backups(dir.path()).len();

    // This build only knows schema 3; the package is at 4.
    let err = Project::open(dir.path(), &OpenOptions::default()).err().expect("must refuse");
    assert!(matches!(err, Error::NewerSchema { found: 4, supported: 3 }), "{err:?}");
    assert_eq!(fs::read(dir.path().join(DB_FILE)).unwrap(), before, "not a byte written");
    assert_eq!(db_backups(dir.path()).len(), backups);

    // Read-only is allowed, and cannot write or repair.
    let mut ro = Project::open(dir.path(), &OpenOptions { read_only: true, ..OpenOptions::default() }).unwrap();
    assert_eq!(ro.db_user_version().unwrap(), 4);
    assert_eq!(ro.doc_state(DOC).unwrap().rows, old_rows().blocks);
    assert!(matches!(ro.recover(), Err(Error::ReadOnlyProject)));
    assert!(matches!(ro.save(DOC, 1, &follow_up(&[]), &SaveOptions::default()), Err(Error::ReadOnlyProject)));
    drop(ro);
    assert_eq!(fs::read(dir.path().join(DB_FILE)).unwrap(), before);
}

#[test]
fn a_far_future_schema_is_refused_the_same_way() {
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    Connection::open(dir.path().join(DB_FILE)).unwrap().pragma_update(None, "user_version", 99).unwrap();
    let err = Project::open(dir.path(), &OpenOptions::default()).err().expect("must refuse");
    assert!(matches!(err, Error::NewerSchema { found: 99, supported: 3 }), "{err:?}");
}

#[test]
fn read_only_open_does_not_migrate() {
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    let err = Project::open(dir.path(), &OpenOptions { read_only: true, ..with(TEST_MIGRATIONS) }).err().expect("must refuse");
    assert!(matches!(err, Error::NeedsMigration { found: 3, target: 4 }), "{err:?}");
    assert_eq!(version(dir.path()), 3);
    assert!(db_backups(dir.path()).is_empty());
}

#[test]
fn restoring_the_pre_migration_backup_lets_the_older_build_open_it_again() {
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    drop(Project::open(dir.path(), &with(TEST_MIGRATIONS)).unwrap());
    assert!(matches!(Project::open(dir.path(), &OpenOptions::default()).err(), Some(Error::NewerSchema { .. })));

    let backup = db_backups(dir.path()).pop().unwrap();
    fs::copy(&backup, dir.path().join(DB_FILE)).unwrap();
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    assert_eq!(p.db_user_version().unwrap(), 3);
    assert_eq!(p.doc_state(DOC).unwrap().rows, old_rows().blocks);
    assert_eq!(p.side_row(NOTES, "n1").unwrap(), side_after_old().0);
}

#[test]
fn a_migrated_project_saves_normally() {
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    let mut p = Project::open(dir.path(), &with(TEST_MIGRATIONS)).unwrap();
    p.recover().unwrap();
    let out = p.save(DOC, 1, &new_request(new_rows(), Some(serde_json::json!({"v": 1}))), &SaveOptions::default()).unwrap();
    assert_eq!(out.revision, 2);
    assert_eq!(read_target(dir.path()), Some(new_text()));
}

/// X4 (ADR-003 section 11.2).
#[test]
fn a_garbled_database_is_reported_as_corrupt_not_opened() {
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    let big = fs::read(dir.path().join(DB_FILE)).unwrap();
    assert!(big.len() > 8192);
    for garbled in [vec![0x5a; 8192], Vec::new(), big[..100].to_vec()] {
        fs::write(dir.path().join(DB_FILE), &garbled).unwrap();
        let err = Project::open(dir.path(), &OpenOptions::default()).err().expect("must refuse");
        assert!(matches!(err, Error::Corrupt(_)), "{} bytes: {err:?}", garbled.len());
    }
    // The Fountain text, which is canonical, is still there.
    assert_eq!(read_target(dir.path()), Some(old_text()));
}

#[test]
fn a_foreign_sqlite_file_with_no_user_version_is_not_adopted() {
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    fs::remove_file(dir.path().join(DB_FILE)).unwrap();
    Connection::open(dir.path().join(DB_FILE)).unwrap().execute_batch("CREATE TABLE other(x)").unwrap();
    let err = Project::open(dir.path(), &OpenOptions::default()).err().expect("must refuse");
    assert!(matches!(err, Error::Corrupt(_)), "{err:?}");
}

#[test]
fn a_migration_list_with_a_gap_is_refused() {
    static GAP: [Migration; 4] = [MIGRATIONS[0], MIGRATIONS[1], MIGRATIONS[2], Migration { to: 5, steps: &["SELECT 1"] }];
    let dir = tempfile::tempdir().unwrap();
    v3_package(dir.path());
    let err = Project::open(dir.path(), &with(&GAP)).err().expect("must refuse");
    assert!(matches!(err, Error::Invalid(_)), "{err:?}");
    assert_eq!(version(dir.path()), 3);
}
