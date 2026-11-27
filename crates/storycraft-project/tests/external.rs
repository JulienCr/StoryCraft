//! Taking the file on disk as the baseline (DATA-032): `accept_external` and `resolve_diverged_keep_file`.

mod common;

use std::fs;

use common::*;
use serde_json::json;
use storycraft_project::{BackupPolicy, Error, ExternalState, Fault, FaultMode, OpenOptions, Project, SaveOptions, Step, sha256_hex};

const THEIRS: &[u8] = b"EDITED ELSEWHERE\n";

fn crash_after_journal(dir: &std::path::Path) {
    let mut p = seeded(dir);
    p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error }));
    let req = new_request(new_rows(), Some(json!({"v": 1})));
    assert!(matches!(p.save(DOC, 1, &req, &SaveOptions::default()), Err(Error::Injected(Step::JournalCommitted))));
}

#[test]
fn an_adopted_external_edit_unblocks_the_next_save_and_their_version_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    fs::write(dir.path().join(REL), THEIRS).unwrap();
    let mut p = reopen(dir.path());
    let err = p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, Error::ExternalChange { .. }), "without adoption every save stays refused: {err:?}");

    let adoption = p.accept_external(DOC, true).unwrap();
    assert_eq!(adoption.adopted_sha.as_deref(), Some(sha256_hex(THEIRS).as_str()));
    let copy = adoption.adopted_copy.clone().unwrap();
    assert_eq!(fs::read(&copy).unwrap(), THEIRS, "their version is kept before it can be overwritten");
    assert_eq!(p.external_state(DOC).unwrap(), ExternalState::Unchanged);
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1, "adoption is not a revision");

    p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default()).unwrap();
    assert_eq!(read_target(dir.path()), Some(b"next\r\n".to_vec()));
    assert_eq!(fs::read(copy).unwrap(), THEIRS);
}

#[test]
fn the_previous_baseline_is_reported_with_its_copy_when_a_clean_close_kept_one() {
    let dir = tempfile::tempdir().unwrap();
    seeded(dir.path()).close(&BackupPolicy::default(), 0).unwrap();
    fs::write(dir.path().join(REL), THEIRS).unwrap();
    let mut p = reopen(dir.path());
    let announced = p.previous_text_copy(DOC).unwrap();
    let adoption = p.accept_external(DOC, false).unwrap();
    assert!(announced.is_some() && announced == adoption.previous_copy, "the copy can be named before the author chooses");
    assert_eq!(adoption.previous_sha.as_deref(), Some(sha256_hex(&old_text()).as_str()));
    let kept = adoption.previous_copy.expect("close() kept a copy of the last saved text");
    assert_eq!(fs::read(kept).unwrap(), old_text());
    assert_eq!(adoption.adopted_copy, None);
}

#[test]
fn without_a_clean_close_no_copy_of_the_previous_baseline_is_claimed() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    fs::write(dir.path().join(REL), THEIRS).unwrap();
    let mut p = reopen(dir.path());
    assert_eq!(p.previous_text_copy(DOC).unwrap(), None);
    assert_eq!(p.accept_external(DOC, false).unwrap().previous_copy, None);
}

#[test]
fn giving_up_a_diverged_journal_keeps_both_texts() {
    let dir = tempfile::tempdir().unwrap();
    crash_after_journal(dir.path());
    fs::write(dir.path().join(REL), THEIRS).unwrap();
    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    assert!(matches!(p.accept_external(DOC, false), Err(Error::PendingRecovery)));

    let done = p.resolve_diverged_keep_file(DOC).unwrap();
    assert_eq!(fs::read(&done.journal_copy).unwrap(), new_text(), "the journaled text survives under backups/diverged");
    assert!(done.journal_copy.starts_with(dir.path().join("backups/diverged")));
    assert_eq!(read_target(dir.path()), Some(THEIRS.to_vec()), "the file on disk is kept");
    assert_eq!(p.pending_save(DOC).unwrap(), None);
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    assert_eq!(side_state(&p), side_after_old(), "the dropped journal's patches never landed");

    let out = p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default()).unwrap();
    assert_eq!(out.revision, 2, "the dropped revision number was never used");
}

#[test]
fn only_a_diverged_journal_can_be_given_up() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    assert!(matches!(p.resolve_diverged_keep_file(DOC), Err(Error::Invalid(_))), "no journal at all");
    drop(p);

    let dir2 = tempfile::tempdir().unwrap();
    crash_after_journal(dir2.path());
    let mut q = Project::open(dir2.path(), &OpenOptions::default()).unwrap();
    q.recover().unwrap();
    assert!(matches!(q.resolve_diverged_keep_file(DOC), Err(Error::Invalid(_))), "recovery completed it: nothing to give up");
}
