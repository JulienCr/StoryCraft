//! Restoring a script version (SC-034c1): one undo step, a `before_restore` version first, ids by the
//! registry's rules, nothing but the text touched, and the ordinary save afterwards.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use scriptcraft_doc::{Pos, Script};
use serde_json::{Value, json};
use storycraft_annotation::T_ANNOTATION;
use storycraft_bible::{Bible, Character, T_CHARACTER};

use crate::cmd::ai::{T_AUDIT, T_DECISIONS, T_PROPOSALS};
use crate::project_file::AnchorState;
use crate::project_file::versions::parse_stored;
use crate::tests_annotation::{NIGHT, block, create_on, project_with, reopen, view};
use crate::tests_project::{dir, run};
use crate::tests_versions_ai::accept_proposal;
use crate::{CmdError, Selection, Session};

fn type_at(s: &mut Session, para: usize, text: &str) {
    let end = s.script.paras[para].text.len();
    s.sel = Selection::caret(Pos::new(para, end));
    run(s, "text.insert", json!({"text": text}));
}

/// Delete the garden scene (its heading and its action) as whole paragraphs.
fn delete_garden(s: &mut Session) {
    let end = s.script.paras[5].text.len();
    s.sel = Selection { anchor: Pos::new(3, s.script.paras[3].text.len()), focus: Pos::new(5, end) };
    run(s, "text.delete", json!({}));
}

fn versions(s: &mut Session) -> Vec<Value> {
    run(s, "version.list", json!({}))["versions"].as_array().unwrap().clone()
}

fn newest_id(s: &mut Session) -> i64 {
    versions(s)[0]["id"].as_i64().unwrap()
}

fn ids(s: &Session) -> Vec<Option<scriptcraft_doc::BlockId>> {
    s.script.paras.iter().map(|p| p.id).collect()
}

fn texts(s: &Session) -> Vec<String> {
    s.script.paras.iter().map(|p| p.text.clone()).collect()
}

fn stored(s: &Session, id: i64) -> Script {
    let bytes = s.project.as_ref().unwrap().with_project(|p| p.read_version_text(id)).unwrap().unwrap();
    parse_stored(&bytes, None).unwrap()
}

#[test]
fn restore_is_one_undo_step_and_undo_returns_the_exact_previous_script() {
    let d = dir();
    let (mut s, _) = project_with(d.path(), NIGHT);
    let first = newest_id(&mut s);
    type_at(&mut s, 1, " Steam rises.");
    delete_garden(&mut s);
    run(&mut s, "file.save", json!({}));
    type_at(&mut s, 3, " Unsaved.");
    let before = s.script.clone();
    let steps = s.history_len();

    run(&mut s, "version.restore", json!({"versionId": first}));
    assert_eq!(s.history_len(), steps + 1, "one step, however many blocks changed");
    assert_eq!(s.undo_label(), Some("Restore version"));
    assert!(s.dirty);
    let restored = s.script.clone();
    assert_eq!(texts(&s), stored(&s, first).paras.iter().map(|p| p.text.clone()).collect::<Vec<_>>());

    assert!(s.undo());
    assert_eq!(s.script, before, "every block and every id is back");
    assert!(s.redo());
    assert_eq!(s.script, restored, "redo applies the same restore");
    assert!(s.undo());
    assert_eq!(s.script, before);
    assert_eq!(s.history_len(), steps, "the earlier steps are still there");
}

#[test]
fn restore_takes_a_before_restore_version_first() {
    let d = dir();
    let (mut s, root) = project_with(d.path(), NIGHT);
    let first = newest_id(&mut s);
    type_at(&mut s, 1, " Steam rises.");
    run(&mut s, "file.save", json!({}));
    type_at(&mut s, 3, " Never saved.");
    let session_script = s.script.clone();
    let file = root.join("scripts/night.fountain");
    let on_disk = std::fs::read(&file).unwrap();
    let rows = versions(&mut s).len();

    let out = run(&mut s, "version.restore", json!({"versionId": first}));
    assert_eq!(std::fs::read(&file).unwrap(), on_disk, "nothing reaches the file before a save");
    let rows_after = versions(&mut s);
    assert_eq!(rows_after.len(), rows + 1);
    let taken = rows_after.iter().find(|r| r["kind"] == "before_restore").expect("a before_restore row");
    assert_eq!((taken["pinned"].clone(), taken["revision"].clone(), taken["textKept"].clone()), (json!(true), Value::Null, json!(true)));
    assert_eq!(out["beforeRestore"]["id"], taken["id"]);
    assert!(stored(&s, taken["id"].as_i64().unwrap()).same_content(&session_script), "it holds the unsaved text the restore replaced");
    assert_ne!(taken["id"], json!(first));
}

#[test]
fn a_deleted_scene_comes_back_and_its_unchanged_blocks_keep_their_ids() {
    let d = dir();
    let (mut s, _) = project_with(d.path(), NIGHT);
    let first = newest_id(&mut s);
    let original = ids(&s);
    type_at(&mut s, 1, " Steam rises.");
    type_at(&mut s, 3, " Late.");
    delete_garden(&mut s);
    let untouched = s.script.paras[2].id;
    assert_eq!(s.script.paras.len(), 4);
    run(&mut s, "file.save", json!({}));

    run(&mut s, "version.restore", json!({"versionId": first}));
    assert_eq!(texts(&s).len(), 6);
    assert_eq!(s.script.paras[2].id, untouched, "the block between two edited ones keeps its id");
    assert_eq!(ids(&s)[..4].iter().filter(|i| i.is_some()).count(), 4);
    assert_eq!(s.script.paras[0].id, original[0]);
    assert_eq!(s.script.paras[2].id, original[2]);
    assert_eq!(ids(&s)[4..], original[4..], "the deleted scene is back with the ids it had: an equal fingerprint revives them");
}

#[test]
fn a_note_on_an_edited_block_is_not_reattached_after_restore() {
    let d = dir();
    let (mut s, _) = project_with(d.path(), NIGHT);
    let first = newest_id(&mut s);
    type_at(&mut s, 1, " Steam rises.");
    type_at(&mut s, 3, " Late.");
    let edited = create_on(&mut s, 1, "Steam, check");
    let unchanged = create_on(&mut s, 2, "Who is Marta?");
    let edited_id = block(&s, 1);
    run(&mut s, "file.save", json!({}));

    run(&mut s, "version.restore", json!({"versionId": first}));
    assert_eq!(s.script.paras[1].text, "Marta pours coffee.");
    assert_ne!(block(&s, 1), edited_id, "the old text does not take the id of the edited block back");
    let v = view(&s, &edited);
    assert_eq!((v.state, v.para), (AnchorState::Orphaned, None), "no note is attached by guesswork");
    let v = view(&s, &unchanged);
    assert_eq!((v.state, v.para), (AnchorState::Resolved, Some(2)), "a block whose text did not change keeps its note");

    run(&mut s, "file.save", json!({}));
    let review = run(&mut s, "project.identityReview", json!({}));
    let dangling = review["dangling"].as_array().unwrap().iter().find(|g| g["old"] == edited_id.as_str()).unwrap_or_else(|| panic!("{review}"));
    assert_eq!(dangling["links"][0]["row"].as_str(), Some(edited.as_str()), "it waits in the links to check");
}

#[test]
fn restore_leaves_scene_sheets_notes_and_bible_rows_untouched() {
    let d = dir();
    let (mut s, _) = project_with(d.path(), NIGHT);
    let first = newest_id(&mut s);
    type_at(&mut s, 1, " Steam rises.");
    delete_garden(&mut s);
    create_on(&mut s, 3, "Keep this");
    let scene = block(&s, 0);
    run(&mut s, "scene.setSheet", json!({"scene": scene, "objective": "Find the coffee"}));
    let patches = Bible::empty().create_character(Character::new("c-marta", "Marta")).unwrap();
    run(&mut s, "bible.apply", json!({"patches": patches}));
    accept_proposal(&mut s, 1, "p1", "pours", "spills");
    run(&mut s, "file.save", json!({}));

    let snapshot = |s: &Session| -> Vec<Vec<(String, Value)>> {
        let link = s.project.as_ref().unwrap();
        [T_ANNOTATION, "scene_sheet", T_CHARACTER, T_PROPOSALS, T_DECISIONS, T_AUDIT].iter().map(|t| link.live_rows(t).unwrap()).collect()
    };
    let before = snapshot(&s);
    assert!(before.iter().all(|rows| !rows.is_empty()), "each kind of row exists: {before:?}");
    let pending = s.project.as_ref().unwrap().pending_patches();

    run(&mut s, "version.restore", json!({"versionId": first}));
    assert_eq!(snapshot(&s), before);
    assert_eq!(s.project.as_ref().unwrap().pending_patches(), pending, "no side patch was added by the restore");
}

#[test]
fn saving_after_restore_parses_equal_to_the_version() {
    let d = dir();
    let (mut s, root) = project_with(d.path(), NIGHT);
    let first = newest_id(&mut s);
    type_at(&mut s, 1, " Steam rises.");
    delete_garden(&mut s);
    run(&mut s, "file.save", json!({}));
    let revision = s.project_revision().unwrap();

    run(&mut s, "version.restore", json!({"versionId": first}));
    run(&mut s, "file.save", json!({}));
    assert_eq!(s.project_revision(), Some(revision + 1), "the save after a restore is a new revision, history is never rewritten");
    assert!(!s.dirty);
    let written = std::fs::read(root.join("scripts/night.fountain")).unwrap();
    let (on_disk, version) = (parse_stored(&written, None).unwrap(), stored(&s, first));
    assert_eq!(on_disk.paras.len(), version.paras.len());
    assert!(on_disk.same_content(&version), "same blocks, same text, whatever the bytes");
}

#[test]
fn restore_over_an_external_edit_is_refused_at_save_not_overwritten() {
    let d = dir();
    let (mut s, root) = project_with(d.path(), NIGHT);
    let first = newest_id(&mut s);
    type_at(&mut s, 1, " Steam rises.");
    run(&mut s, "file.save", json!({}));
    let file = root.join("scripts/night.fountain");
    let outside = format!("{}\nINT. ROOF - DAY\n\nWritten in another editor.\n", std::fs::read_to_string(&file).unwrap());
    std::fs::write(&file, &outside).unwrap();

    run(&mut s, "version.restore", json!({"versionId": first}));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), outside, "the restore itself writes nothing");
    let refused = s.run("file.save", &json!({}));
    assert!(refused.is_err(), "the save that follows meets the external change");
    assert!(matches!(s.pending, Some(crate::fountain_file::Pending::ExternalChange { .. })));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), outside, "the outside edit is still there");
    assert!(s.dirty, "the restored text waits for the author's answer");
}

#[test]
fn a_version_whose_text_was_not_kept_cannot_be_restored() {
    let d = dir();
    let (mut s, root) = project_with(d.path(), NIGHT);
    type_at(&mut s, 1, " Steam rises.");
    run(&mut s, "file.save", json!({}));
    type_at(&mut s, 1, " Again.");
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    drop(s);

    let conn = rusqlite::Connection::open(root.join("storycraft.sqlite")).unwrap();
    conn.execute("UPDATE script_versions SET text_kept = 0 WHERE revision = 2", []).unwrap();
    conn.execute("INSERT INTO documents(doc_id, rel_path) VALUES ('another-doc', 'scripts/zz-other.fountain')", []).unwrap();
    conn.execute(
        "INSERT INTO script_versions(doc_id, revision, kind, text_sha256, text_size, codec, taken_at_ms) \
         SELECT 'another-doc', NULL, 'manual', text_sha256, text_size, codec, taken_at_ms FROM script_versions WHERE revision = 3",
        [],
    )
    .unwrap();
    let id_of = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    let (pruned, foreign) = (
        id_of("SELECT version_id FROM script_versions WHERE revision = 2"),
        id_of("SELECT version_id FROM script_versions WHERE doc_id = 'another-doc'"),
    );
    let third: String = conn.query_row("SELECT text_sha256 FROM script_versions WHERE revision = 3", [], |r| r.get(0)).unwrap();
    let missing = id_of("SELECT version_id FROM script_versions WHERE revision = 3");
    drop(conn);
    let mut s = reopen(d.path(), &root, json!({}));
    let kept = (s.script.clone(), s.history_len(), versions(&mut s).len());

    for (what, id) in [("text not kept", pruned), ("another document", foreign), ("unknown", 9999)] {
        let err = s.run("version.restore", &json!({"versionId": id})).unwrap_err();
        assert!(matches!(err, CmdError::Failed(_) | CmdError::Params(_)), "{what}: {err}");
    }
    assert!(matches!(s.run("version.restore", &json!({})), Err(CmdError::Params(_))));
    std::fs::remove_file(root.join("versions").join(&third[..2]).join(&third)).unwrap();
    assert!(s.run("version.restore", &json!({"versionId": missing})).is_err(), "a row that says kept but has no file is refused too");
    assert_eq!((s.script.clone(), s.history_len(), versions(&mut s).len()), kept, "a refusal changes nothing and records nothing");
    assert!(!s.dirty);
}

#[test]
fn restore_needs_a_project_and_is_for_the_author_only() {
    let d = dir();
    let file = d.path().join("plain.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut s = Session::new(Default::default());
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    assert!(matches!(s.run("version.restore", &json!({"versionId": 1})), Err(CmdError::Disabled(_))));
    assert!(crate::cmd::is_human_only("version.restore"));
}
