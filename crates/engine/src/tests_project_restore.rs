//! Restoring the project database from `backups/db/` (issue #170): identity is reconciled with the current
//! text at the reopen, nothing is re-attached silently, the text is never written, and a damaged database
//! is offered the restore at open.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use scriptcraft_doc::Pos;
use serde_json::json;
use storycraft_project::BackupPolicy;

use crate::fountain_file::Pending;
use crate::project_file::AnchorState;
use crate::tests_annotation::{NIGHT, block, create_on, project_with, reopen, view};
use crate::tests_project::{dir, run};
use crate::{CmdError, Selection, Session};

const DAY: i64 = 86_400_000;

fn type_at(s: &mut Session, para: usize, text: &str) {
    let end = s.script.paras[para].text.len();
    s.sel = Selection::caret(Pos::new(para, end));
    run(s, "text.insert", json!({"text": text}));
}

/// A daily snapshot of the database as it is now.
fn snapshot(s: &Session) -> String {
    let path = s.project.as_ref().unwrap().with_project(|p| p.snapshot_database(&BackupPolicy::default(), 10 * DAY)).unwrap().unwrap();
    path.display().to_string()
}

fn same_root(s: &Session, root: &Path) -> bool {
    s.project_root().is_some_and(|open| crate::fountain_file::same_path(&open, root))
}

fn script_file(root: &Path) -> PathBuf {
    root.join("scripts/night.fountain")
}

fn note_ids(s: &Session) -> Vec<String> {
    let mut ids: Vec<String> = s.annotations().expect("a project is open").unwrap().into_iter().map(|v| v.note.id).collect();
    ids.sort();
    ids
}

/// NIGHT with notes on the kitchen action (block 1) and on "Birds." (block 5), saved, then snapshotted.
/// Afterwards: a third note, an edit of block 1, and the garden action deleted, all saved.
struct Story {
    s: Session,
    root: PathBuf,
    snapshot: String,
    marta: String,
    note_marta: String,
    note_birds: String,
    note_later: String,
}

fn story(d: &Path) -> Story {
    let (mut s, root) = project_with(d, NIGHT);
    let marta = block(&s, 1);
    let note_marta = create_on(&mut s, 1, "Check the coffee");
    let note_birds = create_on(&mut s, 5, "Birds are loud");
    run(&mut s, "file.save", json!({}));
    let snapshot = snapshot(&s);
    let note_later = create_on(&mut s, 3, "Is the line too soft?");
    type_at(&mut s, 1, " Steam rises.");
    let end = s.script.paras[5].text.len();
    s.sel = Selection { anchor: Pos::new(4, s.script.paras[4].text.len()), focus: Pos::new(5, end) };
    run(&mut s, "text.delete", json!({}));
    run(&mut s, "file.save", json!({}));
    Story { s, root, snapshot, marta, note_marta, note_birds, note_later }
}

#[test]
fn restore_backup_reconciles_identity_with_the_current_text() {
    let d = dir();
    let Story { mut s, root, snapshot, marta, note_marta, note_birds, note_later } = story(d.path());
    assert_eq!(s.script.paras.len(), 5, "the birds are gone from the saved text");
    let text_before = std::fs::read(script_file(&root)).unwrap();

    let result = run(&mut s, "project.restoreBackup", json!({"path": snapshot}));

    assert_eq!(std::fs::read(script_file(&root)).unwrap(), text_before, "the text is not written");
    assert_eq!(result["restored"]["safetyCopy"].as_str().map(|p| std::path::Path::new(p).is_file()), Some(true));
    assert_eq!(s.script.paras[1].text, "Marta pours coffee. Steam rises.", "the window shows the text on disk");
    assert_eq!(block(&s, 1), marta, "a block edited after the backup keeps its id");
    assert_eq!(note_ids(&s), {
        let mut v = vec![note_marta.clone(), note_birds.clone()];
        v.sort();
        v
    });
    assert!(!note_ids(&s).contains(&note_later), "a note made after the backup is not in it");
    let kept = view(&s, &note_marta);
    assert_eq!((kept.state, kept.para), (AnchorState::Resolved, Some(1)));
    let lost = view(&s, &note_birds);
    assert_eq!((lost.state, lost.para), (AnchorState::Orphaned, None), "the note whose block is gone is not re-attached");
    let review = run(&mut s, "project.identityReview", json!({}));
    assert!(review.to_string().contains(&note_birds), "and it is listed to be checked: {review}");
    assert!(!s.dirty);
}

#[test]
fn the_current_state_is_kept_and_can_be_restored_in_turn() {
    let d = dir();
    let Story { mut s, snapshot, note_later, note_marta, .. } = story(d.path());
    let done = run(&mut s, "project.restoreBackup", json!({"path": snapshot}));
    assert!(!note_ids(&s).contains(&note_later));
    let safety = done["restored"]["safetyCopy"].as_str().unwrap().to_string();

    let listed = run(&mut s, "project.listBackups", json!({}));
    let kinds: Vec<(&str, bool)> =
        listed["backups"].as_array().unwrap().iter().map(|b| (b["kind"].as_str().unwrap(), b["restorable"].as_bool().unwrap())).collect();
    assert!(kinds.contains(&("safetyCopy", true)) && kinds.contains(&("daily", true)), "{listed}");
    assert_eq!(listed["supportedSchema"], 3);

    run(&mut s, "project.restoreBackup", json!({"path": safety}));
    assert!(note_ids(&s).contains(&note_later), "the state before the first restore is back");
    assert_eq!(view(&s, &note_marta).state, AnchorState::Resolved);
}

#[test]
fn restore_backup_is_human_only() {
    let s = Session::new(scriptcraft_doc::Script::new());
    for id in ["project.restoreBackup", "project.listBackups"] {
        assert!(s.registry.get(id).unwrap_or_else(|| panic!("{id} is registered")).human_only, "{id}");
    }
}

#[test]
fn unsaved_changes_stop_a_restore_and_nothing_changes() {
    let d = dir();
    let Story { mut s, snapshot, note_later, .. } = story(d.path());
    type_at(&mut s, 1, " Unsaved.");
    let err = s.run("project.restoreBackup", &json!({"path": snapshot})).unwrap_err();
    assert!(matches!(err, CmdError::Disabled(_)), "{err}");
    assert!(s.has_project() && s.dirty);
    assert!(s.script.paras[1].text.ends_with("Unsaved."));
    assert!(note_ids(&s).contains(&note_later));
}

#[test]
fn a_path_outside_the_backups_is_refused_and_the_project_stays_open() {
    let d = dir();
    let Story { mut s, root, .. } = story(d.path());
    for path in [root.join("storycraft.sqlite"), root.join("project.json"), d.path().join("night.fountain")] {
        let err = s.run("project.restoreBackup", &json!({"path": path.display().to_string()})).unwrap_err();
        assert!(matches!(err, CmdError::Failed(_)), "{err}");
        assert!(s.has_project(), "a refused restore does not close the project");
    }
}

#[test]
fn a_damaged_database_is_offered_its_backups_and_restored_without_an_open_project() {
    let d = dir();
    let Story { mut s, root, note_birds, note_marta, .. } = story(d.path());
    run(&mut s, "project.close", json!({}));
    let text_before = std::fs::read(script_file(&root)).unwrap();
    std::fs::write(root.join("storycraft.sqlite"), vec![0x5a_u8; 8192]).unwrap();

    let mut s = crate::tests_annotation::session(d.path());
    let err = s.run("file.open", &json!({"path": root.to_str().unwrap()})).unwrap_err();
    let Some(Pending::ProjectCorrupt { root: at, backups, .. }) = s.pending.clone() else { panic!("{err}") };
    assert_eq!((at.as_path(), backups >= 1), (root.as_path(), true), "{err}");
    assert_eq!(s.pending.as_ref().unwrap().json()["pending"], "projectCorrupt");
    assert!(!s.has_project());

    let listed = run(&mut s, "project.listBackups", json!({"root": root.to_str().unwrap()}));
    let newest = listed["backups"][0]["path"].as_str().unwrap().to_string();
    let done = run(&mut s, "project.restoreBackup", json!({"root": root.to_str().unwrap(), "path": newest}));

    assert_eq!(done["restored"]["kind"], "daily");
    assert!(s.has_project() && s.pending.is_none());
    assert_eq!(std::fs::read(script_file(&root)).unwrap(), text_before);
    assert_eq!(view(&s, &note_marta).state, AnchorState::Resolved);
    assert!(note_ids(&s).contains(&note_birds), "the rows are back");
    let again = reopen(d.path(), &root, json!({}));
    assert!(again.has_project(), "the restored project opens like any other");
}

/// Project B (damaged, with a backup holding two notes) under `d/b`, and a session with project A open under `d/a`.
fn damaged_project_beside_an_open_one(d: &Path) -> (Session, PathBuf, PathBuf, Story) {
    std::fs::create_dir_all(d.join("b")).unwrap();
    std::fs::create_dir_all(d.join("a")).unwrap();
    let mut b = story(&d.join("b"));
    run(&mut b.s, "project.close", json!({}));
    let root = b.root.clone();
    std::fs::write(root.join("storycraft.sqlite"), vec![0x5a_u8; 8192]).unwrap();
    let (a, a_root) = project_with(&d.join("a"), NIGHT);
    (a, a_root, root, b)
}

#[test]
fn a_damaged_project_is_restored_while_another_project_is_open() {
    let d = dir();
    let (mut a, a_root, root, b) = damaged_project_beside_an_open_one(d.path());
    let err = a.run("file.open", &json!({"path": root.to_str().unwrap()})).unwrap_err();
    assert!(matches!(a.pending, Some(Pending::ProjectCorrupt { .. })), "{err}");
    assert_eq!(a.project_root().as_deref(), Some(a_root.as_path()), "the open project is still A");

    let listed = run(&mut a, "project.listBackups", json!({"root": root.to_str().unwrap()}));
    let newest = listed["backups"][0]["path"].as_str().unwrap().to_string();
    let done = run(&mut a, "project.restoreBackup", json!({"root": root.to_str().unwrap(), "path": newest}));

    assert_eq!(done["restored"]["kind"], "daily");
    assert!(same_root(&a, &root), "B replaced A");
    assert!(a.pending.is_none());
    assert_eq!(view(&a, &b.note_marta).state, AnchorState::Resolved);
    assert!(note_ids(&a).contains(&b.note_birds), "the rows of the backup are back");
}

#[test]
fn unsaved_changes_in_the_open_project_stop_the_restore_of_another() {
    let d = dir();
    let (mut a, a_root, root, _b) = damaged_project_beside_an_open_one(d.path());
    type_at(&mut a, 1, " Unsaved.");
    let listed = run(&mut a, "project.listBackups", json!({"root": root.to_str().unwrap()}));
    let newest = listed["backups"][0]["path"].as_str().unwrap().to_string();
    let before = std::fs::read(root.join("storycraft.sqlite")).unwrap();

    let err = a.run("project.restoreBackup", &json!({"root": root.to_str().unwrap(), "path": newest})).unwrap_err();

    assert!(matches!(&err, CmdError::Disabled(m) if m.contains("save the project first")), "{err}");
    assert_eq!(a.project_root().as_deref(), Some(a_root.as_path()));
    assert!(a.dirty && a.script.paras[1].text.ends_with("Unsaved."));
    assert_eq!(std::fs::read(root.join("storycraft.sqlite")).unwrap(), before, "B was not touched");
}

#[test]
fn unsaved_edits_of_a_standalone_script_stop_the_restore_of_a_damaged_project() {
    let d = dir();
    let (_a, _a_root, root, _b) = damaged_project_beside_an_open_one(d.path());
    let mut s = crate::tests_annotation::session(d.path());
    let file = d.path().join("loose.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    type_at(&mut s, 1, " Unsaved.");
    let listed = run(&mut s, "project.listBackups", json!({"root": root.to_str().unwrap()}));
    let newest = listed["backups"][0]["path"].as_str().unwrap().to_string();

    let err = s.run("project.restoreBackup", &json!({"root": root.to_str().unwrap(), "path": newest})).unwrap_err();

    assert!(matches!(&err, CmdError::Disabled(m) if m.contains("save the script first")), "{err}");
    assert!(!s.has_project() && s.dirty && s.script.paras[1].text.ends_with("Unsaved."), "the unsaved script is still there");
}

#[test]
fn restore_reports_a_script_that_changed_since_the_backup() {
    let d = dir();
    let Story { mut s, snapshot: copy, .. } = story(d.path());
    let done = run(&mut s, "project.restoreBackup", json!({"path": copy}));
    assert_eq!(done["restored"]["changedOutside"], true, "the text was saved after the backup: it is adopted as it is");

    let d = dir();
    let (mut s, _) = project_with(d.path(), NIGHT);
    run(&mut s, "file.save", json!({}));
    let snap = snapshot(&s);
    let done = run(&mut s, "project.restoreBackup", json!({"path": snap}));
    assert_eq!(done["restored"]["changedOutside"], false, "nothing changed since the backup");
}

#[test]
fn a_missing_root_is_asked_for_when_no_project_is_open() {
    let mut s = Session::new(scriptcraft_doc::Script::new());
    for id in ["project.listBackups", "project.restoreBackup"] {
        let err = s.run(id, &json!({"path": "x"})).unwrap_err();
        assert!(matches!(err, CmdError::Params(_)), "{id}: {err}");
    }
}
