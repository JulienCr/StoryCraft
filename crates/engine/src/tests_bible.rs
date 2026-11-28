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

/// A project with Marta and an AI-suggested fact about her, still a proposal; returns the fact's row.
fn with_an_ai_fact(dir: &Path) -> (Session, Value) {
    let mut s = with_marta(dir);
    let mut fact = Fact::new("f-1", EntityRef::character("c-marta"), "eyes", "green");
    fact.standing = storycraft_bible::Standing::machine(storycraft_bible::Provenance::AiSuggested);
    let patches = bible(&s).create_fact(fact).unwrap();
    let row = patches[0].value.clone().unwrap();
    apply(&mut s, &patches);
    (s, row)
}

/// The fact row `old` rewritten by `edit`, sent as one patch.
fn rewrite(s: &mut Session, old: &Value, edit: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Result<Value, crate::CmdError> {
    let mut new = old.clone();
    edit(new.as_object_mut().unwrap());
    let patch = json!([{"table": "bible_fact", "id": "f-1", "expect": old, "value": new}]);
    s.run("bible.apply", &json!({"patches": patch}))
}

#[test]
fn a_forged_patch_cannot_make_a_machine_made_fact_canonical() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, row) = with_an_ai_fact(dir.path());
    let status = |s: &Session| bible(s).fact("f-1").unwrap().standing.status;
    assert_eq!(status(&s), storycraft_bible::CanonStatus::AiProposal);

    let err = rewrite(&mut s, &row, |r| {
        r.insert("status".into(), json!("canonical"));
        r.insert("provenance".into(), json!("manual"));
    })
    .unwrap_err();
    assert!(err.to_string().contains("provenance"), "a provenance flip: {err}");

    let err = rewrite(&mut s, &row, |r| {
        r.insert("status".into(), json!("canonical"));
        r.insert("confirmed_by".into(), json!("mallory"));
        r.insert("value".into(), json!("red"));
    })
    .unwrap_err();
    assert!(err.to_string().contains("changing nothing else"), "a confirmation that also rewrites the fact: {err}");

    let err = rewrite(&mut s, &row, |r| {
        r.insert("status".into(), json!("canonical"));
    })
    .unwrap_err();
    assert!(err.to_string().contains("human confirmation"), "no confirmer at all: {err}");

    let err = rewrite(&mut s, &row, |r| {
        r.insert("provenance".into(), json!("manual"));
    })
    .unwrap_err();
    assert!(err.to_string().contains("AI proposal"), "a provenance flip alone is refused already by the bible: {err}");
    assert_eq!(status(&s), storycraft_bible::CanonStatus::AiProposal, "nothing moved");
    assert_eq!(bible(&s).fact("f-1").unwrap().standing.provenance, storycraft_bible::Provenance::AiSuggested);
}

#[test]
fn a_new_machine_made_row_cannot_start_as_canon_even_with_a_confirmer() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = with_marta(dir.path());
    let mut fact = Fact::new("f-1", EntityRef::character("c-marta"), "eyes", "green");
    fact.standing = storycraft_bible::Standing::machine(storycraft_bible::Provenance::AiSuggested);
    let forged: Vec<_> = bible(&s)
        .create_fact(fact)
        .unwrap()
        .into_iter()
        .map(|mut p| {
            if let Some(Value::Object(row)) = p.value.as_mut() {
                row.insert("status".into(), json!("canonical"));
                row.insert("confirmed_by".into(), json!("mallory"));
            }
            p
        })
        .collect();
    let err = s.run("bible.apply", &json!({"patches": forged})).unwrap_err();
    assert!(err.to_string().contains("cannot start as canon"), "{err}");
    assert!(bible(&s).fact("f-1").is_none());
}

#[test]
fn a_confirmation_written_exactly_as_promote_writes_it_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, row) = with_an_ai_fact(dir.path());
    rewrite(&mut s, &row, |r| {
        r.insert("status".into(), json!("canonical"));
        r.insert("confirmed_by".into(), json!("Ada"));
    })
    .unwrap();
    let f = bible(&s).fact("f-1").unwrap().clone();
    assert_eq!((f.standing.status, f.standing.confirmed_by.as_deref()), (storycraft_bible::CanonStatus::Canonical, Some("Ada")));
}

#[test]
fn only_bible_tables_and_the_rename_action_take_those_params() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = with_marta(dir.path());
    s.project.clone().unwrap().declare_side_table("notes", storycraft_project::SideClass::Author).unwrap();
    let other = json!([{"table": "notes", "id": "n", "expect": null, "value": {}}]);
    let err = s.run("bible.apply", &json!({"patches": other})).unwrap_err();
    assert!(err.to_string().contains("is not a story bible table"), "a declared author table that is not the bible's: {err}");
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
