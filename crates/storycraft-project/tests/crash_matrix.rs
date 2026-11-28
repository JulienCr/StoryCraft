//! Crash injection at every step of the save protocol (ADR-003 section 11, C0 to C9), three ways each:
//! an injected error, a child process that aborts, and a document that never had a file.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, ExitStatus};

use common::*;
use serde_json::json;
use storycraft_project::{
    Error, ExternalState, Fault, FaultMode, IdentityRows, OpenOptions, Project, RecoveryAction, SaveOptions, SaveRequest, Step, pristine_rel,
    sha256_hex,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    Old,
    New,
}

/// The ADR table: what the user gets back, and what `recover` did, for a crash at `step`.
fn expected(step: Step) -> (Outcome, Option<RecoveryAction>) {
    match step {
        Step::Validated | Step::BackupWritten | Step::JournalBeforeCommit => (Outcome::Old, None),
        Step::JournalCommitted | Step::TempWritten | Step::TempSynced => (Outcome::New, Some(RecoveryAction::Redone)),
        Step::Renamed | Step::DirSynced | Step::BeforeCommit => (Outcome::New, Some(RecoveryAction::Finished)),
        Step::Committed => (Outcome::New, None),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Seed {
    /// Document at revision 1 with old text, rows and side rows.
    Existing,
    /// Document registered, never saved: no file, revision 0, no side rows.
    Fresh,
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    InProcess,
    ChildAbort,
}

fn request_for(seed: Seed) -> SaveRequest {
    match seed {
        // A fresh document has nothing to retire: the tombstone of the existing-document fixture would be refused.
        Seed::Fresh => new_request(IdentityRows { tombstones: vec![], ..new_rows() }, None),
        Seed::Existing => new_request(new_rows(), Some(json!({"v": 1}))),
    }
}

fn seed_project(dir: &Path, seed: Seed) -> Project {
    if seed == Seed::Existing { seeded(dir) } else { create(dir) }
}

/// Abort is SIGABRT (6) on Unix and STATUS_STACK_BUFFER_OVERRUN on Windows; any other exit is a failed child, not a crash.
fn assert_aborted(status: ExitStatus, what: &str) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(6), "child did not abort at {what}: {status:?}");
    }
    #[cfg(windows)]
    assert_eq!(status.code().map(|c| c as u32), Some(0xC000_0409), "child did not abort at {what}: {status:?}");
}

fn crash(dir: &Path, seed: Seed, step: Step, how: How) {
    let base = if seed == Seed::Existing { 1 } else { 0 };
    let opts = SaveOptions { backup_before: true, keep_pristine: true };
    let req = request_for(seed);
    match how {
        How::InProcess => {
            let mut p = seed_project(dir, seed);
            p.inject_fault(Some(Fault { at: step, mode: FaultMode::Error }));
            let err = p.save(DOC, base, &req, &opts).unwrap_err();
            assert!(matches!(err, Error::Injected(s) if s == step), "{err:?}");
        }
        How::ChildAbort => {
            drop(seed_project(dir, seed));
            let scratch = tempfile::tempdir().unwrap();
            let (text, request) = (scratch.path().join("text"), scratch.path().join("request.json"));
            fs::write(&text, &req.text).unwrap();
            fs::write(&request, serde_json::to_vec(&req).unwrap()).unwrap();
            let status = Command::new(env!("CARGO_BIN_EXE_storycraft-project-crash"))
                .args([
                    "save",
                    dir.to_str().unwrap(),
                    DOC,
                    &base.to_string(),
                    request.to_str().unwrap(),
                    text.to_str().unwrap(),
                    step.name(),
                    "backup",
                ])
                .status()
                .unwrap();
            assert_aborted(status, step.name());
        }
    }
}

fn run_case(step: Step) {
    let (outcome, action) = expected(step);
    for (seed, how) in [(Seed::Existing, How::InProcess), (Seed::Existing, How::ChildAbort), (Seed::Fresh, How::InProcess)] {
        let dir = tempfile::tempdir().unwrap();
        let base: i64 = if seed == Seed::Existing { 1 } else { 0 };
        crash(dir.path(), seed, step, how);

        // Before any repair the file is whole: the old bytes or the new bytes, never a mix.
        let old_bytes = (seed == Seed::Existing).then(old_text);
        let on_disk = read_target(dir.path());
        assert!(on_disk == old_bytes || on_disk.as_deref() == Some(new_text().as_slice()), "torn file after crash at {step:?}");

        let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
        assert!(p.needs_recovery());
        let report = p.recover().unwrap();
        let got: Vec<_> = report.actions.iter().map(|(_, a)| *a).collect();
        assert_eq!(got, action.into_iter().collect::<Vec<_>>(), "recovery action for {step:?}");

        let (want_text, want_rows, want_rev, want_side) = match (outcome, seed) {
            (Outcome::New, _) => (Some(new_text()), request_for(seed).identity, base + 1, side_after_new()),
            (Outcome::Old, Seed::Existing) => (Some(old_text()), old_rows(), 1, side_after_old()),
            (Outcome::Old, Seed::Fresh) => (None, IdentityRows::default(), 0, NO_SIDE),
        };
        assert_eq!(read_target(dir.path()), want_text, "text after recovery from {step:?}");
        let state = p.doc_state(DOC).unwrap();
        assert_eq!(state.rows, want_rows.blocks, "identity rows after recovery from {step:?}");
        assert_eq!(state.revision, want_rev);
        assert_eq!(state.text_sha256, want_text.as_deref().map(sha256_hex));
        assert_eq!(side_state(&p), want_side, "patches and derived rows follow the text after {step:?}");
        assert_eq!(p.revisions(DOC).unwrap().len() as i64, want_rev, "one revision record per saved revision");
        // The text of a revision exists as a kept version exactly when the revision does: completion
        // writes it, so a crash after the journal commit loses nothing and one before it adds nothing.
        let kept: Vec<_> = p.versions(DOC).unwrap().iter().map(|v| v.revision).collect();
        let first = if seed == Seed::Existing { vec![Some(1)] } else { vec![] };
        let want_kept = if outcome == Outcome::New { [first, vec![Some(base + 1)]].concat() } else { first };
        assert_eq!(kept, want_kept, "version rows after recovery from {step:?}");
        let new_kept = p.read_text(&sha256_hex(&new_text())).unwrap();
        assert_eq!(new_kept, (outcome == Outcome::New).then(new_text), "the new text is kept iff it was committed ({step:?})");
        assert_eq!(p.read_text(&sha256_hex(&old_text())).unwrap(), (seed == Seed::Existing).then(old_text));
        assert!(p.verify_versions().unwrap().is_empty());
        assert_eq!(p.external_state(DOC).unwrap(), ExternalState::Unchanged);
        assert!(temp_files(dir.path()).is_empty(), "temporary files left after {step:?}");
        // The pristine original exists as soon as the backup step ran, and is never the new text.
        let pristine = fs::read(dir.path().join(pristine_rel(DOC))).ok();
        let expect_pristine = seed == Seed::Existing && step != Step::Validated;
        assert_eq!(pristine, expect_pristine.then(old_text), "pristine copy after a crash at {step:?}");

        // Recovery is idempotent, and the project accepts the next save.
        let again = p.recover().unwrap();
        assert!(again.actions.is_empty() && again.swept_temp_files == 0 && again.external_changes.is_empty());
        let next = p.save(DOC, want_rev, &follow_up(&want_rows.blocks), &SaveOptions::default()).unwrap();
        assert_eq!(next.revision, want_rev + 1);
    }
}

#[test]
fn crash_c0_validated_keeps_old() {
    run_case(Step::Validated);
}
#[test]
fn crash_c1_backup_written_keeps_old() {
    run_case(Step::BackupWritten);
}
#[test]
fn crash_c2_journal_before_commit_keeps_old() {
    run_case(Step::JournalBeforeCommit);
}
#[test]
fn crash_c3_journal_committed_rolls_forward() {
    run_case(Step::JournalCommitted);
}
#[test]
fn crash_c4_temp_written_rolls_forward() {
    run_case(Step::TempWritten);
}
#[test]
fn crash_c5_temp_synced_rolls_forward() {
    run_case(Step::TempSynced);
}
#[test]
fn crash_c6_renamed_rolls_forward() {
    run_case(Step::Renamed);
}
#[test]
fn crash_c7_dir_synced_rolls_forward() {
    run_case(Step::DirSynced);
}
#[test]
fn crash_c8_before_commit_rolls_forward() {
    run_case(Step::BeforeCommit);
}
#[test]
fn crash_c9_committed_is_clean() {
    run_case(Step::Committed);
}

#[test]
fn every_step_has_a_case() {
    // `expected` is an exhaustive match: adding a Step without a table row does not compile.
    assert_eq!(Step::ALL.iter().map(|s| s.name()).collect::<std::collections::HashSet<_>>().len(), Step::ALL.len());
    assert_eq!(Step::ALL.len(), 10);
}

#[test]
fn a_crash_during_recovery_is_recovered_by_the_next_recovery() {
    for step in [Step::TempWritten, Step::TempSynced, Step::Renamed, Step::DirSynced, Step::BeforeCommit] {
        let dir = tempfile::tempdir().unwrap();
        crash(dir.path(), Seed::Existing, Step::JournalCommitted, How::InProcess);
        let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
        p.inject_fault(Some(Fault { at: step, mode: FaultMode::Error }));
        let err = p.recover().unwrap_err();
        assert!(matches!(err, Error::Injected(s) if s == step), "{err:?}");
        assert!(p.needs_recovery(), "a recovery that crashed has not handed control back");
        drop(p);

        let p = reopen(dir.path());
        assert_eq!(read_target(dir.path()), Some(new_text()), "after a crash in recovery at {step:?}");
        assert_eq!(p.doc_state(DOC).unwrap().revision, 2);
        assert_eq!(side_state(&p), side_after_new());
        assert!(temp_files(dir.path()).is_empty());
    }
}

#[test]
fn torn_temp_after_journal_is_rewritten_from_journal() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.inject_fault(Some(Fault { at: Step::TempWritten, mode: FaultMode::Error }));
    p.save(DOC, 1, &request_for(Seed::Existing), &SaveOptions::default()).unwrap_err();
    drop(p);
    // Power loss before the temp file reached the disk: only half of it survives.
    let tmp = temp_files(dir.path()).pop().expect("a temp file");
    let bytes = fs::read(&tmp).unwrap();
    fs::write(&tmp, &bytes[..bytes.len() / 2]).unwrap();

    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    let report = p.recover().unwrap();
    assert_eq!(report.actions.iter().map(|(_, a)| *a).collect::<Vec<_>>(), vec![RecoveryAction::Redone]);
    assert_eq!(report.swept_temp_files, 1);
    assert_eq!(read_target(dir.path()), Some(new_text()));
    assert_eq!(p.doc_state(DOC).unwrap().rows, new_rows().blocks);
}
