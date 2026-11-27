//! Regression test for issue #37, against the real engine, not the port. SC-009a fixed it:
//! `squash_history` and `rollback_history` now take a `history_mark` that survives the cap.

use scriptcraft_doc::Script;
use scriptcraft_engine::Session;
use serde_json::json;

fn undo_steps_for_dictation(prefill: usize) -> usize {
    let mut s = Session::new(Script::new());
    for _ in 0..prefill {
        s.run("text.insert", &json!({"text": "a"})).expect("type");
        s.run("caret.docEnd", &json!({})).expect("caret");
    }
    let texts = |s: &Session| s.script.paras.iter().map(|p| p.text.clone()).collect::<Vec<_>>();
    let before = texts(&s);
    s.run("dictation.insert", &json!({"text": "hello new paragraph world"})).expect("dictation");
    let mut n = 0;
    while texts(&s) != before && s.undo() {
        n += 1;
    }
    n
}

#[test]
fn upstream_issue_37_dictation_is_one_undo_step_even_when_the_history_is_full() {
    assert_eq!(undo_steps_for_dictation(10), 1, "below the cap a dictation is one step");
    assert_eq!(undo_steps_for_dictation(500), 1, "at the cap too: the squash reads a mark the cap does not shift");
}
