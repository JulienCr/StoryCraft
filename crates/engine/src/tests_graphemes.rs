//! Caret movement and deletion step by extended grapheme cluster, not by scalar.

use scriptcraft_doc::Script;
use serde_json::json;

use crate::Session;

const CLUSTERS: [(&str, &str); 6] = [
    ("zwj-family", "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"),
    ("flag", "\u{1F1EB}\u{1F1F7}"),
    ("skin-tone", "\u{1F44D}\u{1F3FD}"),
    ("combining-acute", "e\u{301}"),
    ("precomposed", "\u{e9}"),
    ("ascii", "x"),
];

fn session_with(text: &str, off: usize) -> Session {
    let mut s = Session::new(Script::new());
    s.run("element.action", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": text})).unwrap();
    s.run("caret.set", &json!({"para": 0, "off": off})).unwrap();
    s
}

fn caret(s: &Session) -> usize {
    assert!(s.sel.is_caret());
    s.sel.focus.off
}

#[test]
fn backspace_removes_whole_cluster_and_undo_restores() {
    for (label, c) in CLUSTERS {
        let text = format!("a{c}b");
        let mut s = session_with(&text, 1 + c.len());
        s.run("text.backspace", &json!({})).unwrap();
        assert_eq!(s.script.paras[0].text, "ab", "{label}");
        assert_eq!(caret(&s), 1, "{label}");
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.script.paras[0].text, text, "{label} undo");
    }
}

#[test]
fn delete_removes_whole_cluster_and_undo_restores() {
    for (label, c) in CLUSTERS {
        let text = format!("a{c}b");
        let mut s = session_with(&text, 1);
        s.run("text.delete", &json!({})).unwrap();
        assert_eq!(s.script.paras[0].text, "ab", "{label}");
        assert_eq!(caret(&s), 1, "{label}");
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.script.paras[0].text, text, "{label} undo");
    }
}

#[test]
fn left_and_right_step_over_whole_cluster() {
    for (label, c) in CLUSTERS {
        let mut s = session_with(&format!("a{c}b"), 1);
        s.run("caret.right", &json!({})).unwrap();
        assert_eq!(caret(&s), 1 + c.len(), "{label} right");
        s.run("caret.left", &json!({})).unwrap();
        assert_eq!(caret(&s), 1, "{label} left");
    }
}

#[test]
fn shift_right_selects_whole_cluster() {
    let c = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let mut s = session_with(&format!("a{c}b"), 1);
    s.run("caret.right", &json!({"extend": true})).unwrap();
    assert_eq!(s.sel.focus.off, 1 + c.len());
}

#[test]
fn ascii_and_paragraph_edges_are_unchanged() {
    let mut s = session_with("ab", 0);
    s.run("text.backspace", &json!({})).unwrap();
    s.run("caret.left", &json!({})).unwrap();
    assert_eq!((s.script.paras[0].text.as_str(), caret(&s)), ("ab", 0));
    s.run("caret.set", &json!({"para": 0, "off": 2})).unwrap();
    s.run("text.delete", &json!({})).unwrap();
    s.run("caret.right", &json!({})).unwrap();
    assert_eq!((s.script.paras[0].text.as_str(), caret(&s)), ("ab", 2));
}
