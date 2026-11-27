//! Crash injection at every step of the save protocol (ADR-003, "Points de crash").
//! Each case runs in-process (error + drop) and, for the main document, in a child process that aborts.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::*;
use storycraft_project_spike::pristine_rel;
use storycraft_project_spike::{ExternalState, Fault, FaultMode, IdentityRows, RecoveryAction, SaveOptions, Step, Tombstone, sha256_hex};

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
    /// Document at revision 1 with old text and rows.
    Existing,
    /// Document registered, never saved: no file, revision 0.
    Fresh,
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    InProcess,
    ChildAbort,
}

/// A fresh document has nothing to retire: the tombstone of the existing-document fixture would be refused.
fn rows_for(seed: Seed) -> IdentityRows {
    if seed == Seed::Existing { new_rows() } else { IdentityRows { tombstones: vec![], ..new_rows() } }
}

fn crash(dir: &Path, seed: Seed, step: Step, how: How) {
    let base = if seed == Seed::Existing { 1 } else { 0 };
    let backup = true;
    match how {
        How::InProcess => {
            let mut p = if seed == Seed::Existing { seeded(dir) } else { create(dir) };
            let opts = SaveOptions { fault: Some(Fault { at: step, mode: FaultMode::Error }), backup_before: backup, keep_pristine: backup };
            let err = p.save(DOC, base, &new_text(), &rows_for(seed), &opts).unwrap_err();
            assert!(matches!(err, storycraft_project_spike::Error::Injected(s) if s == step), "{err:?}");
        }
        How::ChildAbort => {
            drop(if seed == Seed::Existing { seeded(dir) } else { create(dir) });
            let scratch = tempfile::tempdir().unwrap();
            let (text, rows) = (scratch.path().join("text"), scratch.path().join("rows.json"));
            fs::write(&text, new_text()).unwrap();
            fs::write(&rows, serde_json::to_vec(&rows_for(seed)).unwrap()).unwrap();
            let status = Command::new(env!("CARGO_BIN_EXE_spike-save"))
                .args([dir.to_str().unwrap(), DOC, &base.to_string(), text.to_str().unwrap(), rows.to_str().unwrap(), step.name(), "backup"])
                .status()
                .unwrap();
            // abort(): SIGABRT on Unix (no exit code), STATUS_STACK_BUFFER_OVERRUN on Windows; anything else is a failed child, not a crash.
            assert!(status.code().is_none_or(|c| c as u32 == 0xC000_0409), "child did not abort at {step:?}: {status:?}");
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

        let mut p = reopen(dir.path());
        let report = p.recover().unwrap();
        let got: Vec<_> = report.actions.iter().map(|(_, a)| *a).collect();
        assert_eq!(got, action.into_iter().collect::<Vec<_>>(), "recovery action for {step:?}");

        let (want_text, want_rows, want_rev) = match (outcome, seed) {
            (Outcome::New, _) => (Some(new_text()), new_rows(), base + 1),
            (Outcome::Old, Seed::Existing) => (Some(old_text()), old_rows(), 1),
            (Outcome::Old, Seed::Fresh) => (None, IdentityRows::default(), 0),
        };
        assert_eq!(read_target(dir.path()), want_text, "text after recovery from {step:?}");
        let state = p.doc_state(DOC).unwrap();
        assert_eq!(state.rows, want_rows.blocks, "identity rows after recovery from {step:?}");
        assert_eq!(state.revision, want_rev);
        assert_eq!(state.text_sha256, want_text.as_deref().map(sha256_hex));
        assert_eq!(p.external_state(DOC).unwrap(), ExternalState::Unchanged);
        assert!(temp_files(dir.path()).is_empty(), "temporary files left after {step:?}");
        // The pristine original exists as soon as the backup step ran, and is never the new text.
        let pristine = fs::read(dir.path().join(pristine_rel(DOC))).ok();
        let expect_pristine = seed == Seed::Existing && step != Step::Validated;
        assert_eq!(pristine, expect_pristine.then(old_text), "pristine copy after a crash at {step:?}");

        // Recovery is idempotent, and the project accepts the next save.
        let again = p.recover().unwrap();
        assert!(again.actions.is_empty() && again.swept_temp_files == 0 && again.external_changes.is_empty());
        let next = p
            .save(DOC, want_rev, b"next\r\n", &IdentityRows { blocks: want_rows.blocks.clone(), tombstones: vec![] }, &SaveOptions::default())
            .unwrap();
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
}

#[test]
fn torn_temp_after_journal_is_rewritten_from_journal() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let opts = SaveOptions { fault: Some(Fault { at: Step::TempWritten, mode: FaultMode::Error }), ..Default::default() };
    p.save(DOC, 1, &new_text(), &new_rows(), &opts).unwrap_err();
    drop(p);
    // Power loss before the temp file reached the disk: only half of it survives.
    let tmp = temp_files(dir.path()).pop().expect("a temp file");
    let bytes = fs::read(&tmp).unwrap();
    fs::write(&tmp, &bytes[..bytes.len() / 2]).unwrap();

    let mut p = reopen(dir.path());
    let report = p.recover().unwrap();
    assert_eq!(report.actions.iter().map(|(_, a)| *a).collect::<Vec<_>>(), vec![RecoveryAction::Redone]);
    assert_eq!(read_target(dir.path()), Some(new_text()));
    assert_eq!(p.doc_state(DOC).unwrap().rows, new_rows().blocks);
}

#[test]
fn diverged_file_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let opts = SaveOptions { fault: Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error }), ..Default::default() };
    p.save(DOC, 1, &new_text(), &new_rows(), &opts).unwrap_err();
    drop(p);
    // Another editor saved between the crash and the next launch.
    fs::write(dir.path().join(REL), b"EDITED ELSEWHERE\n").unwrap();

    let mut p = reopen(dir.path());
    for _ in 0..2 {
        let report = p.recover().unwrap();
        assert_eq!(report.actions.iter().map(|(_, a)| *a).collect::<Vec<_>>(), vec![RecoveryAction::Diverged]);
        assert_eq!(read_target(dir.path()), Some(b"EDITED ELSEWHERE\n".to_vec()));
        assert_eq!(p.doc_state(DOC).unwrap().rows, old_rows().blocks, "database untouched");
        let pending = p.pending_save(DOC).unwrap().expect("the journal row is kept");
        assert_eq!(pending.state, "diverged");
        assert_eq!(pending.after_text, new_text(), "our version stays recoverable while the author arbitrates");
        assert_eq!(pending.new_revision, 2);
    }
    let err = p.save(DOC, 1, b"x", &old_rows(), &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, storycraft_project_spike::Error::PendingRecovery));
}

#[test]
fn external_edit_before_save_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    fs::write(dir.path().join(REL), b"EDITED ELSEWHERE\n").unwrap();
    let err = p.save(DOC, 1, &new_text(), &new_rows(), &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, storycraft_project_spike::Error::ExternalChange { .. }), "{err:?}");
    assert_eq!(read_target(dir.path()), Some(b"EDITED ELSEWHERE\n".to_vec()));
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    assert_eq!(p.pending_save(DOC).unwrap(), None, "a refused save leaves no journal row");
    assert!(p.recover().unwrap().actions.is_empty());
}

#[test]
fn touched_but_identical_file_is_not_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    std::thread::sleep(std::time::Duration::from_millis(30));
    fs::write(dir.path().join(REL), old_text()).unwrap();
    assert_eq!(p.external_state(DOC).unwrap(), ExternalState::TouchedOnly);
    p.save(DOC, 1, &new_text(), &new_rows(), &SaveOptions::default()).unwrap();
}

#[test]
fn stale_base_revision_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let err = p.save(DOC, 0, &new_text(), &new_rows(), &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, storycraft_project_spike::Error::StaleBase { expected: 0, found: 1 }));
    assert_eq!(read_target(dir.path()), Some(old_text()));
}

#[test]
fn identity_guards_reject_silent_loss_and_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let opts = SaveOptions::default();

    let mut drop_silently = new_rows();
    drop_silently.tombstones.clear();
    let err = p.save(DOC, 1, &new_text(), &drop_silently, &opts).unwrap_err();
    assert!(err.to_string().contains("without a tombstone"), "{err}");

    p.save(DOC, 1, &new_text(), &new_rows(), &opts).unwrap();
    let mut reuse = new_rows();
    reuse.tombstones.clear();
    reuse.blocks.push(row("b-03", "fp-c", "s-2"));
    let err = p.save(DOC, 2, b"y", &reuse, &opts).unwrap_err();
    assert!(err.to_string().contains("retired"), "{err}");

    // Retiring an id twice would fail inside transaction B: it must be refused before any journal row exists.
    let mut again = new_rows();
    again.blocks.truncate(2);
    let err = p.save(DOC, 2, b"z", &again, &opts).unwrap_err();
    assert!(err.to_string().contains("cannot be retired"), "{err}");
    assert!(p.recover().unwrap().actions.is_empty());

    // Nothing was written by the refused saves.
    assert_eq!(p.doc_state(DOC).unwrap().revision, 2);
    assert_eq!(read_target(dir.path()), Some(new_text()));
}

#[test]
fn previous_text_is_kept_when_a_backup_is_requested() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.save(DOC, 1, &new_text(), &new_rows(), &SaveOptions { backup_before: true, ..Default::default() }).unwrap();
    let kept: Vec<_> = fs::read_dir(dir.path().join("backups/texts").join(DOC)).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read(kept[0].path()).unwrap(), old_text());
}

#[test]
fn recover_reports_a_file_changed_behind_our_back() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    fs::write(
        dir.path().join(REL),
        b"EDITED ELSEWHERE
",
    )
    .unwrap();
    let mut p = reopen(dir.path());
    let report = p.recover().unwrap();
    assert!(report.actions.is_empty());
    assert_eq!(report.external_changes, vec![DOC.to_string()]);
    assert_eq!(
        read_target(dir.path()),
        Some(
            b"EDITED ELSEWHERE
"
            .to_vec()
        ),
        "reported, never overwritten"
    );
}

#[test]
fn identical_text_is_not_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let path = dir.path().join(REL);
    let before = fs::metadata(&path).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));

    // Same bytes, one more block: identity moves on, the file is not touched (ADR-002 7.1).
    let mut rows = old_rows();
    rows.blocks.push(row("b-09", "fp-z", "s-1"));
    let out = p.save(DOC, 1, &old_text(), &rows, &SaveOptions::default()).unwrap();

    assert_eq!(out.revision, 2);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before, "mtime untouched: no rename happened");
    assert_eq!(read_target(dir.path()), Some(old_text()));
    assert!(temp_files(dir.path()).is_empty());
    assert_eq!(p.doc_state(DOC).unwrap().rows, rows.blocks);
    assert_eq!(p.external_state(DOC).unwrap(), ExternalState::Unchanged);
}

#[test]
fn pristine_copy_is_never_overwritten_and_removed_only_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let lossy = SaveOptions { keep_pristine: true, ..Default::default() };
    p.save(DOC, 1, &new_text(), &new_rows(), &lossy).unwrap();
    // A second lossy save would capture an already normalised file if it replaced the pristine copy.
    let mut rows = IdentityRows { tombstones: vec![], ..new_rows() };
    rows.blocks.pop();
    p.save(
        DOC,
        2,
        b"second
",
        &IdentityRows { blocks: rows.blocks.clone(), tombstones: vec![Tombstone { block_id: "b-04".into(), merged_into: None }] },
        &lossy,
    )
    .unwrap();
    assert_eq!(fs::read(dir.path().join(pristine_rel(DOC))).unwrap(), old_text());
    // It sits outside the rotated text backups.
    assert!(!dir.path().join("backups/texts").join(DOC).exists());

    assert!(p.discard_pristine(DOC).unwrap());
    assert!(!dir.path().join(pristine_rel(DOC)).exists());
    assert!(!p.discard_pristine(DOC).unwrap());
}
