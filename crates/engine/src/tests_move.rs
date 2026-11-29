//! Scene moves (SC-016a): the id guard, the keyboard moves, what a move keeps in a project and
//! what a save of a file with comments does to them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use scriptcraft_doc::Pos;
use serde_json::{Value, json};

use crate::fountain_file::Pending;
use crate::tests_annotation::{NIGHT, create, create_on, notes, project_with, reopen, row, run, view};
use crate::tests_annotation_media::png;
use crate::tests_identity::{ids, story};
use crate::{CmdError, Selection, Session};

const COMMENTS: &str = include_str!("../../storycraft-corpus/fixtures/boneyard-notes.fountain");
const TWINS: &str = "INT. GARDEN - DAY\n\nBirds.\n\nINT. GARDEN - DAY\n\nBirds.\n\nINT. KITCHEN - NIGHT\n\nMarta pours coffee.\n";

fn scene_id(s: &Session, index: usize) -> String {
    s.scene_id_of(s.script.scenes()[index].para).unwrap().to_string()
}

fn order(s: &Session) -> Vec<String> {
    (0..s.script.scenes().len()).map(|i| scene_id(s, i)).collect()
}

fn caret_in(s: &mut Session, scene: usize) {
    s.sel = Selection::caret(Pos::new(s.script.scenes()[scene].para, 0));
}

#[test]
fn outline_move_with_a_stale_scene_guard_is_refused_and_changes_nothing() {
    let mut s = Session::new(story());
    let (first, second) = (scene_id(&s, 0), scene_id(&s, 1));
    let (before, depth) = (ids(&s.script), s.undo_depth());

    for guard in [json!(second), json!("00000000-0000-7000-8000-000000000000"), json!(""), json!(7)] {
        for (id, params) in
            [("outline.move", json!({"from": 0, "to": 2, "scene": guard})), ("scene.move", json!({"from": 0, "to": 2, "scene": guard}))]
        {
            let e = s.run(id, &params).unwrap_err();
            assert!(matches!(e, CmdError::Params(_)), "{id} {guard}: {e}");
        }
    }
    assert_eq!((ids(&s.script), s.undo_depth()), (before.clone(), depth), "a refused move leaves the script and the history alone");

    run(&mut s, "outline.move", json!({"from": 0, "to": 2, "scene": first}));
    assert_eq!(s.undo_depth(), depth + 1);
    assert_ne!(ids(&s.script), before);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "scene.move", json!({"from": 0, "to": 2, "scene": first}));
    assert_eq!(s.undo_depth(), depth + 1, "the guarded scene.move is one step too");
    run(&mut s, "scene.move", json!({"from": 2, "to": 0, "scene": null}));
    run(&mut s, "scene.move", json!({"from": 0, "to": 1}));
}

#[test]
fn an_outline_guard_never_matches_a_structure_point() {
    let mut s = Session::new(story());
    run(&mut s, "structure.add", json!({"kind": "act", "title": "Act I", "before": 0}));
    let list = run(&mut s, "outline.list", json!({}));
    assert_eq!(list["items"][0]["type"], "point");
    let guard = scene_id(&s, 0);
    let before = ids(&s.script);
    let e = s.run("outline.move", &json!({"from": 0, "to": 2, "scene": guard})).unwrap_err();
    assert!(matches!(e, CmdError::Params(_)), "{e}");
    assert_eq!(ids(&s.script), before);
    run(&mut s, "outline.move", json!({"from": 1, "to": 3, "scene": guard}));
}

#[test]
fn move_up_and_down_are_one_undo_step_each_and_end_stops_are_refused() {
    let mut s = Session::new(story());
    let start = order(&s);
    let depth = s.undo_depth();
    caret_in(&mut s, 1);

    run(&mut s, "scene.moveUp", json!({}));
    assert_eq!(order(&s), vec![start[1].clone(), start[0].clone(), start[2].clone()]);
    assert_eq!((s.undo_depth(), s.script.scene_of(s.sel.focus.para)), (depth + 1, Some(0)), "the caret follows the scene");

    let e = s.run("scene.moveUp", &json!({})).unwrap_err();
    assert!(matches!(e, CmdError::Disabled(_)), "{e}");
    assert_eq!(s.undo_depth(), depth + 1, "a refused move at the top adds no step");

    run(&mut s, "scene.moveDown", json!({}));
    run(&mut s, "scene.moveDown", json!({}));
    assert_eq!((order(&s), s.undo_depth()), (vec![start[0].clone(), start[2].clone(), start[1].clone()], depth + 3));
    assert!(s.run("scene.moveDown", &json!({})).is_err(), "the last scene cannot go down");
    assert_eq!(s.undo_depth(), depth + 3);

    for _ in 0..3 {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!(order(&s), start, "three undos, three moves");

    let registry = crate::cmd::registry().describe(Some(&s));
    for id in ["scene.move", "outline.move", "scene.moveUp", "scene.moveDown"] {
        let spec = registry.as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("{id}"));
        assert!(!crate::cmd::is_human_only(id) && spec.get("humanOnly").is_none(), "{id} stays callable by an agent");
        assert_eq!(spec["shortcut"], "", "{id} has no default shortcut");
    }
}

/// A project of twin scenes `A`, `B` and a kitchen where only `B` carries a sheet, a scene note and a block note
/// with a picture; returns the session, its root, `B`'s id and the block note.
fn twin_project(dir: &Path) -> (Session, PathBuf, String, String) {
    let (mut s, root) = project_with(dir, TWINS);
    let b = scene_id(&s, 1);
    run(
        &mut s,
        "scene.setSheet",
        json!({"scene": b, "objective": "Find the birds", "turning_point": "They flew", "extra_characters": ["c-a", "c-b"]}),
    );
    create(&mut s, json!({"kind": "scene", "scene": b}), "Spring light");
    let on_body = create_on(&mut s, 3, "Which birds?");
    let picture = dir.join("plan.png");
    std::fs::write(&picture, png(2, 2, [9, 8, 7])).unwrap();
    run(&mut s, "annotation.attachMedia", json!({"id": on_body, "kind": "image", "path": picture.to_str().unwrap()}));
    (s, root, b, on_body)
}

/// Everything the twin `B` carries, read back from its id.
fn what_b_keeps(s: &Session, b: &str, on_body: &str) -> Value {
    let sheets = s.scene_sheets().unwrap().unwrap();
    let at = s.script.scenes().iter().position(|sc| s.scene_id_of(sc.para).unwrap().to_string() == b);
    json!({
        "index": at,
        "sheet": sheets.get(b).map(|x| (x.objective.clone(), x.turning_point.clone(), x.extra_characters.clone())),
        "other_sheets": sheets.iter().filter(|(id, _)| id.as_str() != b).count(),
        "note_para": view(s, on_body).para,
        "media": row(s, on_body).unwrap()["media"].as_array().map(Vec::len),
        "notes": notes(s).len(),
    })
}

#[test]
fn a_moved_scene_keeps_sheet_scene_note_block_note_and_extra_characters_through_save_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root, b, on_body) = twin_project(dir.path());
    assert_eq!(what_b_keeps(&s, &b, &on_body)["index"], 1);

    run(&mut s, "scene.move", json!({"from": 1, "to": 0}));
    run(&mut s, "scene.move", json!({"from": 0, "to": 2}));
    let moved = what_b_keeps(&s, &b, &on_body);
    assert_eq!(moved["index"], 2, "the twin that carries the sheet is last");
    assert_eq!(moved["sheet"], json!(["Find the birds", "They flew", ["c-a", "c-b"]]));
    assert_eq!(moved["other_sheets"], 0, "no other scene took a sheet");
    assert_eq!((moved["note_para"].clone(), moved["media"].clone(), moved["notes"].clone()), (json!(5), json!(1), json!(2)));

    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    let again = reopen(dir.path(), &root, json!({}));
    assert_eq!(scene_id(&again, 2), b, "the scene kept its id through the file");
    assert_eq!(what_b_keeps(&again, &b, &on_body), moved);
    let problems = again.project.as_ref().unwrap().with_project(|p| p.verify_assets()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn undo_and_redo_of_a_move_restore_order_and_caret_and_never_touch_the_side_rows() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _root, b, on_body) = twin_project(dir.path());
    caret_in(&mut s, 1);
    let (start, side, depth) = (order(&s), what_b_keeps(&s, &b, &on_body), s.undo_depth());
    let (sheet_row, note_row) = (s.project.as_ref().unwrap().side_row("scene_sheet", &b).unwrap(), row(&s, &on_body));

    run(&mut s, "scene.move", json!({"from": 1, "to": 0}));
    assert_eq!(s.undo_depth(), depth + 1, "one step");
    let moved = order(&s);
    assert_eq!((moved[0].as_str(), what_b_keeps(&s, &b, &on_body)["index"].clone()), (b.as_str(), json!(0)));

    assert!(s.undo());
    assert_eq!((order(&s), s.script.scene_of(s.sel.focus.para), what_b_keeps(&s, &b, &on_body)), (start, Some(1), side));
    assert!(s.redo());
    assert_eq!((order(&s), s.script.scene_of(s.sel.focus.para)), (moved, Some(0)));
    assert!(s.undo());
    assert_eq!(s.project.as_ref().unwrap().side_row("scene_sheet", &b).unwrap(), sheet_row, "undo never rewrites the sheet row");
    assert_eq!(row(&s, &on_body), note_row);
}

fn save_after(dir: &Path, text: &str, from: usize, to: usize) -> (Result<Value, CmdError>, String, Session) {
    let file = dir.join("comments.fountain");
    std::fs::write(&file, text).unwrap();
    let mut s = Session::new(Default::default());
    s.autosave_dir = Some(dir.join("data"));
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    run(&mut s, "scene.move", json!({"from": from, "to": to}));
    let saved = s.run("file.save", &json!({}));
    (saved, std::fs::read_to_string(&file).unwrap(), s)
}

const COMMENT_TEXTS: [&str; 8] = [
    "Single-line boneyard before the first scene.",
    "note inline : vérifier le prénom",
    "Note sur sa propre ligne, avant le paragraphe suivant.",
    "boneyard inline dans une réplique",
    "Boneyard multi-ligne :",
    "INT. CAVE - NUIT",
    "Ceci ne doit pas apparaître.",
    "Dernier boneyard, en fin de fichier.",
];

#[test]
fn moving_a_scene_in_a_file_with_comments_keeps_every_comment_text() {
    for (from, to) in [(2, 0), (0, 2), (1, 2)] {
        let dir = tempfile::tempdir().unwrap();
        let (saved, text, _) = save_after(dir.path(), COMMENTS, from, to);
        let result = saved.unwrap_or_else(|e| panic!("{from}->{to}: {e}"));
        match result["outcome"].as_str() {
            Some("patch") => {}
            Some("fallback") => assert!(result["pristine"].is_string(), "{from}->{to}: a fallback keeps the original"),
            other => panic!("{from}->{to}: {other:?}"),
        }
        for c in COMMENT_TEXTS {
            assert!(text.contains(c), "{from}->{to}: `{c}` is gone from\n{text}");
        }
    }
}

#[test]
fn a_move_that_relocates_comments_says_so_in_the_save_result() {
    let dir = tempfile::tempdir().unwrap();
    let (saved, _, _) = save_after(dir.path(), COMMENTS, 0, 2);
    let result = saved.unwrap();
    let counted = |kind: &str| {
        result["normalizations"].as_array().unwrap().iter().filter(|n| n["kind"] == kind).map(|n| n["count"].as_u64().unwrap()).sum::<u64>()
    };
    assert_eq!((counted("boneyardsHoisted"), counted("inlineNotesMoved")), (2, 1), "{result}");
}

#[test]
fn a_project_save_carries_the_same_report() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _root) = project_with(dir.path(), COMMENTS);
    run(&mut s, "scene.move", json!({"from": 0, "to": 2}));
    let result = run(&mut s, "file.save", json!({}));
    assert!(!result["normalizations"].as_array().unwrap().is_empty(), "{result}");
}

#[test]
fn a_move_with_a_trailing_space_paragraph_is_never_a_silent_lossy_save() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("comments.fountain");
    std::fs::write(&file, COMMENTS).unwrap();
    let mut s = Session::new(Default::default());
    s.autosave_dir = Some(dir.path().join("data"));
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    // The parser trims the space on open, so it is put into the session the way an edit would.
    let train = s.script.paras.iter().position(|p| p.text == "Un train part.").unwrap();
    s.script.paras[train].text.push(' ');
    run(&mut s, "scene.move", json!({"from": 0, "to": 2}));

    let refused = s.run("file.save", &json!({})).unwrap_err();
    assert!(matches!(s.pending, Some(Pending::Fallback { .. })), "the save must ask first: {refused}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), COMMENTS, "nothing was written before the author agreed");

    let r = run(&mut s, "file.save", json!({"allowLossy": true}));
    let kept = std::fs::read_to_string(r["pristine"].as_str().expect("the original is kept once the author agrees")).unwrap();
    assert_eq!(kept, COMMENTS, "the copy holds every comment as it was");
}

#[test]
fn a_note_with_a_picture_moves_with_its_scene() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, root) = project_with(dir.path(), NIGHT);
    let id = create_on(&mut s, 1, "Look");
    let picture = dir.path().join("plan.png");
    std::fs::write(&picture, png(3, 2, [1, 2, 3])).unwrap();
    run(&mut s, "annotation.attachMedia", json!({"id": id, "kind": "image", "path": picture.to_str().unwrap(), "caption": "Plan"}));
    let sha = row(&s, &id).unwrap()["media"][0]["sha256"].as_str().unwrap().to_string();

    run(&mut s, "scene.move", json!({"from": 0, "to": 1}));
    assert_eq!(view(&s, &id).para, Some(3), "the kitchen is second now");
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));

    let again = reopen(dir.path(), &root, json!({}));
    let media = row(&again, &id).unwrap()["media"].clone();
    assert_eq!((media[0]["sha256"].as_str(), media[0]["caption"].as_str()), (Some(sha.as_str()), Some("Plan")));
    assert_eq!(view(&again, &id).para, Some(3));
    assert!(again.asset_file(&sha).unwrap().is_file());
}
