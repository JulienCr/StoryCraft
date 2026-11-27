//! Editing around multibyte characters, through `Session::run` and `Script` methods.

use scriptcraft_doc::{Pos, Script};
use scriptcraft_engine::{CmdError, Selection, Session};
use scriptcraft_fountain::parse;
use serde_json::json;
use std::panic::{AssertUnwindSafe, catch_unwind};
use storycraft_corpus::golden::{check, visible};

fn unicode_script() -> Script {
    let src = storycraft_corpus::FOUNTAIN_FIXTURES.iter().find(|(n, _)| *n == "unicode").map(|(_, s)| *s).unwrap_or("");
    parse(src)
}

fn assert_boundaries(script: &Script, ctx: &str) {
    for (i, p) in script.paras.iter().enumerate() {
        for s in &p.spans {
            assert!(p.text.is_char_boundary(s.start) && p.text.is_char_boundary(s.end), "{ctx}: span off boundary in para {i}");
        }
        for n in &p.notes {
            assert!(p.text.is_char_boundary(n.start) && p.text.is_char_boundary(n.end), "{ctx}: note off boundary in para {i}");
        }
    }
}

fn session_at(script: &Script, para: usize, off: usize) -> Session {
    let mut s = Session::new(script.clone());
    s.sel = Selection::caret(Pos::new(para, off));
    s
}

/// Every char boundary of every paragraph: edit, undo, redo, and compare whole scripts.
#[test]
fn edits_at_every_char_boundary_undo_and_redo_exactly() {
    let base = Session::new(unicode_script()).script;
    let ops: [(&str, serde_json::Value); 5] = [
        ("text.insert", json!({"text": "é😀👨\u{200d}👩\u{200d}👧e\u{301}"})),
        ("text.backspace", json!({})),
        ("text.delete", json!({})),
        ("text.enter", json!({})),
        ("text.insert", json!({"text": "ligne un\nligne deux"})),
    ];
    for para in 0..base.paras.len() {
        let text = base.paras[para].text.clone();
        let offsets: Vec<usize> = (0..=text.len()).filter(|o| text.is_char_boundary(*o)).collect();
        for off in offsets {
            for (id, params) in &ops {
                let mut s = session_at(&base, para, off);
                let before = s.script.clone();
                let ctx = format!("{id} at para {para} off {off}");
                let r = catch_unwind(AssertUnwindSafe(|| s.run(id, params)));
                assert!(r.is_ok(), "{ctx}: panicked");
                // Session::run converts a command panic into Err(Failed) and restores the script.
                if let Ok(Err(e)) = &r {
                    assert!(!matches!(e, CmdError::Failed(_)), "{ctx}: command failed: {e:?}");
                }
                assert_boundaries(&s.script, &ctx);
                let sel = s.script.clamp(s.sel.focus);
                assert_eq!(sel, s.sel.focus, "{ctx}: caret left off a char boundary");
                let after = s.script.clone();
                if after != before {
                    assert!(s.undo(), "{ctx}: nothing to undo");
                    assert_eq!(s.script, before, "{ctx}: undo did not restore the script");
                    assert!(s.redo(), "{ctx}: nothing to redo");
                    assert_eq!(s.script, after, "{ctx}: redo did not restore the edit");
                }
            }
        }
    }
}

#[test]
fn selection_delete_across_paragraphs_with_emoji_undoes() {
    let base = Session::new(unicode_script()).script;
    let last = base.paras.len() - 1;
    let mut s = Session::new(base.clone());
    s.sel = Selection { anchor: Pos::new(1, 0), focus: Pos::new(last, base.paras[last].text.len()) };
    s.run("text.delete", &json!({})).expect("delete selection");
    assert!(s.script.paras.len() < base.paras.len());
    assert_boundaries(&s.script, "multi-paragraph delete");
    assert!(s.undo());
    assert_eq!(s.script, base);
}

/// Offsets that fall inside a character: the library must snap, never panic or corrupt.
#[test]
fn offsets_inside_a_character_never_panic() {
    let base = Session::new(unicode_script()).script;
    let mut report = String::new();
    for para in 0..base.paras.len() {
        let text = &base.paras[para].text;
        for off in (0..=text.len()).filter(|o| !text.is_char_boundary(*o)) {
            let mut sc = base.clone();
            let ins = catch_unwind(AssertUnwindSafe(|| sc.insert_text(Pos::new(para, off), "X")));
            assert!(ins.is_ok(), "insert_text panicked at para {para} off {off}");
            assert_boundaries(&sc, "insert inside char");
            let mut sd = base.clone();
            let del = catch_unwind(AssertUnwindSafe(|| sd.delete_range(Pos::new(para, off), Pos::new(para, text.len()))));
            assert!(del.is_ok(), "delete_range panicked at para {para} off {off}");
            assert_boundaries(&sd, "delete inside char");
            let snapped = sc.paras[para].text.find('X').unwrap_or(usize::MAX);
            report.push_str(&format!("para {para} off {off}: insert snapped to {snapped}\n"));
        }
    }
    check("unicode/offsets-inside-chars.txt", &report);
}

/// Backspace removes one scalar value, not one grapheme cluster (characterization).
#[test]
fn backspace_granularity_is_per_scalar() {
    let base = Session::new(unicode_script()).script;
    let mut report = String::new();
    for (para, p) in base.paras.iter().enumerate() {
        for (label, needle) in [("zwj-family", "👧"), ("combining-acute", "e\u{301}"), ("skin-tone", "🏽"), ("flag", "🇷")] {
            let Some(at) = p.text.find(needle) else { continue };
            let end = at + needle.len();
            let mut s = session_at(&base, para, end);
            s.run("text.backspace", &json!({})).expect("backspace");
            let removed = p.text.len() - s.script.paras[para].text.len();
            report.push_str(&format!(
                "{label}: backspace after {} removes {removed} bytes -> {}\n",
                visible(needle),
                visible(&s.script.paras[para].text)
            ));
        }
    }
    check("unicode/backspace-granularity.txt", &report);
}
