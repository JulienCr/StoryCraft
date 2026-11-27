//! `user_version` migrations: backup first, one transaction per version, refuse newer schemas.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use rusqlite::Connection;
use storycraft_project_spike::schema;
use storycraft_project_spike::{DB_FILE, Error, IdentityRows, OpenOptions, Project, SaveOptions, sha256_hex};

/// A package whose database is at schema v1 with one document and two blocks.
fn v1_package(dir: &Path) {
    drop(create(dir));
    let conn = Connection::open(dir.join(DB_FILE)).unwrap();
    conn.execute_batch(
        "DROP TABLE save_journal; DROP TABLE block_map; DROP TABLE tombstones; DROP TABLE documents;
         PRAGMA user_version = 0;",
    )
    .unwrap();
    conn.execute_batch(schema::V1).unwrap();
    fs::write(dir.join(REL), old_text()).unwrap();
    conn.execute(
        "INSERT INTO documents(doc_id, rel_path, revision, text_sha256, text_size) VALUES ('doc1', 'scripts/piece.fountain', 3, ?1, ?2)",
        (sha256_hex(&old_text()), old_text().len() as i64),
    )
    .unwrap();
    conn.execute_batch(
        "INSERT INTO block_map(doc_id, ord, block_id, fingerprint) VALUES ('doc1', 0, 'b-01', 'fp-a'), ('doc1', 1, 'b-02', 'fp-b');
         PRAGMA user_version = 1;",
    )
    .unwrap();
}

fn version(dir: &Path) -> u32 {
    let conn = Connection::open(dir.join(DB_FILE)).unwrap();
    schema::user_version(&conn).unwrap()
}

fn columns(dir: &Path, table: &str) -> Vec<String> {
    let conn = Connection::open(dir.join(DB_FILE)).unwrap();
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})")).unwrap();
    stmt.query_map([], |r| r.get::<_, String>(1)).unwrap().map(Result::unwrap).collect()
}

fn db_backups(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir.join("backups/db")).unwrap().flatten().map(|e| e.path()).collect()
}

#[test]
fn v1_to_v2_keeps_data_and_leaves_a_v1_backup() {
    let dir = tempfile::tempdir().unwrap();
    v1_package(dir.path());
    let p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    assert_eq!(p.db_user_version().unwrap(), 2);
    let state = p.doc_state(DOC).unwrap();
    assert_eq!(state.revision, 3);
    assert_eq!(state.rows.iter().map(|r| r.block_id.as_str()).collect::<Vec<_>>(), ["b-01", "b-02"]);
    assert!(state.rows.iter().all(|r| r.scene_id.is_none()));

    let backups = db_backups(dir.path());
    assert_eq!(backups.len(), 1);
    let old = Connection::open(&backups[0]).unwrap();
    assert_eq!(schema::user_version(&old).unwrap(), 1);
    let n: i64 = old.query_row("SELECT count(*) FROM block_map", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 2);
    assert!(!columns(dir.path(), "block_map").is_empty());
}

#[test]
fn failure_in_the_middle_of_a_migration_rolls_back() {
    for fail_after in 1..=3 {
        let dir = tempfile::tempdir().unwrap();
        v1_package(dir.path());
        let before = columns(dir.path(), "block_map");
        let opts = OpenOptions { fail_migration_after: Some(fail_after), ..Default::default() };
        let err = Project::open(dir.path(), &opts).err().expect("migration must fail");
        assert!(matches!(err, Error::MigrationFailed { to: 2, step } if step == fail_after), "{err:?}");

        assert_eq!(version(dir.path()), 1, "version rolled back (fail_after={fail_after})");
        assert_eq!(columns(dir.path(), "block_map"), before, "schema rolled back (fail_after={fail_after})");
        assert_eq!(db_backups(dir.path()).len(), 1, "backup was taken before the attempt");

        // The next launch migrates cleanly and takes a second backup.
        let p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
        assert_eq!(p.db_user_version().unwrap(), 2);
        assert_eq!(db_backups(dir.path()).len(), 2);
    }
}

#[test]
fn a_migrated_project_saves_normally() {
    let dir = tempfile::tempdir().unwrap();
    v1_package(dir.path());
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    // The v1 stat cache is empty (mtime 0): the first save hashes the file instead of trusting it.
    let mut rows = IdentityRows { blocks: vec![row("b-01", "fp-a", "s-1"), row("b-02", "fp-b", "s-1")], tombstones: vec![] };
    rows.blocks.push(row("b-09", "fp-z", "s-2"));
    let out = p.save(DOC, 3, &new_text(), &rows, &SaveOptions::default()).unwrap();
    assert_eq!(out.revision, 4);
    assert_eq!(p.doc_state(DOC).unwrap().rows, rows.blocks);
    assert_eq!(read_target(dir.path()), Some(new_text()));
}

#[test]
fn a_newer_schema_is_refused_for_writing_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    drop(create(dir.path()));
    Connection::open(dir.path().join(DB_FILE)).unwrap().pragma_update(None, "user_version", 99).unwrap();
    let before = fs::read(dir.path().join(DB_FILE)).unwrap();

    let err = Project::open(dir.path(), &OpenOptions::default()).err().expect("must refuse");
    assert!(matches!(err, Error::NewerSchema { found: 99, supported: 2 }), "{err:?}");
    assert_eq!(fs::read(dir.path().join(DB_FILE)).unwrap(), before);
    assert!(db_backups(dir.path()).is_empty());

    let ro = Project::open(dir.path(), &OpenOptions { read_only: true, ..Default::default() }).unwrap();
    assert_eq!(ro.db_user_version().unwrap(), 99);
}

#[test]
fn read_only_open_does_not_migrate() {
    let dir = tempfile::tempdir().unwrap();
    v1_package(dir.path());
    let err = Project::open(dir.path(), &OpenOptions { read_only: true, ..Default::default() }).err().expect("must refuse");
    assert!(matches!(err, Error::NeedsMigration { found: 1, target: 2 }), "{err:?}");
    assert_eq!(version(dir.path()), 1);
}

#[test]
fn a_garbled_database_is_reported_as_corrupt_not_opened() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    fs::write(dir.path().join(DB_FILE), vec![0x5a; 8192]).unwrap();
    let err = Project::open(dir.path(), &OpenOptions::default()).err().expect("must refuse");
    assert!(matches!(err, Error::Corrupt(_)), "{err:?}");
    // The Fountain text, which is canonical, is still there.
    assert_eq!(read_target(dir.path()), Some(old_text()));
}
