//! Project notes (SC-015a): anchors that follow their block, repair states, undo, permissions and recovery.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use scriptcraft_doc::Script;
use serde_json::{Value, json};
use storycraft_annotation::{AnchorKind, T_ANNOTATION};
use storycraft_bible::{Bible, Character, RenameRequest};
use storycraft_project::{Fault, FaultMode, Step};

use crate::project_file::{AnchorState, AnnotationView};
use crate::{CmdError, Session};

pub(super) const NIGHT: &str = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\nMARTA\nIs it morning?\n\nINT. GARDEN - DAY\n\nBirds.\n";

pub(super) fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

pub(super) fn session(dir: &Path) -> Session {
    let mut s = Session::new(Script::new());
    s.autosave_dir = Some(dir.join("data"));
    s
}

/// A project over `text`, with its root.
pub(super) fn project_with(dir: &Path, text: &str) -> (Session, PathBuf) {
    let file = dir.join("night.fountain");
    std::fs::write(&file, text).unwrap();
    let mut s = session(dir);
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    let root = dir.join("Night.storycraft");
    run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
    (s, root)
}

pub(super) fn reopen(dir: &Path, root: &Path, extra: Value) -> Session {
    let mut s = session(dir);
    let mut v = json!({"path": root.to_str().unwrap()});
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    run(&mut s, "file.open", v);
    s
}

pub(super) fn block(s: &Session, para: usize) -> String {
    s.script.paras[para].id.unwrap().to_string()
}

pub(super) fn create(s: &mut Session, anchor: Value, text: &str) -> String {
    run(s, "annotation.create", json!({"anchor": anchor, "text": text}))["id"].as_str().unwrap().to_string()
}

pub(super) fn create_on(s: &mut Session, para: usize, text: &str) -> String {
    let anchor = on_block(s, para);
    create(s, anchor, text)
}

pub(super) fn create_in(s: &mut Session, para: usize, start: usize, end: usize, text: &str) -> String {
    let anchor = passage(s, para, start, end);
    create(s, anchor, text)
}

pub(super) fn on_block(s: &Session, para: usize) -> Value {
    json!({"kind": "block", "block": block(s, para)})
}

pub(super) fn passage(s: &Session, para: usize, start: usize, end: usize) -> Value {
    json!({"kind": "selection", "block": block(s, para), "start": start, "end": end})
}

pub(super) fn notes(s: &Session) -> Vec<AnnotationView> {
    s.annotations().expect("a project is open").unwrap()
}

pub(super) fn view(s: &Session, id: &str) -> AnnotationView {
    notes(s).into_iter().find(|v| v.note.id == id).unwrap_or_else(|| panic!("no note {id}"))
}

pub(super) fn row(s: &Session, id: &str) -> Option<Value> {
    s.project.as_ref().unwrap().side_row(T_ANNOTATION, id).unwrap()
}

#[test]
fn block_note_follows_its_block_through_move_scene_save_reopen_and_undo() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "Check the coffee");
    assert_eq!((view(&s, &id).para, view(&s, &id).state), (Some(1), AnchorState::Resolved));

    run(&mut s, "scene.move", json!({"from": 0, "to": 1}));
    assert_eq!(s.script.paras[view(&s, &id).para.unwrap()].text, "Marta pours coffee.");
    assert_eq!(view(&s, &id).para, Some(3), "the kitchen scene is now second");
    assert!(s.undo());
    assert_eq!(view(&s, &id).para, Some(1));
    assert!(s.redo());
    assert_eq!(view(&s, &id).para, Some(3));

    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    let again = reopen(dir.path(), &root, json!({}));
    let v = view(&again, &id);
    assert_eq!((v.para, v.state, again.script.paras[3].text.as_str()), (Some(3), AnchorState::Resolved, "Marta pours coffee."));
}

/// A garden whose heading becomes ambiguous (two near-identical scenes after an outside edit), with a note on
/// the scene and another on an unrelated block of that scene.
fn ambiguous_garden(dir: &Path) -> (Session, String, String, String) {
    let text = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\nINT. GARDEN - DAY\n\nBirds.\n\nA cat watches the fence.\n";
    let (mut s, root) = project_with(dir, text);
    let garden = block(&s, 2);
    let scene_note = create(&mut s, json!({"kind": "scene", "scene": garden}), "Spring light");
    let block_note = create_on(&mut s, 4, "Cat is the fence");
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    let path = root.join("scripts/night.fountain");
    let before = std::fs::read_to_string(&path).unwrap();
    let after = before.replacen("INT. GARDEN - DAY\n\nBirds.", "INT. GARDEN - DAY - LATER\n\nBirds.\n\nINT. GARDEN - DAY\n\nBirds.", 1);
    assert_ne!(before, after);
    std::fs::write(&path, after).unwrap();
    (reopen(dir, &root, json!({"acceptExternal": true})), garden, scene_note, block_note)
}

/// The discriminating test of the anchor shape: a block note must not name its scene, or an ambiguous
/// sibling would "carry a link" through the scene id it shares.
#[test]
fn an_ambiguous_block_does_not_list_the_notes_of_its_sibling_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, garden, scene_note, block_note) = ambiguous_garden(dir.path());
    let review = run(&mut s, "project.identityReview", json!({}));
    let item = review["pending"].as_array().unwrap().iter().find(|i| i["old"] == garden.as_str()).unwrap_or_else(|| panic!("not listed: {review}"));
    let linked: Vec<&str> =
        item["links"].as_array().unwrap().iter().filter(|l| l["table"] == "annotation").filter_map(|l| l["row"].as_str()).collect();
    assert_eq!(linked, [scene_note.as_str()], "only the note on the scene is a link of its heading: {review}");
    assert!(!linked.contains(&block_note.as_str()));
    let v = view(&s, &scene_note);
    assert_eq!(v.state, AnchorState::Ambiguous, "the note waits with its scene");
    assert_eq!(view(&s, &block_note).state, AnchorState::Resolved, "the cat's block is untouched");
    assert_eq!(row(&s, &block_note).unwrap()["anchor"].get("scene_id"), None);
}

#[test]
fn a_scene_note_follows_the_candidate_the_author_confirms() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, garden, scene_note, _) = ambiguous_garden(dir.path());
    let review = run(&mut s, "project.identityReview", json!({}));
    let item = review["pending"].as_array().unwrap().iter().find(|i| i["old"] == garden.as_str()).unwrap();
    let candidate = item["candidates"][0]["id"].as_str().unwrap().to_string();
    run(&mut s, "project.confirmBlock", json!({"old": garden, "same": true, "candidate": candidate}));
    let v = view(&s, &scene_note);
    assert_eq!(v.state, AnchorState::Resolved);
    assert_eq!(s.script.paras[v.para.unwrap()].element, scriptcraft_doc::Element::SceneHeading);
}

/// `project.identityReview` is open to agents and `annotation.list` is not: the review must never carry the
/// words of a note, in its answer or in the machine rows an open recorded.
#[test]
fn the_links_to_check_never_repeat_the_words_of_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, garden, scene_note, _) = ambiguous_garden(dir.path());
    let review = run(&mut s, "project.identityReview", json!({}));
    let item = review["pending"].as_array().unwrap().iter().find(|i| i["old"] == garden.as_str()).unwrap();
    let link = item["links"].as_array().unwrap().iter().find(|l| l["table"] == "annotation").unwrap();
    assert_eq!((link["row"].as_str(), link["label"].as_str()), (Some(scene_note.as_str()), Some(scene_note.as_str())), "named by its id: {link}");
    assert!(!review.to_string().contains("Spring light"), "{review}");
    let recorded = s.project.as_ref().unwrap().with_project(|p| p.side_rows("identity_review")).unwrap();
    assert!(!recorded.is_empty());
    assert!(!format!("{recorded:?}").contains("Spring light"), "{recorded:?}");
}

/// A question the author answered is not a question any more: the note it holds is an orphan to repair, as the
/// panel already says, and not "ambiguous" with nothing left to answer.
#[test]
fn a_note_stops_being_ambiguous_once_the_author_answers_that_the_block_is_new() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, garden, scene_note, _) = ambiguous_garden(dir.path());
    let review = run(&mut s, "project.identityReview", json!({}));
    let item = review["pending"].as_array().unwrap().iter().find(|i| i["old"] == garden.as_str()).unwrap();
    let candidate = item["candidates"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(view(&s, &scene_note).state, AnchorState::Ambiguous);

    run(&mut s, "project.confirmBlock", json!({"old": garden, "same": false, "candidate": candidate}));
    assert_eq!(view(&s, &scene_note).state, AnchorState::Orphaned);
    let review = run(&mut s, "project.identityReview", json!({}));
    let dangling = review["dangling"].as_array().unwrap().iter().find(|g| g["old"] == garden.as_str()).unwrap_or_else(|| panic!("{review}"));
    assert_eq!(dangling["links"][0]["row"].as_str(), Some(scene_note.as_str()), "the panel agrees: {review}");

    assert!(s.undo());
    assert_eq!(view(&s, &scene_note).state, AnchorState::Ambiguous, "undoing the answer reopens the question");
}

const TWINS: &str = "INT. GARDEN - DAY\n\nBirds.\n\nINT. GARDEN - DAY\n\nBirds.\n";

/// Delete the first twin scene (its heading and its action).
fn delete_first_twin(s: &mut Session) {
    let end = s.script.paras[1].text.len();
    s.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(0, 0), focus: scriptcraft_doc::Pos::new(1, end) };
    run(s, "text.delete", json!({}));
}

#[test]
fn deleting_a_scene_orphans_its_notes_even_when_an_identical_scene_exists() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), TWINS);
    let birds = block(&s, 1);
    let twin = block(&s, 3);
    let id = create_on(&mut s, 1, "First garden");
    let before = row(&s, &id);

    delete_first_twin(&mut s);
    let v = view(&s, &id);
    assert_eq!((v.state, v.para), (AnchorState::Orphaned, None), "the twin's identical text is not the note's block");
    assert_eq!(row(&s, &id), before, "the row keeps its dead id: nothing was moved");
    assert!(s.script.paras.iter().all(|p| p.id.map(|i| i.to_string()) != Some(birds.clone())));
    assert_eq!(s.script.paras.iter().filter(|p| p.text == "Birds.").count(), 1);

    assert!(s.undo());
    assert_eq!(view(&s, &id).state, AnchorState::Resolved, "undo revives the id and the note with it");
    assert!(s.redo());
    run(&mut s, "file.save", json!({}));
    let review = run(&mut s, "project.identityReview", json!({}));
    let gone = review["dangling"].as_array().unwrap().iter().find(|g| g["old"] == birds.as_str()).unwrap_or_else(|| panic!("not listed: {review}"));
    assert_eq!((gone["links"][0]["table"].as_str(), gone["links"][0]["row"].as_str()), (Some("annotation"), Some(id.as_str())));

    run(&mut s, "project.close", json!({}));
    let again = reopen(dir.path(), &root, json!({}));
    let v = view(&again, &id);
    assert_eq!(v.state, AnchorState::Orphaned, "after a save and a reopen too");
    assert_eq!(again.script.paras.iter().filter_map(|p| p.id).filter(|i| i.to_string() == twin).count(), 1);
}

#[test]
fn a_repair_moves_the_note_and_leaves_its_text_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), TWINS);
    let id = create_on(&mut s, 1, "First garden");
    run(&mut s, "annotation.edit", json!({"id": id, "text": "Garden, first"}));
    delete_first_twin(&mut s);
    assert_eq!(view(&s, &id).state, AnchorState::Orphaned);

    let target = block(&s, s.script.paras.len() - 1);
    run(&mut s, "annotation.reanchor", json!({"id": id, "anchor": {"kind": "block", "block": target}}));
    let v = view(&s, &id);
    assert_eq!((v.state, v.note.text.as_str(), v.note.revisions.len()), (AnchorState::Resolved, "Garden, first", 1));
    assert!(s.undo());
    assert_eq!(view(&s, &id).state, AnchorState::Orphaned, "one undo takes the repair back");

    run(&mut s, "annotation.detach", json!({"id": id}));
    let v = view(&s, &id);
    assert_eq!((v.state, v.note.anchor.kind, v.note.text.as_str()), (AnchorState::Resolved, AnchorKind::Document, "Garden, first"));
}

#[test]
fn a_repair_to_a_missing_target_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "x");
    let label = s.undo_label();
    for anchor in [
        json!({"kind": "scene", "scene": "00000000-0000-7000-8000-000000000000"}),
        json!({"kind": "block", "block": block(&s, 1).replace('-', "")}),
        json!({"kind": "scene", "scene": block(&s, 1)}),
        json!({"kind": "mystery"}),
        json!({}),
    ] {
        assert!(s.run("annotation.reanchor", &json!({"id": id, "anchor": anchor})).is_err(), "{anchor}");
    }
    assert_eq!(s.undo_label(), label);
}

#[test]
fn a_passage_survives_typing_before_it_and_is_flagged_when_its_words_change() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), NIGHT);
    let id = create_in(&mut s, 1, 6, 11, "pours?");
    assert_eq!(view(&s, &id).range, Some(6..11));

    s.sel = crate::Selection::caret(scriptcraft_doc::Pos::new(1, 0));
    run(&mut s, "text.insert", json!({"text": "Then "}));
    let v = view(&s, &id);
    assert_eq!((v.state, v.range), (AnchorState::Resolved, Some(11..16)), "found again by its words");
    assert_eq!(row(&s, &id).unwrap()["anchor"]["start"], 6, "typing does not rewrite the stored hint");

    s.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(1, 11), focus: scriptcraft_doc::Pos::new(1, 16) };
    run(&mut s, "text.insert", json!({"text": "spills"}));
    let v = view(&s, &id);
    assert_eq!((v.state, v.para, v.range), (AnchorState::PassageLost, Some(1), None), "the quoted words are gone, the block is not");
    assert!(v.note.anchor.block_id.is_some(), "the note is kept");
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    let again = reopen(dir.path(), &root, json!({}));
    assert_eq!(view(&again, &id).state, AnchorState::PassageLost);
}

#[test]
fn a_passage_note_takes_the_session_selection_and_refuses_one_across_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    s.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(1, 0), focus: scriptcraft_doc::Pos::new(1, 5) };
    let id = create(&mut s, json!({"kind": "selection"}), "Marta");
    assert_eq!(view(&s, &id).range, Some(0..5));
    s.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(1, 2), focus: scriptcraft_doc::Pos::new(3, 2) };
    let err = s.run("annotation.create", &json!({"anchor": {"kind": "selection"}, "text": "x"})).unwrap_err();
    assert!(matches!(err, CmdError::Params(_)), "{err}");
    s.sel = crate::Selection::caret(scriptcraft_doc::Pos::new(1, 2));
    assert!(s.run("annotation.create", &json!({"anchor": {"kind": "selection"}, "text": "x"})).is_err(), "an empty selection is a block note");
}

fn with_marta(dir: &Path) -> Session {
    let (mut s, _) = project_with(dir, NIGHT);
    let patches = Bible::empty().create_character(Character::new("c-marta", "Marta")).unwrap();
    run(&mut s, "bible.apply", json!({"patches": patches}));
    run(&mut s, "file.save", json!({}));
    s
}

fn rename(s: &mut Session) -> Value {
    let request = RenameRequest { new_name: "Marthe".into(), keep_old_as_alias: false, ..Default::default() };
    let plan = s.bible().unwrap().unwrap().plan_rename("c-marta", &s.script, &request).unwrap();
    let edits: Vec<Value> = plan
        .edits
        .iter()
        .map(|e| json!({"para": e.para, "start": e.start, "end": e.end, "expected": e.expected, "replacement": e.replacement}))
        .collect();
    run(s, "bible.apply", json!({"action": "rename", "patches": plan.patches, "edits": edits}))
}

/// The discriminating test of ADR-004 "transport by a known command is a patch of the action": the
/// anchors are rewritten in the rename's own step, so one undo gives back text and anchors bit for bit.
#[test]
fn rename_moves_selection_anchors_in_the_same_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = with_marta(dir.path());
    let first = create_in(&mut s, 1, 0, 11, "Marta pours");
    let later = create_in(&mut s, 1, 12, 18, "coffee");
    let cue = create_in(&mut s, 2, 0, 5, "the cue");
    run(&mut s, "file.save", json!({}));
    let ids = [&first, &later, &cue];
    let rows_before: Vec<Option<Value>> = ids.iter().map(|i| row(&s, i)).collect();
    let text_before: Vec<String> = s.script.paras.iter().map(|p| p.text.clone()).collect();

    let r = rename(&mut s);
    assert_eq!(r["anchors"], 3);
    assert_eq!(s.undo_label(), Some("Rename character"));
    for (id, quote, start) in [(&first, "Marthe pours", 0), (&later, "coffee", 13), (&cue, "MARTHE", 0)] {
        let stored = row(&s, id).unwrap();
        assert_eq!(
            (stored["anchor"]["quote"].as_str(), stored["anchor"]["start"].as_u64()),
            (Some(quote), Some(start)),
            "{id}: the stored anchor moved"
        );
        let v = view(&s, id);
        assert_eq!(v.state, AnchorState::Resolved, "{id}");
        let at = v.range.unwrap();
        assert_eq!(&s.script.paras[v.para.unwrap()].text[at], quote);
    }

    assert!(s.undo());
    assert_eq!(s.script.paras.iter().map(|p| p.text.clone()).collect::<Vec<_>>(), text_before, "one undo gives the text back");
    assert_eq!(ids.iter().map(|i| row(&s, i)).collect::<Vec<_>>(), rows_before, "and the anchors, exactly");
    assert!(s.redo());
    assert_eq!(row(&s, &later).unwrap()["anchor"]["start"], 13);
}

#[test]
fn a_rename_that_cuts_across_a_passage_leaves_it_to_resolve_by_its_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = with_marta(dir.path());
    let id = create_in(&mut s, 1, 2, 11, "rta pours");
    let before = row(&s, &id);
    let r = rename(&mut s);
    assert_eq!(r["anchors"], 0, "the edit straddles the start of the passage");
    assert_eq!(row(&s, &id), before);
    assert_eq!(view(&s, &id).state, AnchorState::PassageLost);
}

#[test]
fn the_commands_that_write_notes_and_rebind_links_are_for_the_person_at_the_keyboard() {
    let listed = crate::cmd::registry().describe(None);
    let all = listed.as_array().unwrap();
    let ours: Vec<&Value> = all.iter().filter(|c| c["id"].as_str().is_some_and(|i| i.starts_with("annotation."))).collect();
    assert!(ours.len() >= 8, "{} annotation commands", ours.len());
    for c in ours {
        assert_eq!(c["humanOnly"], true, "{} must not be reachable by an agent", c["id"]);
        assert!(crate::cmd::is_human_only(c["id"].as_str().unwrap()));
    }
    assert!(crate::cmd::is_human_only("project.confirmBlock"), "it rebinds the links of notes: the author's call");
}

#[test]
fn an_edit_is_one_step_keeps_ten_versions_and_a_restore_is_a_new_edit() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "v0");
    for i in 1..=11 {
        run(&mut s, "annotation.edit", json!({"id": id, "text": format!("v{i}")}));
    }
    let n = view(&s, &id).note;
    assert_eq!((n.text.as_str(), n.revisions.len()), ("v11", 10));
    assert_eq!(n.revisions.last().map(|r| r.text.as_str()), Some("v1"), "v0 fell off the end");

    let label = s.undo_label();
    assert_eq!(run(&mut s, "annotation.edit", json!({"id": id, "text": " v11 "}))["changed"], false);
    assert_eq!(run(&mut s, "annotation.edit", json!({"id": id}))["changed"], false);
    assert_eq!(s.undo_label(), label, "a change that changes nothing makes no step");

    assert!(s.undo());
    assert_eq!(view(&s, &id).note.text, "v10", "one undo per edit, history included");
    assert_eq!(view(&s, &id).note.revisions.len(), 10);
    assert!(s.redo());

    run(&mut s, "annotation.restoreRevision", json!({"id": id, "index": 2}));
    let n = view(&s, &id).note;
    assert_eq!((n.text.as_str(), n.revisions[0].text.as_str()), ("v8", "v11"));
    assert!(s.undo());
    assert_eq!(view(&s, &id).note.text, "v11");
    assert!(s.run("annotation.restoreRevision", &json!({"id": id, "index": 10})).is_err());
}

#[test]
fn status_category_and_delete_are_each_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let id = create(&mut s, json!({"kind": "document"}), "General");
    run(&mut s, "annotation.setStatus", json!({"id": id, "status": "resolved"}));
    run(&mut s, "annotation.edit", json!({"id": id, "category": "staging", "private": false}));
    let n = view(&s, &id).note;
    assert_eq!((n.status, n.private, n.resolved_ms.is_some()), (storycraft_annotation::Status::Resolved, false, true));
    run(&mut s, "annotation.delete", json!({"id": id}));
    assert!(notes(&s).is_empty());
    assert!(s.undo());
    assert_eq!(view(&s, &id).note.category, storycraft_annotation::Category::Staging);
    assert!(s.undo());
    assert!(s.undo());
    assert_eq!(view(&s, &id).note.status, storycraft_annotation::Status::Open);
    assert!(s.run("annotation.setStatus", &json!({"id": id, "status": "done"})).is_err());
    assert!(s.run("annotation.delete", &json!({"id": "nope"})).is_err());
}

#[test]
fn an_older_project_opens_declares_the_table_and_keeps_its_schema_version() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), NIGHT);
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    drop(s);
    let db = root.join("storycraft.sqlite");
    let version = |c: &rusqlite::Connection| c.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0)).unwrap();
    let conn = rusqlite::Connection::open(&db).unwrap();
    let before = version(&conn);
    assert_eq!(before, storycraft_project::schema::latest(storycraft_project::schema::MIGRATIONS), "no migration is added");
    conn.execute("DELETE FROM side_tables WHERE name = 'annotation'", []).unwrap();
    drop(conn);

    let mut again = reopen(dir.path(), &root, json!({}));
    let id = create(&mut again, json!({"kind": "document"}), "Works on a project made before notes existed");
    assert_eq!(view(&again, &id).state, AnchorState::Resolved);
    run(&mut again, "file.save", json!({}));
    run(&mut again, "project.close", json!({}));
    drop(again);
    let conn = rusqlite::Connection::open(&db).unwrap();
    assert_eq!(version(&conn), before);
    let class: String = conn.query_row("SELECT class FROM side_tables WHERE name = 'annotation'", [], |r| r.get(0)).unwrap();
    assert_eq!(class, "author");
}

#[test]
fn the_text_limit_is_exact_and_a_refused_command_leaves_no_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let exact = "a".repeat(8192);
    let id = create_on(&mut s, 1, &exact);
    let label = s.undo_label();
    let too_long = format!("{exact}b");
    for bad in [
        json!({"anchor": on_block(&s, 1), "text": too_long}),
        json!({"anchor": on_block(&s, 1), "text": "  \n "}),
        json!({"anchor": on_block(&s, 1)}),
        json!({"text": "no anchor"}),
        json!({"anchor": on_block(&s, 1), "text": "x", "category": "mystery"}),
        json!({"anchor": passage(&s, 1, 0, 99), "text": "x"}),
        json!({"anchor": passage(&s, 1, 4, 4), "text": "x"}),
    ] {
        assert!(s.run("annotation.create", &bad).is_err(), "{bad}");
    }
    assert!(s.run("annotation.edit", &json!({"id": id, "text": too_long})).is_err());
    assert_eq!(s.undo_label(), label);
    assert_eq!(notes(&s).len(), 1);
}

#[test]
fn plain_fountain_refuses_project_notes_but_inline_notes_still_work() {
    let mut plain = Session::new(Script::new());
    run(&mut plain, "text.insert", json!({"text": "Birds sing."}));
    let err = plain.run("annotation.create", &json!({"anchor": {"kind": "document"}, "text": "x"})).unwrap_err();
    assert!(matches!(err, CmdError::Disabled(_)), "{err}");
    assert!(matches!(plain.run("annotation.list", &json!({})).unwrap_err(), CmdError::Disabled(_)));
    assert!(plain.annotations().is_none() && plain.annotation_counts().is_none());

    plain.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(0, 0), focus: scriptcraft_doc::Pos::new(0, 5) };
    run(&mut plain, "note.add", json!({"text": "Inline note", "author": "me"}));
    assert_eq!(plain.script.paras[0].notes.len(), 1, "script notes are untouched by this work");
}

#[test]
fn counts_tell_private_notes_from_the_others_and_inline_notes_are_not_counted() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    create(&mut s, json!({"kind": "document"}), "private by default");
    run(&mut s, "annotation.create", json!({"anchor": {"kind": "document"}, "text": "shared", "category": "production"}));
    s.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(1, 0), focus: scriptcraft_doc::Pos::new(1, 5) };
    run(&mut s, "note.add", json!({"text": "inline"}));
    let counts = s.annotation_counts().unwrap().unwrap();
    assert_eq!((counts.total, counts.private), (2, 1));
    assert_eq!(notes(&s).len(), 2);
}

#[test]
fn notes_survive_a_save_a_reopen_and_a_crash_after_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), NIGHT);
    let id = create_in(&mut s, 1, 6, 11, "pours");
    let other = create(&mut s, json!({"kind": "document"}), "survives the crash");
    s.sel = crate::Selection::caret(scriptcraft_doc::Pos::new(1, 0));
    run(&mut s, "text.insert", json!({"text": "So "}));
    s.project.as_ref().unwrap().with_project(|p| p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error })));
    assert!(s.run("file.save", &json!({})).is_err(), "the save died after its journal committed");
    drop(s);

    let again = reopen(dir.path(), &root, json!({}));
    assert!(again.script.paras[1].text.starts_with("So Marta"), "recovery replayed the text");
    assert_eq!(view(&again, &other).note.text, "survives the crash", "and the note rows of the same save");
    assert_eq!(view(&again, &id).range, Some(9..14), "the passage is found in the replayed text");
}

/// `scenes` scenes of a heading, a cue and a one-line speech: three blocks each.
fn long_script(scenes: usize) -> String {
    (0..scenes).map(|i| format!("INT. ROOM {i} - DAY\n\nCLARA\nthe light shifts, take {i}\n\n")).collect()
}

/// A speech saved with an empty verse line (a pending Shift+Enter) reads back without it: the block
/// differs from the session's while the count stays, so identifiers have to be carried by alignment.
#[test]
fn a_note_in_the_middle_of_a_long_script_survives_two_distant_edits_a_save_and_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), &long_script(1_667));
    assert_eq!(s.script.paras.len(), 5_001);
    let id = create_on(&mut s, 2_501, "Keep this beat");
    let anchored = block(&s, 2_501);
    for at in [101, 4_901] {
        assert_eq!(s.script.paras[at].element, scriptcraft_doc::Element::Dialogue);
        s.script.paras[at].text.push_str("\n\nand again");
    }
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));

    let again = reopen(dir.path(), &root, json!({}));
    let v = view(&again, &id);
    assert_eq!(v.state, AnchorState::Resolved, "the note is not left to the links to check");
    assert_eq!((v.para, block(&again, 2_501)), (Some(2_501), anchored), "it sits on the block it was written on");
}

const THREE_BLOCKS: &str = "INT. KITCHEN - NIGHT

Marta pours coffee.

He pours tea.
";

/// The same word sits in another block of the scene: a lost passage stays on its block and is never
/// resolved there (ADR-001: the search is the block's own; elsewhere is only a suggestion).
#[test]
fn a_lost_passage_is_never_looked_for_in_another_block() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), THREE_BLOCKS);
    let id = create_in(&mut s, 1, 6, 11, "pours?");
    let before = row(&s, &id);
    assert_eq!(s.script.paras[2].text, "He pours tea.");

    s.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(1, 6), focus: scriptcraft_doc::Pos::new(1, 11) };
    run(&mut s, "text.insert", json!({"text": "spills"}));
    assert!(s.script.paras[2].text.contains("pours"), "the quote still exists in the next block");
    let v = view(&s, &id);
    assert_eq!((v.state, v.para, v.range), (AnchorState::PassageLost, Some(1), None));
    assert_eq!(row(&s, &id), before, "nothing was rewritten");
}

fn raw_rows(s: &mut Session, rows: &[(&str, Value)]) {
    let patches: Vec<Value> = rows.iter().map(|(id, v)| json!({"table": T_ANNOTATION, "id": id, "expect": null, "value": v})).collect();
    run(s, "project.applyPatches", json!({"patches": patches}));
}

/// Notes live in one project-wide table: those of another document are neither listed against this script
/// (a block of that document would read as orphaned) nor transported by what is typed here.
#[test]
fn the_notes_of_another_document_are_not_listed_against_this_script() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let mine = create_on(&mut s, 1, "Check the coffee");
    let elsewhere = |id: &str, anchor: storycraft_annotation::Anchor| {
        let new = storycraft_annotation::NewAnnotation {
            anchor,
            text: "in the other document".into(),
            category: None,
            private: Some(false),
            author: String::new(),
            origin: storycraft_annotation::Origin::Human,
        };
        (id.to_string(), storycraft_annotation::Annotation::create(id, new, 1).unwrap().to_row())
    };
    let rows = [
        elsewhere("n-block", storycraft_annotation::Anchor::block("doc-b", &block(&s, 2))),
        elsewhere("n-doc", storycraft_annotation::Anchor::document("doc-b")),
    ];
    raw_rows(&mut s, &rows.iter().map(|(id, v)| (id.as_str(), v.clone())).collect::<Vec<_>>());
    assert!(row(&s, "n-block").is_some() && row(&s, "n-doc").is_some(), "both are stored");

    let listed: Vec<String> = notes(&s).into_iter().map(|v| v.note.id).collect();
    assert_eq!(listed, [mine], "only this document's notes are listed");
}

/// A row from a newer version is shown when it can be, counted always (private, since an export must assume
/// the worst), and no command of this version rewrites what it cannot read.
#[test]
fn a_row_a_newer_version_wrote_is_listed_counted_and_never_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let doc = s.project.as_ref().unwrap().doc_id();
    let mut future = storycraft_annotation::Annotation::create(
        "n-future",
        storycraft_annotation::NewAnnotation {
            anchor: storycraft_annotation::Anchor::document(&doc),
            text: "from a newer version".into(),
            category: None,
            private: Some(false),
            author: String::new(),
            origin: storycraft_annotation::Origin::Human,
        },
        1,
    )
    .unwrap()
    .to_row();
    future["category"] = json!("rehearsal");
    future["anchor"]["later"] = json!({"a": [1]});
    let unreadable = json!({"id": "n-odd", "anchor": {"kind": "act", "doc_id": doc}, "text": "an anchor kind this version lacks"});
    raw_rows(&mut s, &[("n-future", future.clone()), ("n-odd", unreadable.clone())]);

    let listed = notes(&s);
    assert_eq!(listed.len(), 1, "the readable one is listed");
    assert_eq!(listed[0].note.category, storycraft_annotation::Category::Other("rehearsal".into()));
    let counts = s.annotation_counts().unwrap().unwrap();
    assert_eq!((counts.total, counts.private, counts.unreadable), (2, 1, 1), "the unreadable row counts, as private");

    run(&mut s, "annotation.edit", json!({"id": "n-future", "text": "edited here"}));
    let kept = row(&s, "n-future").unwrap();
    assert_eq!((kept["category"].as_str(), kept["text"].as_str()), (Some("rehearsal"), Some("edited here")));
    assert_eq!(kept["anchor"]["later"], future["anchor"]["later"]);

    let label = s.undo_label();
    for (command, params) in [
        ("annotation.edit", json!({"id": "n-odd", "text": "x"})),
        ("annotation.delete", json!({"id": "n-odd"})),
        ("annotation.setStatus", json!({"id": "n-odd", "status": "resolved"})),
        ("annotation.detach", json!({"id": "n-odd"})),
    ] {
        assert!(s.run(command, &params).is_err(), "{command}");
    }
    assert_eq!((row(&s, "n-odd"), s.undo_label()), (Some(unreadable), label), "the row is as it was and no step was made");
}

/// The store refuses a save of more than `max_side_rows` pending rows, whole and for every later save
/// too: a note change that would cross the line is refused at the command, with the reason.
#[test]
fn a_note_change_that_would_overfill_one_save_is_refused_and_the_save_at_the_limit_goes_through() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = project_with(dir.path(), NIGHT);
    let max = s.project.as_ref().unwrap().with_project(|p| p.limits().max_side_rows);
    let filler: Vec<(String, Value)> = (0..max - 1).map(|i| (format!("r{i}"), json!({"filler": i}))).collect();
    let rows: Vec<(&str, Value)> = filler.iter().map(|(i, v)| (i.as_str(), v.clone())).collect();
    raw_rows(&mut s, &rows);
    assert_eq!(s.project.as_ref().unwrap().pending_patches().len(), max - 1);

    create(&mut s, json!({"kind": "document"}), "the last row one save takes");
    assert_eq!(s.project.as_ref().unwrap().pending_patches().len(), max);
    let label = s.undo_label();
    let err = s.run("annotation.create", &json!({"anchor": {"kind": "document"}, "text": "one too many"})).unwrap_err();
    assert!(matches!(&err, CmdError::Failed(m) if m.contains("save the project first")), "{err}");
    let first = notes(&s)[0].note.id.clone();
    assert!(s.run("annotation.edit", &json!({"id": first, "text": "changed"})).is_err(), "an edit is a row too");
    assert_eq!((s.undo_label(), s.project.as_ref().unwrap().pending_patches().len()), (label, max), "no partial write");

    run(&mut s, "file.save", json!({}));
    assert_eq!(s.project.as_ref().unwrap().pending_patches().len(), 0, "the save at exactly the limit went through");
    create(&mut s, json!({"kind": "document"}), "room again after the save");
}
