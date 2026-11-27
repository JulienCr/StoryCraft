//! Abnormal situations X1 to X9 (ADR-003 section 11.2) and the recovery gate.

mod common;

use std::fs;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::*;
use rusqlite::Connection;
use serde_json::json;
use storycraft_project::{
    BackupPolicy, DB_FILE, Error, ExternalState, Fault, FaultMode, IdentityRows, OpenOptions, Project, RecoveryAction, SaveOptions, SaveRequest, Step,
};

fn crash_after_journal(dir: &std::path::Path) {
    let mut p = seeded(dir);
    p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error }));
    let req = new_request(new_rows(), Some(json!({"v": 1})));
    assert!(matches!(p.save(DOC, 1, &req, &SaveOptions::default()), Err(Error::Injected(Step::JournalCommitted))));
}

#[test]
fn a_block_id_inserted_by_a_pending_save_cannot_be_claimed_by_another_document() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.register_document("doc2", "scripts/other.fountain").unwrap();
    p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error }));
    assert!(p.save(DOC, 1, &new_request(new_rows(), Some(json!({"v": 1}))), &SaveOptions::default()).is_err());
    p.inject_fault(None);

    // b-04 is new in doc1's pending journal; doc2 must not be able to take it.
    let theirs = SaveRequest::new(b"other\r\n".to_vec(), IdentityRows { blocks: vec![row("b-04", "z", "s-9")], ..Default::default() });
    let err = p.save("doc2", 0, &theirs, &SaveOptions::default()).unwrap_err();
    assert!(err.to_string().contains("reserved by a pending save"), "{err}");

    let report = p.recover().unwrap();
    assert_eq!(report.actions.len(), 1, "doc1's journal still completes");
    assert_eq!(read_target(dir.path()), Some(new_text()));
}

/// X1 (ADR-003 section 11.2).
#[test]
fn diverged_file_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    crash_after_journal(dir.path());
    // Another editor saved between the crash and the next launch.
    fs::write(dir.path().join(REL), b"EDITED ELSEWHERE\n").unwrap();

    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    for _ in 0..2 {
        let report = p.recover().unwrap();
        assert_eq!(report.actions.iter().map(|(_, a)| *a).collect::<Vec<_>>(), vec![RecoveryAction::Diverged]);
        assert_eq!(read_target(dir.path()), Some(b"EDITED ELSEWHERE\n".to_vec()));
        assert_eq!(p.doc_state(DOC).unwrap().rows, old_rows().blocks, "database untouched");
        assert_eq!(side_state(&p), side_after_old(), "side rows untouched");
        let pending = p.pending_save(DOC).unwrap().expect("the journal row is kept");
        assert_eq!(pending.state, "diverged");
        assert_eq!(pending.after_text, new_text(), "our version stays recoverable while the author arbitrates");
        assert_eq!(pending.new_revision, 2);
    }
    let err = p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, Error::PendingRecovery), "{err:?}");
}

/// X2 (ADR-003 section 11.2).
#[test]
fn external_edit_before_save_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    fs::write(dir.path().join(REL), b"EDITED ELSEWHERE\n").unwrap();
    let err = p.save(DOC, 1, &new_request(new_rows(), Some(json!({"v": 1}))), &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, Error::ExternalChange { .. }), "{err:?}");
    assert_eq!(read_target(dir.path()), Some(b"EDITED ELSEWHERE\n".to_vec()));
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    assert_eq!(p.pending_save(DOC).unwrap(), None, "a refused save leaves no journal row");
    assert!(p.recover().unwrap().actions.is_empty());
}

/// X2 (ADR-003 section 11.2).
#[test]
fn touched_but_identical_file_is_not_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    std::thread::sleep(std::time::Duration::from_millis(30));
    fs::write(dir.path().join(REL), old_text()).unwrap();
    assert_eq!(p.external_state(DOC).unwrap(), ExternalState::TouchedOnly);
    p.save(DOC, 1, &new_request(new_rows(), Some(json!({"v": 1}))), &SaveOptions::default()).unwrap();
}

/// X2 inside the save: another program overwrites the file after the temporary is flushed, before the rename.
#[test]
fn an_external_overwrite_between_temp_sync_and_rename_is_never_lost() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let target = dir.path().join(REL);
    p.inject_before_replace(move || fs::write(target, b"EDITED ELSEWHERE\n").unwrap());

    let req = new_request(new_rows(), Some(json!({"v": 1})));
    let err = p.save(DOC, 1, &req, &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, Error::ExternalChange { .. }), "{err:?}");
    assert_eq!(read_target(dir.path()), Some(b"EDITED ELSEWHERE\n".to_vec()), "the other program's bytes survive");
    assert!(matches!(p.external_state(DOC).unwrap(), ExternalState::Modified { .. }), "and the change stays visible");
    assert!(temp_files(dir.path()).is_empty(), "the refused replace leaves no temporary");
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    assert_eq!(side_state(&p), side_after_old());
    assert_eq!(p.pending_save(DOC).unwrap().unwrap().state, "diverged");
    assert!(matches!(p.save(DOC, 1, &req, &SaveOptions::default()), Err(Error::PendingRecovery)));

    drop(p);
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    let report = p.recover().unwrap();
    assert_eq!(report.actions.iter().map(|(_, a)| *a).collect::<Vec<_>>(), vec![RecoveryAction::Diverged]);
    assert_eq!(read_target(dir.path()), Some(b"EDITED ELSEWHERE\n".to_vec()));
}

/// X2 (ADR-003 section 11.2).
#[test]
fn a_file_touched_without_change_in_the_window_does_not_block_the_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let target = dir.path().join(REL);
    p.inject_before_replace(move || fs::write(target, old_text()).unwrap());
    p.save(DOC, 1, &new_request(new_rows(), Some(json!({"v": 1}))), &SaveOptions::default()).unwrap();
    assert_eq!(read_target(dir.path()), Some(new_text()));
}

/// X2 (ADR-003 section 11.2).
#[test]
fn a_document_registered_over_an_existing_file_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    fs::write(dir.path().join(REL), b"someone's draft\n").unwrap();
    let err = p.save(DOC, 0, &old_request(), &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, Error::ExternalChange { expected: None, .. }), "{err:?}");
    assert_eq!(read_target(dir.path()), Some(b"someone's draft\n".to_vec()));
}

/// X3 (ADR-003 section 11.2).
#[test]
fn recover_reports_a_file_changed_behind_our_back() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    fs::write(dir.path().join(REL), b"EDITED ELSEWHERE\n").unwrap();
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    let report = p.recover().unwrap();
    assert!(report.actions.is_empty());
    assert_eq!(report.external_changes, vec![DOC.to_string()]);
    assert_eq!(read_target(dir.path()), Some(b"EDITED ELSEWHERE\n".to_vec()), "reported, never overwritten");
}

/// X7 (ADR-003 section 11.2).
#[test]
fn stale_base_revision_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let err = p.save(DOC, 0, &new_request(new_rows(), Some(json!({"v": 1}))), &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, Error::StaleBase { expected: 0, found: 1 }), "{err:?}");
    assert_eq!(read_target(dir.path()), Some(old_text()));
    assert_eq!(side_state(&p), side_after_old());
}

/// X9 (ADR-003 section 11.2).
#[test]
fn identical_text_is_not_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let path = dir.path().join(REL);
    let before = fs::metadata(&path).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));

    // Same bytes, one more block and a store edit: the file is not touched (ADR-002 7.1), the revision advances.
    let mut rows = old_rows();
    rows.blocks.push(row("b-09", "z", "s-1"));
    let req = SaveRequest::new(old_text(), rows.clone()).with_patches(vec![patch("n1", Some(json!({"v": 1})), Some(json!({"v": 9})))]);
    let out = p.save(DOC, 1, &req, &SaveOptions::default()).unwrap();

    assert_eq!(out.revision, 2);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before, "mtime untouched: no rename happened");
    assert_eq!(read_target(dir.path()), Some(old_text()));
    assert!(temp_files(dir.path()).is_empty());
    assert_eq!(p.doc_state(DOC).unwrap().rows, rows.blocks);
    assert_eq!(p.side_row(NOTES, "n1").unwrap(), Some(json!({"v": 9})), "the store patch still lands");
    assert_eq!(p.external_state(DOC).unwrap(), ExternalState::Unchanged);
}

#[test]
fn a_side_row_changed_after_the_journal_diverges_without_touching_the_file() {
    let dir = tempfile::tempdir().unwrap();
    crash_after_journal(dir.path());
    // Something rewrote the row n1 patches between the crash and recovery.
    let db = Connection::open(dir.path().join(DB_FILE)).unwrap();
    db.execute("UPDATE side_rows SET value_json = '{\"v\":77}' WHERE tbl = 'test_notes' AND row_id = 'n1'", []).unwrap();
    drop(db);

    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    let report = p.recover().unwrap();
    assert_eq!(report.actions.iter().map(|(_, a)| *a).collect::<Vec<_>>(), vec![RecoveryAction::Diverged]);
    assert_eq!(read_target(dir.path()), Some(old_text()), "the file waits for the author's arbitration");
    assert_eq!(p.side_row(NOTES, "n1").unwrap(), Some(json!({"v": 77})));
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    assert_eq!(p.pending_save(DOC).unwrap().unwrap().state, "diverged");
}

#[test]
fn nothing_writes_before_recover_returns() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    assert!(p.needs_recovery());
    let save = p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default());
    assert!(matches!(save, Err(Error::RecoveryRequired)), "{save:?}");
    assert!(matches!(p.register_document("doc2", "scripts/b.fountain"), Err(Error::RecoveryRequired)));
    assert!(matches!(p.declare_side_table("more", storycraft_project::SideClass::Author), Err(Error::RecoveryRequired)));
    let asset = storycraft_project::AssetMeta { mime: "text/plain", original_name: None, provenance: json!(null) };
    assert!(matches!(p.import_asset(b"x", &asset), Err(Error::RecoveryRequired)));
    assert!(matches!(p.write_manifest_checkpoint(), Err(Error::RecoveryRequired)));
    assert!(matches!(p.rotate_text_backups(DOC, &BackupPolicy::default(), 0), Err(Error::RecoveryRequired)));
    assert!(matches!(p.snapshot_database(&BackupPolicy::default(), 0), Err(Error::RecoveryRequired)));
    assert!(matches!(p.discard_pristine(DOC), Err(Error::RecoveryRequired)));
    let data = tempfile::tempdir().unwrap();
    p.set_autosave_dir(data.path());
    let draft = follow_up(&old_rows().blocks);
    assert!(matches!(p.write_autosave(DOC, &draft), Err(Error::RecoveryRequired)));
    assert!(matches!(p.discard_autosave(DOC), Err(Error::RecoveryRequired)));
    assert!(data.path().read_dir().unwrap().next().is_none(), "nothing was written outside the package either");
    assert_eq!(p.read_autosave(DOC).unwrap(), None, "reads stay open");
    assert_eq!(read_target(dir.path()), Some(old_text()));
    let manifest_before = fs::read(dir.path().join("project.json")).unwrap();

    p.recover().unwrap();
    assert!(!p.needs_recovery());
    p.write_manifest_checkpoint().unwrap();
    assert_ne!(fs::read(dir.path().join("project.json")).unwrap(), manifest_before, "the checkpoint runs once recovery is done");
    p.write_autosave(DOC, &draft).unwrap();
    p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default()).unwrap();
}

#[test]
fn a_read_only_open_neither_saves_nor_recovers() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    let mut p = Project::open(dir.path(), &OpenOptions { read_only: true, ..OpenOptions::default() }).unwrap();
    assert!(matches!(p.recover(), Err(Error::ReadOnlyProject)));
    let save = p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default());
    assert!(matches!(save, Err(Error::ReadOnlyProject)), "{save:?}");
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1, "reading still works");
}

#[test]
fn previous_text_is_kept_when_a_backup_is_requested() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let req = new_request(new_rows(), Some(json!({"v": 1})));
    p.save(DOC, 1, &req, &SaveOptions { backup_before: true, ..Default::default() }).unwrap();
    let kept: Vec<_> = fs::read_dir(dir.path().join("backups/texts").join(DOC)).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read(kept[0].path()).unwrap(), old_text());
}

#[test]
fn concurrent_reader_never_sees_a_partial_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    let (a, b) = (vec![b'a'; 2 << 20], vec![b'b'; 3 << 20]);
    p.save(DOC, 0, &SaveRequest::new(a.clone(), IdentityRows::default()), &SaveOptions::default()).unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let path = dir.path().join(REL);
    let reader = {
        let (stop, a, b) = (stop.clone(), a.clone(), b.clone());
        std::thread::spawn(move || {
            let mut reads = 0u32;
            while !stop.load(Ordering::Relaxed) {
                // A transient sharing error on Windows is not a torn read; a wrong length or byte is.
                if let Ok(bytes) = fs::read(&path) {
                    assert!(bytes == a || bytes == b, "torn read of {} bytes", bytes.len());
                    reads += 1;
                }
            }
            reads
        })
    };
    for i in 0..20 {
        let text = if i % 2 == 0 { &b } else { &a };
        p.save(DOC, i + 1, &SaveRequest::new(text.clone(), IdentityRows::default()), &SaveOptions::default()).unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    assert!(reader.join().unwrap() > 0);
}

#[test]
fn replace_succeeds_while_a_reader_holds_the_target_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let mut held = fs::File::open(dir.path().join(REL)).unwrap();

    p.save(DOC, 1, &new_request(new_rows(), Some(json!({"v": 1}))), &SaveOptions::default()).unwrap();

    let mut seen = Vec::new();
    held.read_to_end(&mut seen).unwrap();
    assert_eq!(seen, old_text(), "the open handle keeps reading the version it opened");
    assert_eq!(read_target(dir.path()), Some(new_text()), "a new open reads the new version");
    assert_eq!(p.doc_state(DOC).unwrap().revision, 2);
}

/// X8: another program (a word processor, say) holds the file without share-delete, so no replace is possible.
#[cfg(windows)]
#[test]
fn replace_over_a_target_locked_without_share_delete_fails_cleanly_and_is_recoverable() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;

    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let held = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(dir.path().join(REL)).unwrap();

    let req = new_request(new_rows(), Some(json!({"v": 1})));
    let err = p.save(DOC, 1, &req, &SaveOptions::default()).unwrap_err();
    assert!(matches!(&err, Error::TargetBusy { path } if path.ends_with("piece.fountain")), "typed, retryable error: {err:?}");
    assert_eq!(read_target(dir.path()), Some(old_text()), "original intact byte for byte");
    assert!(temp_files(dir.path()).is_empty(), "no temporary file left behind");
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    // The save is journaled: a new save is refused until recovery has run, and recovery itself retries.
    assert!(matches!(p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default()), Err(Error::PendingRecovery)));
    assert!(matches!(p.recover(), Err(Error::TargetBusy { .. })));
    assert_eq!(read_target(dir.path()), Some(old_text()));

    drop(held);
    let report = p.recover().unwrap();
    assert_eq!(report.actions.iter().map(|(_, a)| *a).collect::<Vec<_>>(), vec![RecoveryAction::Redone]);
    assert_eq!(read_target(dir.path()), Some(new_text()));
    assert_eq!(side_state(&p), side_after_new());
    assert!(temp_files(dir.path()).is_empty());
    p.save(DOC, 2, &follow_up(&req.identity.blocks), &SaveOptions::default()).unwrap();
}
