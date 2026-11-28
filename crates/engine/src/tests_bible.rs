//! `bible.apply`: the rows of a bible action and the text edits of a rename are one undo step,
//! checked against the live bible before anything moves.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use scriptcraft_doc::Script;
use serde_json::{Value, json};
use storycraft_bible::{Bible, Character, EntityRef, Fact, RenameRequest};

use crate::Session;

const NIGHT: &str = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\nMARTA\nIs it morning?\n";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn project(dir: &Path) -> Session {
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut s = Session::new(Script::new());
    s.autosave_dir = Some(dir.join("data"));
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    run(&mut s, "project.create", json!({"path": dir.join("Night.storycraft").to_str().unwrap()}));
    s
}

fn text(s: &Session) -> Vec<String> {
    s.script.paras.iter().map(|p| p.text.clone()).collect()
}

fn bible(s: &Session) -> Bible {
    s.bible().expect("a project is open").unwrap()
}

fn apply(s: &mut Session, patches: &[storycraft_project::SidePatch]) {
    run(s, "bible.apply", json!({"patches": patches}));
}

/// A project holding the character Marta, saved, so the first undo has nothing but the rename to undo.
fn with_marta(dir: &Path) -> Session {
    let mut s = project(dir);
    let patches = Bible::empty().create_character(Character::new("c-marta", "Marta")).unwrap();
    apply(&mut s, &patches);
    run(&mut s, "file.save", json!({}));
    s
}

fn rename_request() -> RenameRequest {
    RenameRequest { new_name: "Marthe".into(), keep_old_as_alias: false, ..Default::default() }
}

#[test]
fn a_rename_is_one_undo_step_for_the_text_and_the_bible() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = with_marta(dir.path());
    let before = text(&s);
    let plan = bible(&s).plan_rename("c-marta", &s.script, &rename_request()).unwrap();
    assert!(!plan.edits.is_empty() && !plan.patches.is_empty());
    run(
        &mut s,
        "bible.apply",
        json!({"action": "rename", "patches": plan.patches, "edits": plan.edits.iter().map(|e| json!({
        "para": e.para, "start": e.start, "end": e.end, "expected": e.expected, "replacement": e.replacement})).collect::<Vec<_>>()}),
    );
    assert!(text(&s).iter().any(|t| t == "MARTHE") && text(&s).iter().any(|t| t.starts_with("Marthe pours")));
    assert_eq!(bible(&s).character("c-marta").unwrap().name, "Marthe");
    assert_eq!(s.undo_label(), Some("Rename character"));

    assert!(s.undo());
    assert_eq!(text(&s), before, "one undo gives the text back");
    assert_eq!(bible(&s).character("c-marta").unwrap().name, "Marta", "and the bible with it");
    assert!(s.redo());
    assert_eq!(bible(&s).character("c-marta").unwrap().name, "Marthe");
    assert!(text(&s).iter().any(|t| t == "MARTHE"));
}

/// The control of the test above: the same rename sent as two commands needs two undos, so a
/// single-undo assertion fails on it. This pins down what the one-step test discriminates.
#[test]
fn the_same_rename_as_two_commands_needs_two_undos() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = with_marta(dir.path());
    let plan = bible(&s).plan_rename("c-marta", &s.script, &rename_request()).unwrap();
    let text_step =
        s.group("Edit text", |s| storycraft_bible::apply_text_edits(&mut s.script, &plan.edits).map(|()| ((), None)).map_err(|e| e.to_string()));
    assert!(text_step.is_ok());
    apply(&mut s, &plan.patches);
    assert!(s.undo());
    assert!(text(&s).iter().any(|t| t == "MARTHE"), "two steps: the first undo left the text renamed");
    assert_eq!(bible(&s).character("c-marta").unwrap().name, "Marta", "while the bible went back");
}

#[test]
fn a_stale_rename_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = with_marta(dir.path());
    let plan = bible(&s).plan_rename("c-marta", &s.script, &rename_request()).unwrap();
    let edits: Vec<Value> = plan
        .edits
        .iter()
        .map(|e| json!({"para": e.para, "start": e.start, "end": e.end, "expected": e.expected, "replacement": e.replacement}))
        .collect();
    s.sel = crate::Selection::caret(scriptcraft_doc::Pos::new(plan.edits[0].para, plan.edits[0].start));
    run(&mut s, "text.insert", json!({"text": "x"}));
    let (script, steps) = (text(&s), s.undo_label());
    let err = s.run("bible.apply", &json!({"action": "rename", "patches": plan.patches, "edits": edits})).unwrap_err();
    assert!(err.to_string().contains("changed"), "{err}");
    assert_eq!(text(&s), script);
    assert_eq!(bible(&s).character("c-marta").unwrap().name, "Marta", "the rows did not move either");
    assert_eq!(s.undo_label(), steps, "no step was pushed");
}

#[test]
fn a_patch_cannot_make_an_ai_fact_canonical() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = with_marta(dir.path());
    let mut fact = Fact::new("f-1", EntityRef::character("c-marta"), "eyes", "green");
    fact.standing = storycraft_bible::Standing::machine(storycraft_bible::Provenance::AiSuggested);
    let patches = bible(&s).create_fact(fact).unwrap();
    let forged: Vec<_> = patches
        .into_iter()
        .map(|mut p| {
            if let Some(Value::Object(row)) = p.value.as_mut() {
                row.insert("status".into(), json!("canonical"));
            }
            p
        })
        .collect();
    let err = s.run("bible.apply", &json!({"patches": forged})).unwrap_err();
    assert!(err.to_string().contains("human confirmation"), "{err}");
    assert!(bible(&s).fact("f-1").is_none());
}

#[test]
fn only_bible_tables_and_the_rename_action_take_those_params() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = with_marta(dir.path());
    let other = json!([{"table": "notes", "id": "n", "expect": null, "value": {}}]);
    assert!(s.run("bible.apply", &json!({"patches": other})).is_err());
    let patches = Bible::empty().create_character(Character::new("c-zed", "Zed")).unwrap();
    let edit = json!([{"para": 0, "start": 0, "end": 1, "expected": "I", "replacement": "X"}]);
    let err = s.run("bible.apply", &json!({"patches": patches, "edits": edit})).unwrap_err();
    assert!(err.to_string().contains("rename"), "{err}");
}

#[test]
fn the_epoch_moves_with_an_action_an_undo_and_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = project(dir.path());
    let epoch = |s: &Session| s.bible_key().unwrap().2;
    let start = epoch(&s);
    let patches = Bible::empty().create_character(Character::new("c-marta", "Marta")).unwrap();
    apply(&mut s, &patches);
    let acted = epoch(&s);
    assert!(acted > start);
    s.undo();
    let undone = epoch(&s);
    assert!(undone > acted);
    s.redo();
    run(&mut s, "file.save", json!({}));
    assert!(epoch(&s) > undone);
    assert!(bible(&s).character("c-marta").is_some());
}
