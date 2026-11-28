//! Hard line breaks in a speech: Shift+Enter, undo, caret motion, copy and paste.

use scriptcraft_doc::{Element, Para, Pos, Script};
use serde_json::json;

use crate::Session;

const FIRST: &str = "Premier vers,";

fn session() -> Session {
    Session::new(
        Script::from_paras(vec![
            Para::new(Element::SceneHeading, "INT. SALON - NUIT"),
            Para::new(Element::Character, "CLARA"),
            Para::new(Element::Dialogue, "Premier vers,deuxieme vers"),
            Para::new(Element::Action, "Elle sort."),
        ])
        .unwrap(),
    )
}

fn at(s: &mut Session, para: usize, off: usize) {
    s.run("caret.set", &json!({"para": para, "off": off})).unwrap();
}

#[test]
fn shift_enter_inserts_a_break_inside_the_speech_and_undo_removes_it() {
    let mut s = session();
    at(&mut s, 2, FIRST.len());
    s.run("text.lineBreak", &json!({})).unwrap();
    assert_eq!(s.script.paras.len(), 4, "still one paragraph per speech");
    assert_eq!(s.script.paras[2].text, "Premier vers,\ndeuxieme vers");
    assert_eq!(s.sel.focus, Pos::new(2, FIRST.len() + 1));
    assert!(s.undo());
    assert_eq!(s.script.paras[2].text, "Premier vers,deuxieme vers");
}

#[test]
fn a_break_replaces_the_selection_and_typing_continues_on_the_next_line() {
    let mut s = session();
    at(&mut s, 2, FIRST.len());
    s.run("caret.right", &json!({"extend": true})).unwrap();
    s.run("text.lineBreak", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "Second"})).unwrap();
    assert_eq!(s.script.paras[2].text, "Premier vers,\nSecondeuxieme vers");
}

#[test]
fn a_break_does_nothing_outside_dialogue() {
    let mut s = session();
    at(&mut s, 3, 4);
    s.run("text.lineBreak", &json!({})).unwrap();
    assert_eq!(s.script.paras[3].text, "Elle sort.");
    assert_eq!(s.script.paras.len(), 4);
}

#[test]
fn arrows_cross_a_break_and_backspace_joins_the_lines() {
    let mut s = session();
    at(&mut s, 2, FIRST.len());
    s.run("text.lineBreak", &json!({})).unwrap();
    s.run("caret.left", &json!({})).unwrap();
    assert_eq!(s.sel.focus, Pos::new(2, FIRST.len()));
    s.run("caret.right", &json!({})).unwrap();
    assert_eq!(s.sel.focus, Pos::new(2, FIRST.len() + 1));
    s.run("text.backspace", &json!({})).unwrap();
    assert_eq!(s.script.paras[2].text, "Premier vers,deuxieme vers");
}

#[test]
fn up_and_down_move_between_verse_lines_of_one_paragraph() {
    let mut s = session();
    at(&mut s, 2, FIRST.len());
    s.run("text.lineBreak", &json!({})).unwrap();
    s.run("caret.up", &json!({})).unwrap();
    assert_eq!(s.sel.focus.para, 2);
    assert!(s.sel.focus.off <= FIRST.len(), "{:?}", s.sel.focus);
    s.run("caret.down", &json!({})).unwrap();
    assert_eq!(s.sel.focus.para, 2);
    assert!(s.sel.focus.off > FIRST.len(), "{:?}", s.sel.focus);
}

#[test]
fn copying_across_a_break_inside_one_speech_pastes_the_break_back() {
    let mut s = session();
    at(&mut s, 2, FIRST.len());
    s.run("text.lineBreak", &json!({})).unwrap();
    s.run("select.para", &json!({"para": 2})).unwrap();
    let copied = s.run("edit.copy", &json!({})).unwrap();
    let text = copied["text"].as_str().unwrap().to_string();
    assert_eq!(text, "Premier vers,\ndeuxieme vers");
    s.run("select.para", &json!({"para": 2})).unwrap();
    s.run("text.backspace", &json!({})).unwrap();
    s.run("edit.paste", &json!({"text": text})).unwrap();
    assert_eq!(s.script.paras.len(), 4, "the lines did not become paragraphs");
    assert_eq!(s.script.paras[2].text, "Premier vers,\ndeuxieme vers");
}

/// Saving a speech that holds blanks Fountain cannot keep: the file is left alone, and the result and
/// the status say what was not kept.
#[test]
fn a_save_tells_the_author_which_verse_blanks_fountain_does_not_keep() {
    let dir = std::env::temp_dir().join(format!("storycraft-verse-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("piece.fountain");
    let src = "INT. SALON - NUIT\n\nCLARA\nPremier vers,\nsecond vers.\n";
    std::fs::write(&file, src).unwrap();
    let mut s = Session::new(Script::new());
    s.pristine_dir = Some(dir.join("pristine"));
    s.run("file.open", &json!({"path": file.to_str().unwrap()})).unwrap();
    let at = s.script.paras.iter().position(|p| p.element == Element::Dialogue).unwrap();
    // A trailing break, an empty line and a leading space: three lines Fountain cannot hold.
    s.script.paras[at].text = "Premier vers,\n\n second vers.\n".into();
    let quiet = s.run("file.save", &json!({})).unwrap();
    assert_eq!(quiet["outcome"], "unchanged");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), src, "nothing expressible changed");
    assert_eq!(quiet["normalizations"], json!([{"kind": "verseBlanksDropped", "count": 3}]));
    assert!(s.status.contains("3 verse lines with empty lines or indentation in a speech"), "{}", s.status);
    // Another edit makes it a patch: the same report rides with the normalizations.
    s.script.paras[at].text.insert_str(0, "Zéro. ");
    let patched = s.run("file.save", &json!({})).unwrap();
    assert_eq!(patched["outcome"], "patch");
    assert!(patched["normalizations"].as_array().unwrap().iter().any(|n| n["kind"] == "verseBlanksDropped"), "{patched}");
    assert!(std::fs::read_to_string(&file).unwrap().contains("Zéro. Premier vers,\nsecond vers.\n"));
    let clean = s.run("file.save", &json!({})).unwrap();
    assert_eq!(clean["written"], false);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pasting_plain_text_with_newlines_still_starts_new_paragraphs() {
    let mut s = session();
    at(&mut s, 3, 0);
    s.run("edit.paste", &json!({"text": "un\ndeux"})).unwrap();
    assert!(s.script.paras.len() > 4);
}
