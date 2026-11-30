//! Restoring the project database from `backups/db/` (ADR-003 section 9.5 step 5, row X4): the rows come
//! back, the current database is kept first, the text is never written, a crash leaves one whole database.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

use common::*;
use rusqlite::Connection;
use storycraft_project::schema::TEST_MIGRATIONS;
use storycraft_project::{
    BackupPolicy, DB_FILE, DbBackupKind, Error, Fault, FaultMode, OpenOptions, Project, RecoveryAction, RestoreFault, RestoreOptions, RestoreStep,
    SaveOptions, Step, inspect_db_backup, list_db_backups, restore_db_backup,
};

const DAY: i64 = 86_400_000;

fn v4() -> RestoreOptions {
    RestoreOptions { migrations: TEST_MIGRATIONS, ..RestoreOptions::default() }
}

fn crash_at(at: RestoreStep) -> RestoreOptions {
    RestoreOptions { fault: Some(RestoreFault { at, mode: FaultMode::Error }), ..RestoreOptions::default() }
}

fn db_dir(dir: &Path) -> PathBuf {
    dir.join("backups/db")
}

fn db_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(db_dir(dir)).unwrap().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

/// A package at revision 1 (n1 = 1) with a daily snapshot of that state, then saved to revision 2 (n1 = 2, n2 added).
/// Returns the snapshot. The project is closed.
fn with_snapshot_then_newer_save(dir: &Path) -> PathBuf {
    let mut p = seeded(dir);
    let snapshot = p.snapshot_database(&BackupPolicy::default(), 10 * DAY).unwrap().expect("a snapshot");
    p.save(DOC, 1, &new_request(new_rows(), Some(serde_json::json!({"v": 1}))), &SaveOptions::default()).unwrap();
    assert_eq!(side_state(&p), side_after_new());
    snapshot
}

fn assert_aborted(status: ExitStatus, what: &str) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(6), "child did not abort at {what}: {status:?}");
    }
    #[cfg(windows)]
    assert_eq!(status.code().map(|c| c as u32), Some(0xC000_0409), "child did not abort at {what}: {status:?}");
}

fn user_version(path: &Path) -> u32 {
    storycraft_project::schema::user_version(&Connection::open(path).unwrap()).unwrap()
}

#[test]
fn restoring_a_backup_brings_back_its_rows_and_keeps_a_copy_of_the_current_db() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = with_snapshot_then_newer_save(dir.path());

    let done = restore_db_backup(dir.path(), &snapshot, &RestoreOptions::default()).unwrap();

    let copy = done.safety_copy.expect("the current database is kept first");
    assert_eq!(copy.parent().unwrap(), db_dir(dir.path()));
    let kept = Connection::open(&copy).unwrap();
    let n2: i64 = kept.query_row("SELECT count(*) FROM side_rows WHERE tbl = ?1 AND row_id = 'n2'", [NOTES], |r| r.get(0)).unwrap();
    assert_eq!(n2, 1, "the safety copy is the state before the restore");
    assert_eq!(user_version(&copy), 3);

    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    assert_eq!(side_state(&p), side_after_old());
    assert_eq!(p.doc_state(DOC).unwrap().rows, old_rows().blocks);
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    let listed = list_db_backups(dir.path()).unwrap();
    assert!(listed.iter().any(|b| b.path == copy && b.kind == DbBackupKind::SafetyCopy));
    assert!(listed.iter().any(|b| b.path == snapshot && b.kind == DbBackupKind::Daily), "the copy it came from stays");
}

#[test]
fn a_backup_newer_than_this_build_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    let mut p = Project::open(dir.path(), &OpenOptions { migrations: TEST_MIGRATIONS, ..OpenOptions::default() }).unwrap();
    p.recover().unwrap();
    let newer = p.snapshot_database(&BackupPolicy::default(), 10 * DAY).unwrap().unwrap();
    drop(p);
    assert_eq!(user_version(&newer), 4);
    let (db, files) = (fs::read(dir.path().join(DB_FILE)).unwrap(), db_files(dir.path()));

    let err = restore_db_backup(dir.path(), &newer, &RestoreOptions::default()).unwrap_err();

    assert!(matches!(err, Error::NewerSchema { found: 4, supported: 3 }), "{err:?}");
    assert_eq!(fs::read(dir.path().join(DB_FILE)).unwrap(), db, "the database was not touched");
    assert_eq!(db_files(dir.path()), files, "no safety copy for a refused restore");
    assert!(matches!(inspect_db_backup(dir.path(), &newer, &RestoreOptions::default()), Err(Error::NewerSchema { .. })));
    assert!(restore_db_backup(dir.path(), &newer, &v4()).is_ok(), "a build that knows schema 4 accepts it");
}

#[test]
fn an_older_backup_is_migrated_on_restore() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    drop(Project::open(dir.path(), &OpenOptions { migrations: TEST_MIGRATIONS, ..OpenOptions::default() }).unwrap());
    let pre_migration = list_db_backups(dir.path()).unwrap().into_iter().find(|b| b.kind == DbBackupKind::PreMigration).expect("a v3 copy");
    assert_eq!(pre_migration.schema_version, Some(3));

    let done = restore_db_backup(dir.path(), &pre_migration.path, &v4()).unwrap();
    assert_eq!(done.schema_version, 3);
    assert_eq!(user_version(&dir.path().join(DB_FILE)), 3, "restored as it was");

    let mut p = Project::open(dir.path(), &OpenOptions { migrations: TEST_MIGRATIONS, ..OpenOptions::default() }).unwrap();
    p.recover().unwrap();
    assert_eq!(p.db_user_version().unwrap(), 4, "the normal open migrates it again");
    assert_eq!(p.doc_state(DOC).unwrap().rows, old_rows().blocks);
    assert_eq!(side_state(&p), side_after_old());
}

#[test]
fn a_crash_before_the_rename_leaves_the_current_db() {
    for at in [RestoreStep::SafetyCopied, RestoreStep::TempReady] {
        let dir = tempfile::tempdir().unwrap();
        let snapshot = with_snapshot_then_newer_save(dir.path());
        let before = fs::read(dir.path().join(DB_FILE)).unwrap();

        let err = restore_db_backup(dir.path(), &snapshot, &crash_at(at)).unwrap_err();
        assert!(err.to_string().contains("injected"), "{err:?}");
        assert_eq!(fs::read(dir.path().join(DB_FILE)).unwrap(), before, "the database is the current one after a crash at {at:?}");

        let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
        let report = p.recover().unwrap();
        assert_eq!(side_state(&p), side_after_new(), "{at:?}");
        assert!(temp_files(dir.path()).is_empty(), "recovery sweeps the temporary file of {at:?}");
        assert_eq!(report.external_changes, Vec::<String>::new());
    }
}

#[test]
fn a_crash_after_the_rename_leaves_the_restored_db() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = with_snapshot_then_newer_save(dir.path());

    let err = restore_db_backup(dir.path(), &snapshot, &crash_at(RestoreStep::Renamed)).unwrap_err();
    assert!(err.to_string().contains("injected"), "{err:?}");

    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    assert_eq!(side_state(&p), side_after_old());
    assert!(temp_files(dir.path()).is_empty());
}

#[test]
fn a_process_killed_around_the_rename_leaves_one_whole_database() {
    for (at, restored) in [("temp-ready", false), ("renamed", true)] {
        let dir = tempfile::tempdir().unwrap();
        let snapshot = with_snapshot_then_newer_save(dir.path());
        let status = Command::new(env!("CARGO_BIN_EXE_storycraft-project-crash"))
            .args(["restore", dir.path().to_str().unwrap(), snapshot.to_str().unwrap(), at])
            .status()
            .unwrap();
        assert_aborted(status, at);

        let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
        p.recover().unwrap();
        let want = if restored { side_after_old() } else { side_after_new() };
        assert_eq!(side_state(&p), want, "after a kill at {at}");
        assert!(temp_files(dir.path()).is_empty());
    }
}

#[test]
fn restore_never_writes_the_fountain_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    // A save interrupted after its journal row: a copy of the database taken now carries that row.
    p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error }));
    p.save(DOC, 1, &new_request(new_rows(), Some(serde_json::json!({"v": 1}))), &SaveOptions::default()).unwrap_err();
    drop(p);
    let with_journal = db_dir(dir.path()).join("storycraft.snap.5.sqlite");
    fs::copy(dir.path().join(DB_FILE), &with_journal).unwrap();
    reopen(dir.path());
    // The author has since changed the file by hand: it matches neither side of the old journaled save.
    let edited = b"INT. CAFE - JOUR\r\n\r\nLe texte a change depuis.\r\n".to_vec();
    fs::write(dir.path().join(REL), &edited).unwrap();
    let mtime = fs::metadata(dir.path().join(REL)).unwrap().modified().unwrap();

    restore_db_backup(dir.path(), &with_journal, &RestoreOptions::default()).unwrap();

    assert_eq!(read_target(dir.path()), Some(edited.clone()));
    assert_eq!(fs::metadata(dir.path().join(REL)).unwrap().modified().unwrap(), mtime);
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    let report = p.recover().unwrap();
    assert!(!report.actions.iter().any(|(_, a)| *a == RecoveryAction::Diverged), "a stale journal row must not survive: {report:?}");
    assert!(report.actions.is_empty(), "{report:?}");
    assert_eq!(read_target(dir.path()), Some(edited), "recovery did not write the text either");
    assert_eq!(report.external_changes, vec![DOC.to_string()], "the edited file is reconciled like any outside edit");
}

#[test]
fn a_corrupt_current_db_is_still_copied_aside_before_restore() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = with_snapshot_then_newer_save(dir.path());
    let garbled = vec![0x5a_u8; 8192];
    fs::write(dir.path().join(DB_FILE), &garbled).unwrap();
    assert!(matches!(Project::open(dir.path(), &OpenOptions::default()).err(), Some(Error::Corrupt(_))));

    let done = restore_db_backup(dir.path(), &snapshot, &RestoreOptions::default()).unwrap();

    let copy = done.safety_copy.expect("even a damaged database is kept");
    assert_eq!(fs::read(&copy).unwrap(), garbled, "a raw copy of the damaged file");
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    assert_eq!(side_state(&p), side_after_old());
}

fn beside(file: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", file.display()))
}

/// A journal SQLite leaves alone (zeroed header: not hot), so it is still there when the restore looks.
fn unreadable_journal() -> Vec<u8> {
    vec![0; 512]
}

#[test]
fn the_old_databases_journal_is_set_aside_with_the_safety_copy_not_left_beside_the_restored_one() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = with_snapshot_then_newer_save(dir.path());
    let journal = beside(&dir.path().join(DB_FILE), "-journal");
    let planted = unreadable_journal();
    fs::write(&journal, &planted).unwrap();

    let done = restore_db_backup(dir.path(), &snapshot, &RestoreOptions::default()).unwrap();

    assert!(!journal.exists(), "a stale journal beside the restored database would be replayed into it");
    let copy = done.safety_copy.expect("the current database is kept");
    assert_eq!(fs::read(beside(&copy, "-journal")).unwrap(), planted, "nothing is deleted: the journal sits beside the safety copy");
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    assert_eq!(side_state(&p), side_after_old(), "the restored database reads its own rows");
    assert!(list_db_backups(dir.path()).unwrap().iter().all(|b| !b.path.to_string_lossy().ends_with("-journal")));
}

/// Leave `db` as a crashed writer would: uncommitted pages in the file and the hot journal that undoes them.
fn plant_hot_journal(db: &Path) {
    let conn = Connection::open(db).unwrap();
    conn.execute_batch(
        "PRAGMA cache_size = 1; BEGIN; CREATE TABLE junk(x BLOB);
         WITH RECURSIVE c(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM c WHERE i < 3000) INSERT INTO junk SELECT randomblob(900) FROM c;",
    )
    .unwrap();
    let journal = beside(db, "-journal");
    let (db_bytes, journal_bytes) = (fs::read(db).unwrap(), fs::read(&journal).unwrap());
    drop(conn);
    fs::write(db, db_bytes).unwrap();
    fs::write(&journal, journal_bytes).unwrap();
}

fn has_junk(db: &Path) -> bool {
    let conn = Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    conn.query_row("SELECT count(*) FROM sqlite_master WHERE name = 'junk'", [], |r| r.get::<_, i64>(0)).unwrap() > 0
}

#[test]
fn a_hot_journal_is_rolled_back_before_it_can_be_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = with_snapshot_then_newer_save(dir.path());
    let db = dir.path().join(DB_FILE);
    plant_hot_journal(&db);
    assert!(beside(&db, "-journal").exists());

    restore_db_backup(dir.path(), &snapshot, &crash_at(RestoreStep::SidecarsMoved)).unwrap_err();

    assert!(!beside(&db, "-journal").exists(), "nothing is left for the old database to need from a journal that moves");
    assert!(!has_junk(&db), "the uncommitted pages of the interrupted writer are rolled back, not exposed");

    let done = restore_db_backup(dir.path(), &snapshot, &RestoreOptions::default()).unwrap();
    let copy = done.safety_copy.unwrap();
    assert!(!beside(&copy, "-journal").exists() && !has_junk(&copy), "the safety copy is the recovered database");
}

#[test]
fn a_failed_replace_puts_the_old_sidecars_back_beside_the_old_database() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = with_snapshot_then_newer_save(dir.path());
    let before = fs::read(dir.path().join(DB_FILE)).unwrap();
    let journal = beside(&dir.path().join(DB_FILE), "-journal");
    fs::write(&journal, unreadable_journal()).unwrap();
    let kept = db_files(dir.path());

    let err = restore_db_backup(dir.path(), &snapshot, &crash_at(RestoreStep::SidecarsMoved)).unwrap_err();

    assert!(err.to_string().contains("injected"), "{err:?}");
    assert_eq!(fs::read(&journal).unwrap(), unreadable_journal(), "the journal is back where the old database expects it");
    assert_eq!(fs::read(dir.path().join(DB_FILE)).unwrap(), before);
    assert!(temp_files(dir.path()).is_empty());
    let after = db_files(dir.path());
    let new: Vec<_> = after.iter().filter(|f| !kept.contains(f)).collect();
    assert!(new.iter().all(|f| !f.to_string_lossy().ends_with("-journal")), "no journal left in backups/db: {new:?}");
}

#[test]
fn a_corrupt_databases_journal_is_kept_with_its_raw_copy() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = with_snapshot_then_newer_save(dir.path());
    fs::write(dir.path().join(DB_FILE), vec![0x5a_u8; 8192]).unwrap();
    fs::write(beside(&dir.path().join(DB_FILE), "-journal"), unreadable_journal()).unwrap();

    let done = restore_db_backup(dir.path(), &snapshot, &RestoreOptions::default()).unwrap();

    let copy = done.safety_copy.unwrap();
    assert_eq!(fs::read(beside(&copy, "-journal")).unwrap(), unreadable_journal());
    assert!(!beside(&dir.path().join(DB_FILE), "-journal").exists());
}

#[test]
fn a_missing_current_db_is_restored_without_a_safety_copy() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = with_snapshot_then_newer_save(dir.path());
    fs::remove_file(dir.path().join(DB_FILE)).unwrap();
    let before = db_files(dir.path());

    let done = restore_db_backup(dir.path(), &snapshot, &RestoreOptions::default()).unwrap();

    assert_eq!(done.safety_copy, None);
    assert_eq!(db_files(dir.path()), before);
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    assert_eq!(side_state(&p), side_after_old());
}

#[test]
fn a_damaged_backup_or_a_file_outside_backups_is_refused_and_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = with_snapshot_then_newer_save(dir.path());
    let bad = db_dir(dir.path()).join("storycraft.snap.7.sqlite");
    let mut bytes = fs::read(&snapshot).unwrap();
    bytes.truncate(100);
    fs::write(&bad, bytes).unwrap();
    let outside = dir.path().join("copy.sqlite");
    fs::copy(&snapshot, &outside).unwrap();
    let (db, files) = (fs::read(dir.path().join(DB_FILE)).unwrap(), db_files(dir.path()));

    assert!(matches!(restore_db_backup(dir.path(), &bad, &RestoreOptions::default()), Err(Error::Corrupt(_))));
    for path in [outside, dir.path().join(DB_FILE), db_dir(dir.path()).join("storycraft.snap.404.sqlite")] {
        assert!(restore_db_backup(dir.path(), &path, &RestoreOptions::default()).is_err(), "{}", path.display());
    }
    assert_eq!(fs::read(dir.path().join(DB_FILE)).unwrap(), db);
    assert_eq!(db_files(dir.path()), files);
}

#[test]
fn the_list_names_each_copy_by_kind_schema_and_date_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    drop(Project::open(dir.path(), &OpenOptions { migrations: TEST_MIGRATIONS, ..OpenOptions::default() }).unwrap());
    let mut p = Project::open(dir.path(), &OpenOptions { migrations: TEST_MIGRATIONS, ..OpenOptions::default() }).unwrap();
    p.recover().unwrap();
    p.snapshot_database(&BackupPolicy::default(), i64::MAX / 4).unwrap().unwrap();
    drop(p);
    fs::write(db_dir(dir.path()).join("notes.sqlite"), b"not ours").unwrap();

    let listed = list_db_backups(dir.path()).unwrap();

    let summary: Vec<_> = listed.iter().map(|b| (b.kind, b.schema_version)).collect();
    assert_eq!(summary, vec![(DbBackupKind::Daily, Some(4)), (DbBackupKind::PreMigration, Some(3))]);
    assert!(listed[0].taken_at_ms > listed[1].taken_at_ms);
    assert!(listed.iter().all(|b| b.size > 0 && b.path.is_file()));
    assert_eq!(list_db_backups(tempfile::tempdir().unwrap().path()).unwrap(), vec![], "a folder without backups lists nothing");
}
